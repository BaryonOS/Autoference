//! Revision-bound H03.2 engineering fixture, porting QSA workspace and
//! PLE active page-span arithmetic from catalog.py. Not allocator evidence,
//! actual residency, proof of mapping, a complete estimate, or admission.
use crate::runtime::{REFERENCE_CONTEXT, REVIEWED_REVISION};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WorkspaceError {
    Revision,
    InvalidGeometry,
    Overflow,
}

pub struct QsaInput<'a> {
    pub revision: &'a str,
    pub qsa_layer_count: usize,
    pub padded_context: u64,
    pub indexer_head_size: u64,
    pub indexer_query_heads: u64,
    pub pool_ratio: u64,
    pub indexer_top_k: u64,
    pub ubatch: u64,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct QsaWorkspace {
    pub pool_count_padded: u64,
    pub new_pool_count: u64,
    pub selection_width: u64,
    pub pool_input_bytes: u64,
    pub raw_and_pooled_gather_bytes: u64,
    pub pool_reduction_norm_rotation_bytes: u64,
    pub projection_and_query_bytes: u64,
    pub score_output_and_copy_bytes: u64,
    pub indexer_cpu_key_conversion_bytes: u64,
    pub unfused_full_mask_bytes: u64,
    pub selection_intermediate_bytes: u64,
    pub total_bytes: u64,
}

fn sum(values: &[u64]) -> Result<u64, WorkspaceError> {
    values.iter().try_fold(0u64, |a, b| a.checked_add(*b).ok_or(WorkspaceError::Overflow))
}

fn product(values: &[u64]) -> Result<u64, WorkspaceError> {
    values.iter().try_fold(1u64, |a, b| a.checked_mul(*b).ok_or(WorkspaceError::Overflow))
}

/// One context's materialized QSA engineering workspace. Consecutive
/// layers reuse the allowance; layer count is not a multiplier. No
/// per-head score matrix or physical bandwidth is inferred.
pub fn qsa_workspace(input: QsaInput<'_>) -> Result<QsaWorkspace, WorkspaceError> {
    use WorkspaceError::*;
    if input.revision != REVIEWED_REVISION { return Err(Revision); }
    let cells = input.padded_context;
    let u = input.ubatch;
    let d = input.indexer_head_size;
    let h = input.indexer_query_heads;
    let r = input.pool_ratio;
    let top = input.indexer_top_k;
    if input.qsa_layer_count > 512 || cells < u64::from(REFERENCE_CONTEXT) ||
        cells % 256 != 0 || u == 0 || u > cells || d == 0 || h == 0 ||
        top == 0 || r == 1 || (r != 0 && top % r != 0) {
        return Err(InvalidGeometry);
    }
    if input.qsa_layer_count == 0 { return Ok(QsaWorkspace::default()); }
    if r == 0 { return Err(InvalidGeometry); }

    let pools = product(&[sum(&[cells / r, 1, 63])? / 64, 64])?.max(64);
    let new = (cells / r).max(1);
    let sel = sum(&[product(&[r, pools.min(top / r)])?, r - 1])?;
    let pool_input_bytes = sum(&[
        product(&[4, sum(&[
            product(&[pools, sum(&[1, r])?])?,
            product(&[r - 1, u])?,
            product(&[sum(&[r, 4])?, new])?,
        ])?])?,
        product(&[8, new])?, product(&[2, pools, u])?,
    ])?;
    let raw_and_pooled_gather_bytes = product(&[4, d, sum(&[product(&[r, new])?, pools])?])?;
    let pool_reduction_norm_rotation_bytes = product(&[4, d, new, sum(&[r, 6])?])?;
    let projection_and_query_bytes = product(&[4, d, u, sum(&[product(&[4, h])?, 4])?])?;
    let score_output_and_copy_bytes = product(&[4, pools, u, 2])?;
    // The existing service task ceiling is a worker bound, not a head count.
    let indexer_cpu_key_conversion_bytes = product(&[512, sum(&[product(&[4, d])?, 64])?])?;
    let unfused_full_mask_bytes = product(&[4, sum(&[cells, sel])?, u, 4])?;
    let selection_intermediate_bytes = product(&[4, sel, u, 16])?;
    let total_bytes = sum(&[
        pool_input_bytes, raw_and_pooled_gather_bytes, pool_reduction_norm_rotation_bytes,
        projection_and_query_bytes, score_output_and_copy_bytes,
        indexer_cpu_key_conversion_bytes, unfused_full_mask_bytes, selection_intermediate_bytes,
    ])?;
    Ok(QsaWorkspace {
        pool_count_padded: pools, new_pool_count: new, selection_width: sel,
        pool_input_bytes, raw_and_pooled_gather_bytes, pool_reduction_norm_rotation_bytes,
        projection_and_query_bytes, score_output_and_copy_bytes,
        indexer_cpu_key_conversion_bytes, unfused_full_mask_bytes,
        selection_intermediate_bytes, total_bytes,
    })
}

/// Worst page alignment for two complete logical batches, capped by the
/// table size. Only a working-set scenario; full table residency must
/// remain available to a future conservative estimate. The arithmetic
/// never proves lazy mapping, reclaimability or device-local placement.
pub fn ple_active_page_span(
    revision: &str, table_bytes: u64, row_bytes: u64, page_bytes: u64,
    lookup_heads: u64, batch: u64,
) -> Result<u64, WorkspaceError> {
    use WorkspaceError::*;
    if revision != REVIEWED_REVISION { return Err(Revision); }
    if table_bytes == 0 || row_bytes == 0 || row_bytes > table_bytes ||
        page_bytes == 0 || lookup_heads == 0 || batch == 0 {
        return Err(InvalidGeometry);
    }
    let aligned = sum(&[row_bytes - 1, page_bytes - 1, page_bytes])?;
    let row_span = product(&[aligned / page_bytes, page_bytes])?;
    Ok(table_bytes.min(product(&[2, batch, lookup_heads, row_span])?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    #[derive(Deserialize)]
    struct Vector {
        layers: usize, cells: u64, dim: u64, heads: u64, ratio: u64, top: u64, ubatch: u64,
        expected: Vec<u64>,
        ple: [u64; 5],
        ple_expected: u64,
    }

    fn input() -> QsaInput<'static> {
        QsaInput { revision: REVIEWED_REVISION, qsa_layer_count: 12, padded_context: 524288,
            indexer_head_size: 128, indexer_query_heads: 16, pool_ratio: 4,
            indexer_top_k: 2048, ubatch: 64 }
    }

    #[test]
    fn qsa_and_ple_match_shared_python_engineering_vectors() {
        let vectors: Vec<Vector> = serde_json::from_str(include_str!(
            "../../tests/fixtures/h03-qsa-ple-workspace-vectors.json"
        )).unwrap();
        assert_eq!(vectors.len(), 5);
        for v in vectors {
            let w = qsa_workspace(QsaInput {
                revision: REVIEWED_REVISION, qsa_layer_count: v.layers,
                padded_context: v.cells, indexer_head_size: v.dim,
                indexer_query_heads: v.heads, pool_ratio: v.ratio,
                indexer_top_k: v.top, ubatch: v.ubatch,
            }).unwrap();
            let observed = vec![w.pool_count_padded, w.new_pool_count, w.selection_width,
                w.pool_input_bytes, w.raw_and_pooled_gather_bytes, w.pool_reduction_norm_rotation_bytes,
                w.projection_and_query_bytes, w.score_output_and_copy_bytes,
                w.indexer_cpu_key_conversion_bytes, w.unfused_full_mask_bytes,
                w.selection_intermediate_bytes, w.total_bytes];
            assert_eq!(observed, v.expected);
            let [table, row, page, heads, batch] = v.ple;
            assert_eq!(ple_active_page_span(REVIEWED_REVISION, table, row, page, heads, batch),
                Ok(v.ple_expected));
        }
    }

    #[test]
    fn qsa_refuses_revision_and_inconsistent_geometry() {
        let mut v = input();
        v.revision = &REVIEWED_REVISION[..7];
        assert_eq!(qsa_workspace(v), Err(WorkspaceError::Revision));
        let mut v = input(); v.pool_ratio = 0;
        assert_eq!(qsa_workspace(v), Err(WorkspaceError::InvalidGeometry));
        let mut v = input(); v.pool_ratio = 1;
        assert_eq!(qsa_workspace(v), Err(WorkspaceError::InvalidGeometry));
        let mut v = input(); v.indexer_top_k = 2049;
        assert_eq!(qsa_workspace(v), Err(WorkspaceError::InvalidGeometry));
        let mut v = input(); v.padded_context += 1;
        assert_eq!(qsa_workspace(v), Err(WorkspaceError::InvalidGeometry));
        let mut v = input(); v.ubatch = 0;
        assert_eq!(qsa_workspace(v), Err(WorkspaceError::InvalidGeometry));
        let mut v = input(); v.qsa_layer_count = 513;
        assert_eq!(qsa_workspace(v), Err(WorkspaceError::InvalidGeometry));
        let mut v = input(); v.qsa_layer_count = 0;
        assert_eq!(qsa_workspace(v), Ok(QsaWorkspace::default()));
        let mut v = input(); v.qsa_layer_count = 1;
        assert_eq!(qsa_workspace(v), qsa_workspace(input()));
    }

    #[test]
    fn qsa_and_ple_refuse_overflow_and_missing_dimensions() {
        let mut v = input(); v.indexer_head_size = u64::MAX;
        assert_eq!(qsa_workspace(v), Err(WorkspaceError::Overflow));
        let mut v = input(); v.padded_context = u64::MAX - 255; v.ubatch = v.padded_context;
        assert_eq!(qsa_workspace(v), Err(WorkspaceError::Overflow));
        assert_eq!(ple_active_page_span("unknown", 1, 1, 1, 1, 1), Err(WorkspaceError::Revision));
        assert_eq!(ple_active_page_span(REVIEWED_REVISION, 1, 2, 1, 1, 1), Err(WorkspaceError::InvalidGeometry));
        assert_eq!(ple_active_page_span(REVIEWED_REVISION, 1, 1, 0, 1, 1), Err(WorkspaceError::InvalidGeometry));
        assert_eq!(ple_active_page_span(REVIEWED_REVISION, u64::MAX, u64::MAX, 4096, 1, 1), Err(WorkspaceError::Overflow));
        assert_eq!(ple_active_page_span(REVIEWED_REVISION, 100, 2, 4, u64::MAX, 2), Err(WorkspaceError::Overflow));
    }
}
