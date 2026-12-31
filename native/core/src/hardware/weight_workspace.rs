//! H03.2 independent fixture of the conservative repeating-layer union
//! and generic scratch bounds in catalog.estimate_candidate. It does not
//! establish model identity, runtime revision, placement or admission.
use crate::runtime::{KvPrecision, CONTEXTS};

pub(super) const GIB: u64 = 1024 * 1024 * 1024;
const MAX_LAYERS: usize = 4096;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct LayerWeights {
    pub gross_bytes: Option<u64>,
    pub expert_bytes: Option<u64>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WeightError {
    InvalidModel,
    InvalidPlacement,
    InvalidBatch,
    Overflow,
}

/// Normalized synthetic metadata. No runtime-specific residency deductions.
/// Missing layer bounds use the declared maximum, or full file size.
pub struct WeightInput<'a> {
    pub file_bytes: u64,
    pub max_layer_bytes: Option<u64>,
    pub output_bytes_bound: Option<u64>,
    pub layers: &'a [LayerWeights],
    pub gpu_layers: usize,
    pub cpu_moe: bool,
    pub n_cpu_moe: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WeightBound {
    pub repeating_bytes: u64,
    pub global_bytes: u64,
    pub total_bytes: u64,
}

pub fn conservative_weight_bound(input: WeightInput<'_>) -> Result<WeightBound, WeightError> {
    use WeightError::*;
    let n = input.layers.len();
    if input.file_bytes == 0 || n == 0 || n > MAX_LAYERS {
        return Err(InvalidModel);
    }
    if input.gpu_layers > n + 1 || input.n_cpu_moe > n {
        return Err(InvalidPlacement);
    }
    let fallback = input.max_layer_bytes.unwrap_or(input.file_bytes);
    if fallback == 0 || fallback > input.file_bytes {
        return Err(InvalidModel);
    }
    let mut known_total = 0u64;
    for layer in input.layers {
        match (layer.gross_bytes, layer.expert_bytes) {
            (Some(gross), expert) => {
                if gross == 0 || gross > fallback || expert.is_some_and(|x| x > gross) {
                    return Err(InvalidModel);
                }
                known_total = known_total.checked_add(gross).ok_or(Overflow)?;
            }
            // An expert deduction cannot be based on an unknown layer size.
            (None, Some(_)) => return Err(InvalidModel),
            (None, None) => {}
        }
    }
    if known_total > input.file_bytes { return Err(InvalidModel); }
    if input.gpu_layers == 0 {
        return Ok(WeightBound { repeating_bytes: 0, global_bytes: 0, total_bytes: 0 });
    }
    // Union of the older N repeating and newer output + N-1 repeating
    // placements. This is a conservative bound, not a mapped-device fact.
    let first = n.saturating_sub(input.gpu_layers);
    let mut repeating_bytes = 0u64;
    for (i, layer) in input.layers.iter().enumerate().skip(first) {
        let gross = layer.gross_bytes.unwrap_or(fallback);
        let expert = if input.cpu_moe || i < input.n_cpu_moe {
            layer.expert_bytes.unwrap_or(0)
        } else { 0 };
        repeating_bytes = repeating_bytes.checked_add(gross - expert).ok_or(Overflow)?;
    }
    let global_bytes = input.output_bytes_bound.unwrap_or(fallback);
    // Keep unknown global tensors counted in full. Do not credit input/PLE
    // residency or tied-output assumptions from an unverified revision.
    let total_bytes = repeating_bytes.checked_add(global_bytes).ok_or(Overflow)?;
    Ok(WeightBound { repeating_bytes, global_bytes, total_bytes })
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WorkspaceBound {
    pub base_host_bytes: u64,
    pub attention_bytes: u64,
    pub host_scratch_bytes: u64,
    pub gpu_scratch_bytes_if_offloaded: u64,
}

/// Generic engineering allowances, not allocator evidence. Exact integer
/// arithmetic for the binary units in the existing Python policy; no QSA,
/// MTP, graph workspace or aggregate admission calculation.
pub fn generic_workspace_bound(
    context: u64, batch: u64, ubatch: u64, max_heads: u64, flash_on: bool,
) -> Result<WorkspaceBound, WeightError> {
    use WeightError::*;
    if context < u64::from(CONTEXTS[0]) || ubatch == 0 ||
        ubatch > batch || batch > context || max_heads == 0 {
        return Err(InvalidBatch);
    }
    let micro = ubatch.checked_mul(GIB / 64).ok_or(Overflow)?;
    let extra = batch.saturating_sub(512).checked_mul(512 * 1024).ok_or(Overflow)?;
    let base_host_bytes = micro.max(3 * GIB).checked_add(extra).ok_or(Overflow)?;
    let attention_bytes = if flash_on { 0 } else {
        context.checked_mul(ubatch).and_then(|x| x.checked_mul(max_heads))
            .and_then(|x| x.checked_mul(4)).ok_or(Overflow)?
    };
    let host_scratch_bytes = base_host_bytes.checked_add(attention_bytes).ok_or(Overflow)?;
    let gpu_scratch_bytes_if_offloaded = (micro / 2).max(3 * GIB / 2)
        .checked_add(attention_bytes).ok_or(Overflow)?;
    Ok(WorkspaceBound { base_host_bytes, attention_bytes, host_scratch_bytes,
        gpu_scratch_bytes_if_offloaded })
}

/// The caller may raise the CPU reference floor. Round a fractional reserve up.
/// Below 32 GiB the floor is a quarter of the memory: 8 GiB would refuse every model
/// on a computer with 16 GiB, whatever its size.
pub(crate) fn reference_ram_reserve(total: u64, minimum: u64) -> u64 {
    let percent = (u128::from(total) * 15).div_ceil(100) as u64;
    (8 * GIB).min(total.div_ceil(4)).max(percent).max(minimum)
}

/// CPU planning allowance after the host reserve. Never round a fractional
/// byte up even when catalog.estimate_candidate's binary64 product would.
pub(crate) fn reference_host_limit(cap_bytes: u64) -> u64 {
    (u128::from(cap_bytes) * 91 / 100) as u64
}

/// Single-slot CPU estimate for dense layers, with or without experts (their
/// weights are all in the file size), for mmap, no repack, no speculative
/// decoding or recurrent state. Only the reviewed precision/flash pairs.
pub(crate) fn reference_host_bytes(
    file_bytes: u64, kv_bytes: u64, heads: u64, batch: u32, ubatch: u32, precision: KvPrecision,
    context: u32,
) -> Option<u64> {
    if file_bytes == 0 || kv_bytes == 0 { return None; }
    let workspace = generic_workspace_bound(
        u64::from(context), u64::from(batch), u64::from(ubatch), heads,
        precision == KvPrecision::Q8_0,
    ).ok()?;
    // Match catalog.estimate_candidate's binary64 operation order and integer
    // truncation. Refuse totals outside the exact whole-byte range for IPC.
    let host = file_bytes as f64 * 1.12 + kv_bytes as f64 * 1.12
        + workspace.host_scratch_bytes as f64 + (2 * GIB) as f64;
    (host < (1u64 << 53) as f64).then(|| host as u64)
}

/// Memory of the graphics card when every layer of the model is on it: the
/// file as the bound of all weights, as `catalog.estimate_candidate`.
pub(crate) fn full_card_bytes(file_bytes: u64, kv_bytes: u64, heads: u64, ubatch: u32, precision: KvPrecision, context: u32) -> Option<u64> {
    if file_bytes == 0 || kv_bytes == 0 || ubatch == 0 { return None; }
    let attention = if precision == KvPrecision::Q8_0 { 0.0 } else { f64::from(context) * f64::from(ubatch) * heads as f64 * 4.0 };
    let scratch = (1.5 * GIB as f64).max(f64::from(ubatch) / 128.0 * GIB as f64) + attention;
    let card = file_bytes as f64 * 1.3 + kv_bytes as f64 * 1.12 + scratch;
    (card < (1u64 << 53) as f64).then(|| card as u64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::REFERENCE_CONTEXT;
    use serde::Deserialize;

    #[test]
    fn a_smaller_computer_keeps_a_quarter_and_a_larger_one_what_it_kept() {
        for (total, reserve) in [(8, 2), (16, 4), (32, 8), (48, 8), (64, 64 * 15)] {
            let expected = if total == 64 { (reserve * GIB).div_ceil(100) } else { reserve * GIB };
            assert_eq!(reference_ram_reserve(total * GIB, 0), expected, "{total}");
        }
        assert_eq!(reference_ram_reserve(16 * GIB, 6 * GIB), 6 * GIB);
        // The smallest model asks for five GiB; a clean computer with 16 GiB has about 12.9 free.
        let smallest = reference_host_bytes(68 << 10, 1 << 20, 1, 256, 64, KvPrecision::Q8_0, 4096).unwrap();
        let free = 129 * GIB / 10;
        assert!(reference_host_limit(free - reference_ram_reserve(16 * GIB, 0)) > smallest);
        assert!(reference_host_limit(free - 8 * GIB) < smallest);
    }

    #[test]
    fn dense_cpu_host_peaks_match_python_and_reject_invalid_geometry() {
        #[derive(Deserialize)]
        struct Cpu {
            file_bytes: u64, kv_bytes: u64, heads: u64, batch: u32, ubatch: u32,
            precision: String, expected_host_bytes: u64, minimum_cap_bytes: u64,
        }
        let fixtures: Vec<Cpu> = serde_json::from_str(include_str!(
            "../../tests/fixtures/h03-cpu-reference-vectors.json"
        )).unwrap();
        assert_eq!(fixtures.len(), 4);
        for v in fixtures {
            let precision = match v.precision.as_str() {
                "q8_0" => KvPrecision::Q8_0, "f16" => KvPrecision::F16, _ => unreachable!(),
            };
            assert_eq!(reference_host_bytes(v.file_bytes, v.kv_bytes, v.heads, v.batch, v.ubatch, precision, REFERENCE_CONTEXT),
                       Some(v.expected_host_bytes));
            assert_eq!(reference_host_limit(v.minimum_cap_bytes), v.expected_host_bytes);
            assert_eq!(reference_host_limit(v.minimum_cap_bytes - 1), v.expected_host_bytes - 1);
        }
        for (size, kv, heads, batch, micro) in [
            (0, 1, 1, 1, 1), (1, 0, 1, 1, 1), (1, 1, 0, 1, 1), (1, 1, 1, 1, 2),
            (u64::MAX, 1, 1, 1, 1), (1, 1 << 53, 1, 1, 1), (1, 1, u64::MAX, 1, 1),
        ] {
            assert_eq!(reference_host_bytes(size, kv, heads, batch, micro, KvPrecision::F16, REFERENCE_CONTEXT), None);
        }
    }

    #[derive(Deserialize)]
    struct Vector {
        file_bytes: u64,
        max_layer_bytes: Option<u64>,
        output_bytes_bound: Option<u64>,
        layers: Vec<[Option<u64>; 2]>,
        gpu_layers: usize,
        cpu_moe: bool,
        n_cpu_moe: usize,
        context: u64,
        batch: u64,
        ubatch: u64,
        max_heads: u64,
        flash_on: bool,
        expected: Expected,
    }

    #[derive(Deserialize)]
    struct Expected {
        repeating_bytes: u64,
        global_bytes: u64,
        total_bytes: u64,
        host_scratch_bytes: u64,
        gpu_scratch_bytes_if_offloaded: u64,
    }

    #[test]
    fn weight_workspace_matches_shared_python_reference_vectors() {
        let vectors: Vec<Vector> = serde_json::from_str(include_str!(
            "../../tests/fixtures/h03-weight-workspace-vectors.json"
        )).unwrap();
        assert_eq!(vectors.len(), 5);
        for v in vectors {
            let layers: Vec<_> = v.layers.into_iter().map(|[gross_bytes, expert_bytes]|
                LayerWeights { gross_bytes, expert_bytes }).collect();
            let weights = conservative_weight_bound(WeightInput {
                file_bytes: v.file_bytes, max_layer_bytes: v.max_layer_bytes,
                output_bytes_bound: v.output_bytes_bound, layers: &layers,
                gpu_layers: v.gpu_layers, cpu_moe: v.cpu_moe, n_cpu_moe: v.n_cpu_moe,
            }).unwrap();
            assert_eq!(weights.repeating_bytes, v.expected.repeating_bytes);
            assert_eq!(weights.global_bytes, v.expected.global_bytes);
            assert_eq!(weights.total_bytes, v.expected.total_bytes);
            let work = generic_workspace_bound(v.context, v.batch, v.ubatch, v.max_heads,
                v.flash_on).unwrap();
            assert_eq!(work.host_scratch_bytes, v.expected.host_scratch_bytes);
            assert_eq!(work.gpu_scratch_bytes_if_offloaded,
                v.expected.gpu_scratch_bytes_if_offloaded);
        }
    }

    fn input(layers: &[LayerWeights]) -> WeightInput<'_> {
        WeightInput { file_bytes: 100, max_layer_bytes: Some(50),
            output_bytes_bound: Some(10), layers, gpu_layers: 1,
            cpu_moe: true, n_cpu_moe: 0 }
    }

    #[test]
    fn contradictory_or_unbounded_weight_evidence_refuses() {
        for layer in [
            LayerWeights { gross_bytes: Some(10), expert_bytes: Some(11) },
            LayerWeights { gross_bytes: None, expert_bytes: Some(1) },
            LayerWeights { gross_bytes: Some(51), expert_bytes: None },
            LayerWeights { gross_bytes: Some(0), expert_bytes: None },
        ] {
            assert_eq!(conservative_weight_bound(input(&[layer])), Err(WeightError::InvalidModel));
        }
        let layers = [LayerWeights::default()];
        let mut bad = input(&layers);
        bad.gpu_layers = 3;
        assert_eq!(conservative_weight_bound(bad), Err(WeightError::InvalidPlacement));
        let mut bad = input(&layers);
        bad.n_cpu_moe = 2;
        assert_eq!(conservative_weight_bound(bad), Err(WeightError::InvalidPlacement));
        let mut huge = input(&layers);
        huge.output_bytes_bound = Some(u64::MAX);
        assert_eq!(conservative_weight_bound(huge), Err(WeightError::Overflow));
        let missing = conservative_weight_bound(input(&layers)).unwrap();
        assert_eq!(missing.repeating_bytes, 50);
        assert_eq!(missing.total_bytes, 60);
    }

    #[test]
    fn workspace_refuses_invalid_dimensions_and_overflow() {
        let ctx = u64::from(REFERENCE_CONTEXT);
        assert_eq!(generic_workspace_bound(4_095, 512, 64, 32, true), Err(WeightError::InvalidBatch));
        assert_eq!(generic_workspace_bound(ctx, 32, 64, 32, true), Err(WeightError::InvalidBatch));
        assert_eq!(generic_workspace_bound(ctx, 512, 0, 32, true), Err(WeightError::InvalidBatch));
        assert_eq!(generic_workspace_bound(ctx, ctx + 1, 64, 32, true), Err(WeightError::InvalidBatch));
        assert_eq!(generic_workspace_bound(ctx, 512, 64, 0, false), Err(WeightError::InvalidBatch));
        assert_eq!(generic_workspace_bound(ctx, 512, 64, u64::MAX, false), Err(WeightError::Overflow));
        assert_eq!(generic_workspace_bound(u64::MAX, u64::MAX, u64::MAX, 1, true), Err(WeightError::Overflow));
    }
}
