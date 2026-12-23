//! H03.2 independent geometry fixture: the generic (non-Qwen4Exp) Python
//! gguf.memory_estimate dense KV arithmetic. Not a complete allocation estimate,
//! runtime/model verification, quality evidence, or admission.
use crate::runtime::{KvPrecision, CONTEXTS};

pub(crate) const MAX_LAYERS: usize = 4096;
const RECURRENT_ALLOWANCE_BYTES: u64 = 2 * 1024 * 1024 * 1024;

/// Every layer keeps ordinary keys and values, at most for the whole context: checked
/// in `llama_model::create_memory` and the loaders at `REVIEWED_REVISION`. A sliding
/// window or experts only make the real use smaller or leave it the same; with a
/// window and a long context the estimate can be several times too high.
pub(crate) const DENSE_ARCHITECTURES: [&str; 9] =
    ["llama", "mistral3", "qwen2", "qwen2moe", "qwen3", "qwen3moe", "phi3", "gemma3", "gpt-oss"];

/// Explicit per-layer normalized dimensions. The caller must establish the
/// architecture and recurrent layout from reviewed metadata separately.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LayerGeometry {
    Dense { kv_heads: u64, key_width: u64, value_width: u64 },
    Recurrent,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GeometryError {
    UnsupportedArchitecture,
    InvalidContext,
    InvalidLayers,
    InvalidDimensions,
    Overflow,
}

/// Only generic regular KV geometry, with the separate Python recurrent
/// allowance heuristic. Excludes weights, allocator/scratch, device placement,
/// draft caches, indexers and Qwen4Exp's revision-specific recurrent layout.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GenericKvGeometry {
    pub precision: KvPrecision,
    pub context_capacity: u64,
    pub layer_bytes: Vec<u64>,
    pub f16_layer_bytes: Vec<u64>,
    pub regular_kv_bytes: u64,
    pub dense_layers: usize,
    pub recurrent_layers: usize,
    pub recurrent_allowance_heuristic_bytes: u64,
}

fn row_bytes(elements: u64, precision: KvPrecision) -> Option<u64> {
    match precision {
        KvPrecision::F16 => elements.checked_mul(2),
        KvPrecision::Q8_0 => {
            let blocks = (elements / 32).checked_add(u64::from(elements % 32 != 0))?;
            blocks.checked_mul(34)
        }
    }
}

fn layer_bytes(keys: u64, values: u64, context: u64, precision: KvPrecision) -> Option<u64> {
    row_bytes(keys, precision)?.checked_add(row_bytes(values, precision)?)?.checked_mul(context)
}

/// Fixture arithmetic only. Reject the special Qwen4Exp layout and unknown
/// architecture classes rather than silently applying the generic estimate.
/// This narrow allowlist identifies supported fixture layouts, not reviewed
/// runtime compatibility or a complete model catalogue. No revision-specific
/// draft narrowing or conversion into verified resource evidence is provided.
pub fn generic_kv_geometry(
    architecture: &str, context_capacity: u64, layers: &[LayerGeometry], precision: KvPrecision,
) -> Result<GenericKvGeometry, GeometryError> {
    use GeometryError::*;
    if !DENSE_ARCHITECTURES.contains(&architecture) && !matches!(architecture, "qwen35" | "qwen35moe" | "qwen3next") {
        return Err(UnsupportedArchitecture);
    }
    if context_capacity < u64::from(CONTEXTS[0]) {
        return Err(InvalidContext);
    }
    if layers.is_empty() || layers.len() > MAX_LAYERS {
        return Err(InvalidLayers);
    }
    let mut result = GenericKvGeometry {
        precision, context_capacity,
        layer_bytes: Vec::with_capacity(layers.len()),
        f16_layer_bytes: Vec::with_capacity(layers.len()),
        regular_kv_bytes: 0,
        dense_layers: 0,
        recurrent_layers: 0,
        recurrent_allowance_heuristic_bytes: 0,
    };
    for &layer in layers {
        let (bytes, f16) = match layer {
            LayerGeometry::Recurrent => {
                result.recurrent_layers += 1;
                result.recurrent_allowance_heuristic_bytes = RECURRENT_ALLOWANCE_BYTES;
                (0, 0)
            }
            LayerGeometry::Dense { kv_heads, key_width, value_width } => {
                if kv_heads == 0 || key_width == 0 || value_width == 0 {
                    return Err(InvalidDimensions);
                }
                let keys = kv_heads.checked_mul(key_width).ok_or(Overflow)?;
                let values = kv_heads.checked_mul(value_width).ok_or(Overflow)?;
                let bytes = layer_bytes(keys, values, context_capacity, precision).ok_or(Overflow)?;
                let f16 = layer_bytes(keys, values, context_capacity, KvPrecision::F16).ok_or(Overflow)?;
                result.dense_layers += 1;
                (bytes, f16)
            }
        };
        result.regular_kv_bytes = result.regular_kv_bytes.checked_add(bytes).ok_or(Overflow)?;
        result.layer_bytes.push(bytes);
        result.f16_layer_bytes.push(f16);
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::REFERENCE_CONTEXT;
    use serde::Deserialize;

    #[derive(Deserialize)]
    struct Vector {
        architecture: String,
        context: u64,
        precision: String,
        layers: Vec<Option<[u64; 3]>>,
        expected: Expected,
    }
    #[derive(Deserialize)]
    struct Expected {
        layer_bytes: Vec<u64>,
        f16_layer_bytes: Vec<u64>,
        regular_kv_bytes: u64,
        dense_layers: usize,
        recurrent_layers: usize,
        recurrent_allowance_heuristic_bytes: u64,
    }

    #[test]
    fn generic_kv_matches_shared_python_reference_vectors() {
        let vectors: Vec<Vector> = serde_json::from_str(include_str!(
            "../../tests/fixtures/h03-generic-kv-vectors.json"
        )).unwrap();
        assert!(!vectors.is_empty());
        for v in vectors {
            let layers: Vec<_> = v.layers.into_iter().map(|layer| match layer {
                Some([kv_heads, key_width, value_width]) =>
                    LayerGeometry::Dense { kv_heads, key_width, value_width },
                None => LayerGeometry::Recurrent,
            }).collect();
            let precision = match v.precision.as_str() {
                "q8_0" => KvPrecision::Q8_0,
                "f16" => KvPrecision::F16,
                _ => panic!("unsupported fixture precision"),
            };
            let actual = generic_kv_geometry(&v.architecture, v.context, &layers, precision).unwrap();
            assert_eq!(actual.layer_bytes, v.expected.layer_bytes);
            assert_eq!(actual.f16_layer_bytes, v.expected.f16_layer_bytes);
            assert_eq!(actual.regular_kv_bytes, v.expected.regular_kv_bytes);
            assert_eq!(actual.dense_layers, v.expected.dense_layers);
            assert_eq!(actual.recurrent_layers, v.expected.recurrent_layers);
            assert_eq!(actual.recurrent_allowance_heuristic_bytes,
                v.expected.recurrent_allowance_heuristic_bytes);
        }
    }

    fn dense(kv_heads: u64, key_width: u64, value_width: u64) -> LayerGeometry {
        LayerGeometry::Dense { kv_heads, key_width, value_width }
    }

    #[test]
    fn generic_geometry_rejects_unreviewed_layout_and_invalid_inputs() {
        let ctx = u64::from(REFERENCE_CONTEXT);
        let layers = [dense(1, 32, 32)];
        for arch in ["", "qwen4exp", "unknown"] {
            assert_eq!(generic_kv_geometry(arch, ctx, &layers, KvPrecision::Q8_0),
                Err(GeometryError::UnsupportedArchitecture));
        }
        assert_eq!(generic_kv_geometry("llama", 4_095, &layers, KvPrecision::Q8_0),
            Err(GeometryError::InvalidContext));
        for layers in [&[][..], &vec![dense(1, 32, 32); MAX_LAYERS + 1][..]] {
            assert_eq!(generic_kv_geometry("llama", ctx, layers, KvPrecision::F16),
                Err(GeometryError::InvalidLayers));
        }
        for layer in [dense(0, 1, 1), dense(1, 0, 1), dense(1, 1, 0)] {
            assert_eq!(generic_kv_geometry("llama", ctx, &[layer], KvPrecision::Q8_0),
                Err(GeometryError::InvalidDimensions));
        }
    }

    #[test]
    fn generic_geometry_checks_products_rows_context_and_aggregate_overflow() {
        let ctx = u64::from(REFERENCE_CONTEXT);
        for layer in [dense(u64::MAX, 2, 1), dense(1, u64::MAX, 1)] {
            assert_eq!(generic_kv_geometry("llama", ctx, &[layer], KvPrecision::Q8_0),
                Err(GeometryError::Overflow));
        }
        assert_eq!(generic_kv_geometry("llama", u64::MAX, &[dense(1, 1, 1)], KvPrecision::F16),
            Err(GeometryError::Overflow));
        let wide = dense(1, 1 << 42, 1 << 42);
        assert!(generic_kv_geometry("llama", ctx, &[wide], KvPrecision::F16).is_ok());
        assert_eq!(generic_kv_geometry("llama", ctx, &[wide, wide], KvPrecision::F16),
            Err(GeometryError::Overflow));
    }

    #[test]
    fn q8_rounds_each_key_and_value_row_separately() {
        let ctx = u64::from(REFERENCE_CONTEXT);
        let actual = generic_kv_geometry("llama", ctx, &[dense(1, 33, 1)], KvPrecision::Q8_0).unwrap();
        assert_eq!(actual.layer_bytes, vec![ctx * 102]);
        assert_eq!(actual.f16_layer_bytes, vec![ctx * 68]);
    }
}
