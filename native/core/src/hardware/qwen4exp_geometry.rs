//! H03.2 revision-bound Qwen4Exp persistent-cache geometry fixture.
//! Port of the corresponding arithmetic in gguf.py::qwen4exp_memory_estimate.
//! No GGUF acquisition, runtime authentication, scratch/MoE estimate or admission.
use crate::runtime::{KvPrecision, CONTEXTS, REVIEWED_REVISION};

const MAX_LAYERS: usize = 512;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Layer {
    pub attention_heads: u64,
    pub kv_heads: u64,
    pub recurrent: bool,
    pub compression_ratio: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RecurrentDimensions {
    pub convolution_kernel: u64,
    pub inner: u64,
    pub state: u64,
    pub rank: u64,
    pub groups: u64,
    pub hyper_connections: u64,
    pub hyper_connection_low_rank: u64,
    pub embedding: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PleTable {
    pub layer_index: usize,
    pub ngram: u64,
    pub heads_per_ngram: u64,
    pub convolution_kernel: u64,
    pub input_width: u64,
    pub table_width: u64,
    pub row_bytes: u64,
    pub table_bytes: u64,
}

/// Explicit normalized declarations from the reviewed metadata boundary.
/// These assertions are not verified GGUF metadata or runtime capabilities.
pub struct Input<'a> {
    pub revision: &'a str,
    pub context_capacity: u64,
    pub precision: KvPrecision,
    pub layers: &'a [Layer],
    pub tail_layers: usize,
    pub key_width: u64,
    pub value_width: u64,
    pub indexer_key_width: u64,
    pub indexer_query_heads: u64,
    pub indexer_top_k: u64,
    /// All five excluded layouts must be explicitly absent, not unknown.
    pub sliding_window: bool,
    pub sliding_window_pattern: bool,
    pub key_mla: bool,
    pub value_mla: bool,
    pub shared_kv: bool,
    pub kv_source_layers: Option<&'a [usize]>,
    /// Normalized fixture capability declarations only. Missing support
    /// conservatively uses F16 for that draft cache, not the target precision.
    pub draft_k_supports_selected: bool,
    pub draft_v_supports_selected: bool,
    pub recurrent: RecurrentDimensions,
    pub ple: Option<PleTable>,
    pub model_bytes: u64,
    pub page_size: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GeometryError {
    Revision,
    Context,
    Layout,
    Dimensions,
    Overflow,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct CacheBytes {
    pub key: u64,
    pub value: u64,
    /// K-only indexer; no indexer V allocation.
    pub indexer_key: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RecurrentBytes {
    pub state: u64,
    pub rollback_per_pending: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Geometry {
    pub padded_context: u64,
    pub indexer_width: u64,
    pub indexer_pool_ratio: u64,
    pub target_precision: KvPrecision,
    pub draft_key_precision: KvPrecision,
    pub draft_value_precision: KvPrecision,
    /// Each vector is indexed by the original normalized layer order.
    pub target: Vec<Option<CacheBytes>>,
    pub draft: Vec<Option<CacheBytes>>,
    pub recurrent: Vec<Option<RecurrentBytes>>,
    pub target_totals: CacheBytes,
    pub draft_totals: CacheBytes,
    pub recurrent_total: u64,
    /// Engineering bounds from the Python reference, not measured allocations.
    pub target_bookkeeping_bound: u64,
    pub draft_bookkeeping_bound: u64,
    pub ple_lookup_heads: u64,
    pub ple_table_bytes: u64,
    pub ple_row_bytes: u64,
    pub page_size: u64,
}

type Result<T> = std::result::Result<T, GeometryError>;

fn mul(a: u64, b: u64) -> Result<u64> {
    a.checked_mul(b).ok_or(GeometryError::Overflow)
}
fn add(a: u64, b: u64) -> Result<u64> {
    a.checked_add(b).ok_or(GeometryError::Overflow)
}
fn row(elements: u64, precision: KvPrecision) -> Result<u64> {
    match precision {
        KvPrecision::F16 => mul(elements, 2),
        // Unlike the generic fixture, this reviewed layout requires exact
        // Q8 block alignment, never rounded-up unsupported subrows.
        KvPrecision::Q8_0 if elements % 32 == 0 => mul(elements / 32, 34),
        KvPrecision::Q8_0 => Err(GeometryError::Dimensions),
    }
}
fn cache(
    layer: Layer, cells: u64, key_width: u64, value_width: u64,
    indexer_width: u64, k: KvPrecision, v: KvPrecision,
) -> Result<CacheBytes> {
    Ok(CacheBytes {
        key: mul(cells, row(mul(layer.kv_heads, key_width)?, k)?)?,
        value: mul(cells, row(mul(layer.kv_heads, value_width)?, v)?)?,
        indexer_key: mul(cells, row(indexer_width, k)?)?,
    })
}
fn accumulate(total: &mut CacheBytes, value: CacheBytes) -> Result<()> {
    total.key = add(total.key, value.key)?;
    total.value = add(total.value, value.value)?;
    total.indexer_key = add(total.indexer_key, value.indexer_key)?;
    // The reference also exposes the regular K+V total. Ensure representable.
    add(total.key, total.value)?;
    Ok(())
}

/// Calculate normalized persistent-cache fixture geometry for the exact
/// existing R-reviewed revision. A matching declaration does not authenticate
/// a binary or grant permission to execute, select MTP, or admit memory.
pub fn geometry(input: Input<'_>) -> Result<Geometry> {
    use GeometryError::*;
    if input.revision != REVIEWED_REVISION { return Err(Revision); }
    if input.context_capacity < u64::from(CONTEXTS[0]) { return Err(Context); }
    let n = input.layers.len();
    if n == 0 || n > MAX_LAYERS || input.tail_layers >= n ||
        input.sliding_window || input.sliding_window_pattern ||
        input.key_mla || input.value_mla || input.shared_kv ||
        input.kv_source_layers.is_some_and(|sources|
            sources.len() != n || sources.iter().copied().ne(0..n))
    {
        return Err(Layout);
    }
    let trunk = n - input.tail_layers;
    if input.layers[trunk..].iter().any(|layer| layer.recurrent) ||
        input.layers[..trunk].iter().all(|layer| layer.recurrent) {
        return Err(Layout);
    }
    if input.key_width == 0 || input.key_width != input.value_width ||
        input.indexer_key_width == 0 || input.indexer_query_heads == 0 ||
        input.indexer_top_k == 0 || input.model_bytes == 0 || input.page_size == 0 {
        return Err(Dimensions);
    }
    let mut pool = 0;
    for layer in input.layers {
        if !layer.recurrent && (layer.attention_heads == 0 || layer.kv_heads == 0 ||
            layer.attention_heads % layer.kv_heads != 0) {
            return Err(Dimensions);
        }
        let ratio = layer.compression_ratio;
        if ratio != 0 {
            if layer.recurrent || ratio == 1 || (pool != 0 && pool != ratio) {
                return Err(Layout);
            }
            pool = ratio;
        }
    }
    if pool != 0 && input.indexer_top_k % pool != 0 { return Err(Dimensions); }
    let indexer_width = mul(input.indexer_key_width, if pool != 0 { 2 } else { 1 })?;
    let draft_key_precision = if input.draft_k_supports_selected { input.precision }
        else { KvPrecision::F16 };
    let draft_value_precision = if input.draft_v_supports_selected { input.precision }
        else { KvPrecision::F16 };
    if pool != 0 && input.indexer_key_width % 32 != 0 &&
        (input.precision == KvPrecision::Q8_0 || draft_key_precision == KvPrecision::Q8_0) {
        return Err(Dimensions);
    }
    let cells = mul(add(input.context_capacity, 255)? / 256, 256)?;
    let rec = input.recurrent;
    if rec.convolution_kernel < 2 || rec.inner == 0 || rec.state == 0 ||
        rec.rank == 0 || rec.groups == 0 || rec.rank % rec.groups != 0 ||
        rec.hyper_connections <= 1 || rec.hyper_connection_low_rank == 0 ||
        rec.embedding == 0 || rec.inner != mul(rec.state, rec.rank)? {
        return Err(Dimensions);
    }
    let channels = add(rec.inner, mul(2, mul(rec.groups, rec.state)?)?)?;
    let state_elements = mul(rec.state, rec.inner)?;
    let mut ple_lookup_heads = 0;
    let mut ple_history = 0;
    let mut ple_channels = 0;
    let mut ple_table_bytes = 0;
    let mut ple_row_bytes = 0;
    if let Some(ple) = input.ple {
        if ple.layer_index >= trunk || !input.layers[ple.layer_index].recurrent {
            return Err(Layout);
        }
        if ple.ngram < 2 || ple.heads_per_ngram == 0 || ple.convolution_kernel < 2 ||
            ple.input_width == 0 || ple.input_width != ple.table_width ||
            ple.row_bytes == 0 || ple.table_bytes == 0 || ple.table_bytes > input.model_bytes {
            return Err(Dimensions);
        }
        ple_lookup_heads = mul(ple.ngram - 1, ple.heads_per_ngram)?;
        ple_history = mul(ple.convolution_kernel - 1, ple.ngram)?;
        ple_channels = mul(rec.hyper_connections, rec.embedding)?;
        ple_table_bytes = ple.table_bytes;
        ple_row_bytes = ple.row_bytes;
    }
    let mut result = Geometry {
        padded_context: cells, indexer_width, indexer_pool_ratio: pool,
        target_precision: input.precision, draft_key_precision, draft_value_precision,
        target: vec![None; n], draft: vec![None; n], recurrent: vec![None; n],
        target_totals: CacheBytes::default(), draft_totals: CacheBytes::default(),
        recurrent_total: 0,
        target_bookkeeping_bound: mul(cells, if pool == 0 { 376 } else { 392 })?,
        draft_bookkeeping_bound: 0,
        ple_lookup_heads, ple_table_bytes, ple_row_bytes, page_size: input.page_size,
    };
    if input.tail_layers > 0 { result.draft_bookkeeping_bound = result.target_bookkeeping_bound; }
    for (i, &layer) in input.layers.iter().enumerate() {
        if layer.recurrent {
            let has_ple = input.ple.is_some_and(|p| p.layer_index == i);
            let extra_state = if has_ple { mul(ple_history, ple_channels)? } else { 0 };
            let state = mul(4, add(add(mul(rec.convolution_kernel - 1, channels)?,
                state_elements)?, extra_state)?)?;
            let rollback = mul(4, add(add(add(add(channels, mul(rec.state, rec.groups)?)?,
                rec.inner)?, mul(2, rec.rank)?)?, if has_ple { ple_channels } else { 0 })?)?;
            result.recurrent[i] = Some(RecurrentBytes { state, rollback_per_pending: rollback });
            result.recurrent_total = add(result.recurrent_total, state)?;
        } else if i < trunk {
            let bytes = cache(layer, cells, input.key_width, input.value_width,
                indexer_width, input.precision, input.precision)?;
            accumulate(&mut result.target_totals, bytes)?;
            result.target[i] = Some(bytes);
        } else {
            let bytes = cache(layer, cells, input.key_width, input.value_width,
                indexer_width, draft_key_precision, draft_value_precision)?;
            accumulate(&mut result.draft_totals, bytes)?;
            result.draft[i] = Some(bytes);
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::REFERENCE_CONTEXT;
    use serde::Deserialize;

    fn layers() -> Vec<Layer> {
        (0..41).map(|i| Layer {
            attention_heads: 16, kv_heads: 2,
            recurrent: i < 40 && i % 4 != 3,
            compression_ratio: if i % 4 == 3 || i == 40 { 4 } else { 0 },
        }).collect()
    }
    fn input(layers: &[Layer]) -> Input<'_> {
        Input {
            revision: REVIEWED_REVISION,
            context_capacity: u64::from(REFERENCE_CONTEXT),
            precision: KvPrecision::Q8_0,
            layers, tail_layers: 1, key_width: 256, value_width: 256,
            indexer_key_width: 128, indexer_query_heads: 4, indexer_top_k: 2048,
            sliding_window: false, sliding_window_pattern: false,
            key_mla: false, value_mla: false, shared_kv: false,
            kv_source_layers: None, draft_k_supports_selected: true,
            draft_v_supports_selected: true,
            recurrent: RecurrentDimensions {
                convolution_kernel: 4, inner: 4096, state: 128, rank: 32, groups: 16,
                hyper_connections: 4, hyper_connection_low_rank: 256, embedding: 2048,
            },
            ple: Some(PleTable {
                layer_index: 1, ngram: 3, heads_per_ngram: 8, convolution_kernel: 4,
                input_width: 128, table_width: 128, row_bytes: 128,
                table_bytes: 10 * 1024 * 1024 * 1024,
            }),
            model_bytes: 34 * 1024 * 1024 * 1024, page_size: 4096,
        }
    }

    #[derive(Deserialize)]
    struct Vector {
        context: u64,
        precision: String,
        draft_support: bool,
        padded_context: u64,
        target_key: u64,
        target_value: u64,
        target_indexer: u64,
        draft_key: u64,
        draft_value: u64,
        draft_indexer: u64,
        recurrent_total: u64,
        recurrent_regular: u64,
        recurrent_ple: u64,
        rollback_regular: u64,
        rollback_ple: u64,
        bookkeeping: u64,
        ple_heads: u64,
    }

    #[test]
    fn qwen4exp_matches_shared_python_persistent_cache_vectors() {
        let vectors: Vec<Vector> = serde_json::from_str(include_str!(
            "../../tests/fixtures/h03-qwen4exp-cache-vectors.json"
        )).unwrap();
        assert_eq!(vectors.len(), 4);
        let layers = layers();
        for vector in vectors {
            let mut input = input(&layers);
            input.context_capacity = vector.context;
            input.precision = match vector.precision.as_str() {
                "q8_0" => KvPrecision::Q8_0,
                "f16" => KvPrecision::F16,
                _ => panic!("unsupported fixture"),
            };
            input.draft_k_supports_selected = vector.draft_support;
            input.draft_v_supports_selected = vector.draft_support;
            let g = geometry(input).unwrap();
            assert_eq!(g.padded_context, vector.padded_context);
            assert_eq!(g.indexer_width, 256);
            assert_eq!(g.indexer_pool_ratio, 4);
            assert_eq!(g.target_totals, CacheBytes { key: vector.target_key,
                value: vector.target_value, indexer_key: vector.target_indexer });
            assert_eq!(g.draft_totals, CacheBytes { key: vector.draft_key,
                value: vector.draft_value, indexer_key: vector.draft_indexer });
            assert_eq!(g.target.iter().filter(|v| v.is_some()).count(), 10);
            assert_eq!(g.draft.iter().filter(|v| v.is_some()).count(), 1);
            assert_eq!(g.recurrent.iter().filter(|v| v.is_some()).count(), 30);
            assert_eq!(g.recurrent_total, vector.recurrent_total);
            assert_eq!(g.recurrent[0], Some(RecurrentBytes { state: vector.recurrent_regular,
                rollback_per_pending: vector.rollback_regular }));
            assert_eq!(g.recurrent[1], Some(RecurrentBytes { state: vector.recurrent_ple,
                rollback_per_pending: vector.rollback_ple }));
            assert_eq!(g.target_bookkeeping_bound, vector.bookkeeping);
            assert_eq!(g.draft_bookkeeping_bound, vector.bookkeeping);
            assert_eq!(g.ple_lookup_heads, vector.ple_heads);
            assert_eq!(g.ple_table_bytes, 10 * 1024 * 1024 * 1024);
            assert_eq!(g.ple_row_bytes, 128);
        }
    }

    #[test]
    fn qwen4exp_refuses_revision_and_excluded_layouts() {
        let layers = layers();
        let mut i = input(&layers);
        i.revision = &REVIEWED_REVISION[..9];
        assert_eq!(geometry(i), Err(GeometryError::Revision));
        let mut i = input(&layers);
        i.sliding_window = true;
        assert_eq!(geometry(i), Err(GeometryError::Layout));
        let mut i = input(&layers);
        i.shared_kv = true;
        assert_eq!(geometry(i), Err(GeometryError::Layout));
        let mut i = input(&layers);
        i.kv_source_layers = Some(&[0, 0]);
        assert_eq!(geometry(i), Err(GeometryError::Layout));
        let mut i = input(&layers);
        i.tail_layers = layers.len();
        assert_eq!(geometry(i), Err(GeometryError::Layout));
        let mut i = input(&layers);
        i.context_capacity = u64::from(CONTEXTS[0]) - 1;
        assert_eq!(geometry(i), Err(GeometryError::Context));
    }

    #[test]
    fn qwen4exp_refuses_unaligned_rows_pool_and_recurrent_dimensions() {
        let mut l = layers();
        let mut i = input(&l);
        i.indexer_key_width = 129;
        assert_eq!(geometry(i), Err(GeometryError::Dimensions));
        let mut i = input(&l);
        i.key_width = 257;
        i.value_width = 257;
        assert_eq!(geometry(i), Err(GeometryError::Dimensions));
        let mut i = input(&l);
        i.recurrent.rank = 31;
        assert_eq!(geometry(i), Err(GeometryError::Dimensions));
        let mut i = input(&l);
        i.ple.as_mut().unwrap().layer_index = 3;
        assert_eq!(geometry(i), Err(GeometryError::Layout));
        l[40].compression_ratio = 8;
        assert_eq!(geometry(input(&l)), Err(GeometryError::Layout));
        l[40].compression_ratio = 4;
        l[0].compression_ratio = 4;
        assert_eq!(geometry(input(&l)), Err(GeometryError::Layout));
    }

    #[test]
    fn qwen4exp_checks_padding_and_geometry_overflow_and_draft_precision_independently() {
        let layers = layers();
        let mut i = input(&layers);
        i.context_capacity = u64::MAX;
        assert_eq!(geometry(i), Err(GeometryError::Overflow));
        let mut i = input(&layers);
        i.key_width = u64::MAX;
        i.value_width = u64::MAX;
        assert_eq!(geometry(i), Err(GeometryError::Overflow));
        let mut i = input(&layers);
        i.draft_v_supports_selected = false;
        let g = geometry(i).unwrap();
        assert_eq!(g.draft_key_precision, KvPrecision::Q8_0);
        assert_eq!(g.draft_value_precision, KvPrecision::F16);
        assert_eq!(g.draft_totals.key, g.padded_context * 544);
        assert_eq!(g.draft_totals.value, g.padded_context * 1024);
        assert_eq!(g.draft_totals.indexer_key, g.padded_context * 272);
    }
}
