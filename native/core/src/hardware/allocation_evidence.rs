//! H03.2 fixture-only numeric reconciliation of normalized Qwen4Exp
//! allocation records. The R-owned future decoder must prove ordering,
//! completeness, source ownership and selected-device association. No raw
//! logs, backend-name parsing, runtime trust or admission is provided here.
use crate::runtime::{KvPrecision, REFERENCE_CONTEXT, REVIEWED_REVISION};

const MAX_BUFFERS: usize = 64;
const MAX_COMPUTE_RECORDS: usize = 256;
// All comparisons use exact 1/200-byte units. A printed hundredth of
// a MiB is 2*MiB units; 0.025 MiB tolerance is 5*MiB units.
// The 12% envelope is 224 units per expected byte.
const MIB: u128 = 1024 * 1024;
const TOLERANCE: u128 = 5 * MIB;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CacheKind {
    TargetRegular, TargetIndexer, DraftRegular, DraftIndexer,
}

impl CacheKind {
    fn indexer(self) -> bool {
        matches!(self, Self::TargetIndexer | Self::DraftIndexer)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Backend {
    Cpu, CpuMapped, VulkanHost, SelectedDevice, Unknown,
}

impl Backend {
    fn index(self) -> Option<usize> {
        match self {
            Self::Cpu => Some(0), Self::CpuMapped => Some(1), Self::VulkanHost => Some(2),
            Self::SelectedDevice => Some(3), Self::Unknown => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BufferRecord {
    pub backend: Backend,
    pub mib_hundredths: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ExpectedBuffer {
    pub raw_bytes: u64,
    pub device_bound_bytes: u64,
    /// Only a separate verified placement contract could establish this
    /// value. Here it is a synthetic expectation, not a proof.
    pub exact_device_payload_bytes: Option<u64>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ExpectedCache {
    pub kind: CacheKind,
    pub cells: u64,
    pub layers: u16,
    pub k_precision: KvPrecision,
    pub v_precision: KvPrecision,
    pub k_bytes: u64,
    pub v_bytes: u64,
    pub buffer: ExpectedBuffer,
}

pub struct ReportedCache<'a> {
    pub kind: CacheKind,
    pub cells: u64,
    pub layers: u16,
    pub sequences: u16,
    pub streams: u16,
    pub k_precision: KvPrecision,
    pub v_precision: KvPrecision,
    pub k_mib_hundredths: u64,
    pub v_mib_hundredths: u64,
    pub total_mib_hundredths: u64,
    /// The future decoder must establish that this marker is between the
    /// corresponding regular and indexer summaries. No raw parsing here.
    pub ordered_indexer_marker_cells: Option<u64>,
    pub buffers: &'a [BufferRecord],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BufferTotals {
    pub host_mib_hundredths: u64,
    pub device_mib_hundredths: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EvidenceError {
    Revision, InvalidExpectation, MissingOrAmbiguous, Geometry, UnknownBackend,
    Envelope, Placement, Overflow,
}

fn units(hundredths: u64) -> u128 { u128::from(hundredths) * 2 * MIB }
fn raw_units(bytes: u64) -> u128 { u128::from(bytes) * 200 }
fn upper_units(bytes: u64) -> u128 { u128::from(bytes) * 224 }

fn near_report(value: u64, expected_bytes: u64) -> bool {
    units(value).abs_diff(raw_units(expected_bytes)) <= TOLERANCE
}

fn reconcile_buffers(
    expected: ExpectedBuffer, records: &[BufferRecord],
) -> Result<BufferTotals, EvidenceError> {
    use EvidenceError::*;
    if expected.device_bound_bytes > expected.raw_bytes ||
        expected.exact_device_payload_bytes.is_some_and(|x| x > expected.device_bound_bytes) {
        return Err(InvalidExpectation);
    }
    if records.len() > MAX_BUFFERS || (records.is_empty() && expected.raw_bytes > 0) {
        return Err(MissingOrAmbiguous);
    }
    let mut result = BufferTotals { host_mib_hundredths: 0, device_mib_hundredths: 0 };
    for record in records {
        let index = record.backend.index().ok_or(UnknownBackend)?;
        let slot = if index == 3 { &mut result.device_mib_hundredths }
            else { &mut result.host_mib_hundredths };
        *slot = slot.checked_add(record.mib_hundredths).ok_or(Overflow)?;
    }
    let tol = TOLERANCE * records.len().max(1) as u128;
    let host = units(result.host_mib_hundredths);
    let device = units(result.device_mib_hundredths);
    let total = host + device;
    if total < raw_units(expected.raw_bytes).saturating_sub(tol) ||
        total > upper_units(expected.raw_bytes) + tol {
        return Err(Envelope);
    }
    if (expected.device_bound_bytes == 0 && device > 0) ||
        device > upper_units(expected.device_bound_bytes) + tol {
        return Err(Placement);
    }
    if let Some(exact) = expected.exact_device_payload_bytes {
        if device < raw_units(exact).saturating_sub(tol) || device > upper_units(exact) + tol {
            return Err(Placement);
        }
    }
    Ok(result)
}

/// Reconcile complete ordered normalized cache summaries against synthetic
/// expectations. Success only means numeric fixture agreement, never that
/// a runtime has actually been observed or authenticated.
pub fn reconcile_cache_fixture(
    revision: &str, draft: bool, expected: &[ExpectedCache], reported: &[ReportedCache<'_>],
) -> Result<Vec<BufferTotals>, EvidenceError> {
    use EvidenceError::*;
    if revision != REVIEWED_REVISION { return Err(Revision); }
    let order = [CacheKind::TargetRegular, CacheKind::TargetIndexer,
        CacheKind::DraftRegular, CacheKind::DraftIndexer];
    let count = if draft { 4 } else { 2 };
    if expected.len() != count || reported.len() != count {
        return Err(MissingOrAmbiguous);
    }
    let cells = expected[0].cells;
    if cells < u64::from(REFERENCE_CONTEXT) || cells % 256 != 0 { return Err(InvalidExpectation); }
    let mut result = Vec::with_capacity(count);
    for i in 0..count {
        let e = expected[i];
        let r = &reported[i];
        let raw = e.k_bytes.checked_add(e.v_bytes).ok_or(Overflow)?;
        if e.kind != order[i] || e.cells != cells || e.layers == 0 || e.layers > 512 ||
            e.k_bytes == 0 || (e.kind.indexer() != (e.v_bytes == 0)) ||
            e.buffer.raw_bytes != raw ||
            (i % 2 == 1 && (e.layers != expected[i-1].layers ||
                e.k_precision != expected[i-1].k_precision ||
                e.v_precision != expected[i-1].v_precision)) {
            return Err(InvalidExpectation);
        }
        let marker = if e.kind.indexer() { Some(cells) } else { None };
        if r.kind != e.kind || r.cells != cells || r.layers != e.layers ||
            r.sequences != 1 || r.streams != 1 || r.k_precision != e.k_precision ||
            r.v_precision != e.v_precision || r.ordered_indexer_marker_cells != marker ||
            !near_report(r.k_mib_hundredths, e.k_bytes) ||
            !near_report(r.v_mib_hundredths, e.v_bytes) ||
            !near_report(r.total_mib_hundredths, raw) {
            return Err(Geometry);
        }
        result.push(reconcile_buffers(e.buffer, r.buffers)?);
    }
    Ok(result)
}

/// Recurrent and rollback payload are separate from regular/indexer caches.
pub fn reconcile_recurrent_fixture(
    revision: &str, expected: ExpectedBuffer, records: &[BufferRecord],
) -> Result<BufferTotals, EvidenceError> {
    if revision != REVIEWED_REVISION { return Err(EvidenceError::Revision); }
    reconcile_buffers(expected, records)
}

/// Repeated compute arena reports use the maximum for each backend and
/// context, not a sum of repeated reservations. Preserve host/device sums
/// separately, and enforce the reference's host-per-context and aggregate
/// device scratch envelopes. No observed peak or residency claim.
pub fn reconcile_compute_fixture(
    revision: &str, context_records: &[&[BufferRecord]], host_limits: &[u64],
    device_limit: u64,
) -> Result<Vec<BufferTotals>, EvidenceError> {
    use EvidenceError::*;
    if revision != REVIEWED_REVISION { return Err(Revision); }
    if !(1..=2).contains(&context_records.len()) || host_limits.len() != context_records.len() {
        return Err(MissingOrAmbiguous);
    }
    let mut results = Vec::with_capacity(context_records.len());
    let mut device_sum = 0u128;
    for (&records, &host_limit) in context_records.iter().zip(host_limits) {
        if records.is_empty() || records.len() > MAX_COMPUTE_RECORDS {
            return Err(MissingOrAmbiguous);
        }
        let mut maxima = [None::<u64>; 4];
        for record in records {
            let index = record.backend.index().ok_or(UnknownBackend)?;
            maxima[index] = Some(maxima[index].unwrap_or(0).max(record.mib_hundredths));
        }
        let count = maxima.iter().flatten().count() as u128;
        let host = maxima[..3].iter().flatten().try_fold(0u64, |a, b|
            a.checked_add(*b).ok_or(Overflow))?;
        let device = maxima[3].unwrap_or(0);
        if units(host) > raw_units(host_limit) + TOLERANCE * count {
            return Err(Envelope);
        }
        device_sum += units(device);
        results.push(BufferTotals { host_mib_hundredths: host, device_mib_hundredths: device });
    }
    if (device_limit == 0 && device_sum > 0) ||
        device_sum > raw_units(device_limit) + TOLERANCE * context_records.len() as u128 {
        return Err(Placement);
    }
    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::*;
    const M: u64 = 1024 * 1024;
    fn record(backend: Backend, hundredths: u64) -> BufferRecord {
        BufferRecord { backend, mib_hundredths: hundredths }
    }
    fn expectations() -> [ExpectedCache; 2] {
        let regular = ExpectedCache {
            kind: CacheKind::TargetRegular, cells: 524288, layers: 2,
            k_precision: KvPrecision::Q8_0, v_precision: KvPrecision::Q8_0,
            k_bytes: 10*M, v_bytes: 10*M,
            buffer: ExpectedBuffer { raw_bytes: 20*M, device_bound_bytes: 0,
                exact_device_payload_bytes: None },
        };
        let indexer = ExpectedCache { kind: CacheKind::TargetIndexer,
            k_bytes: 5*M, v_bytes: 0,
            buffer: ExpectedBuffer { raw_bytes: 5*M, ..regular.buffer }, ..regular };
        [regular, indexer]
    }
    fn observed<'a>(e: ExpectedCache, buffers: &'a [BufferRecord]) -> ReportedCache<'a> {
        ReportedCache {
            kind: e.kind, cells: e.cells, layers: e.layers, sequences: 1, streams: 1,
            k_precision: e.k_precision, v_precision: e.v_precision,
            k_mib_hundredths: e.k_bytes/M*100, v_mib_hundredths: e.v_bytes/M*100,
            total_mib_hundredths: (e.k_bytes+e.v_bytes)/M*100,
            ordered_indexer_marker_cells: e.kind.indexer().then_some(e.cells), buffers,
        }
    }

    #[test]
    fn exact_ordered_regular_and_k_only_indexer_fixture_agrees() {
        let e = expectations();
        let host_regular = [record(Backend::Cpu, 2000)];
        let host_indexer = [record(Backend::CpuMapped, 500)];
        let mut r = [observed(e[0], &host_regular), observed(e[1], &host_indexer)];
        let expected = vec![BufferTotals { host_mib_hundredths: 2000, device_mib_hundredths: 0 },
            BufferTotals { host_mib_hundredths: 500, device_mib_hundredths: 0 }];
        assert_eq!(reconcile_cache_fixture(REVIEWED_REVISION, false, &e, &r), Ok(expected));
        // Tolerance is 2.5 hundredths MiB; 2 is within, 3 is outside.
        r[0].k_mib_hundredths += 2;
        assert!(reconcile_cache_fixture(REVIEWED_REVISION, false, &e, &r).is_ok());
        r[0].k_mib_hundredths += 1;
        assert_eq!(reconcile_cache_fixture(REVIEWED_REVISION, false, &e, &r), Err(EvidenceError::Geometry));
    }

    #[test]
    fn missing_marker_precision_wrong_context_and_draft_ambiguity_refuse() {
        let e = expectations();
        let a = [record(Backend::Cpu, 2000)];
        let b = [record(Backend::Cpu, 500)];
        let mut r = [observed(e[0], &a), observed(e[1], &b)];
        assert_eq!(reconcile_cache_fixture("unknown", false, &e, &r), Err(EvidenceError::Revision));
        assert_eq!(reconcile_cache_fixture(REVIEWED_REVISION, true, &e, &r), Err(EvidenceError::MissingOrAmbiguous));
        r[1].ordered_indexer_marker_cells = None;
        assert_eq!(reconcile_cache_fixture(REVIEWED_REVISION, false, &e, &r), Err(EvidenceError::Geometry));
        r[1] = observed(e[1], &b); r[1].v_mib_hundredths = 100;
        assert_eq!(reconcile_cache_fixture(REVIEWED_REVISION, false, &e, &r), Err(EvidenceError::Geometry));
        r[1] = observed(e[1], &b); r[1].k_precision = KvPrecision::F16;
        assert_eq!(reconcile_cache_fixture(REVIEWED_REVISION, false, &e, &r), Err(EvidenceError::Geometry));
        r[1] = observed(e[1], &b); r[1].cells += 256;
        assert_eq!(reconcile_cache_fixture(REVIEWED_REVISION, false, &e, &r), Err(EvidenceError::Geometry));
    }

    #[test]
    fn buffer_envelope_and_selected_device_require_noncontradictory_bounds() {
        let e = ExpectedBuffer { raw_bytes: 10*M, device_bound_bytes: 4*M,
            exact_device_payload_bytes: Some(4*M) };
        let good = [record(Backend::Cpu, 600), record(Backend::SelectedDevice, 400)];
        assert!(reconcile_recurrent_fixture(REVIEWED_REVISION, e, &good).is_ok());
        for (records, error) in [
            (vec![record(Backend::Cpu, 1000)], EvidenceError::Placement),
            (vec![record(Backend::Cpu, 500),record(Backend::SelectedDevice,500)], EvidenceError::Placement),
            (vec![record(Backend::Cpu, 400),record(Backend::SelectedDevice,400)], EvidenceError::Envelope),
            (vec![record(Backend::Cpu, 800),record(Backend::SelectedDevice,400)], EvidenceError::Envelope),
            (vec![record(Backend::Unknown, 1000)], EvidenceError::UnknownBackend),
            (vec![], EvidenceError::MissingOrAmbiguous),
        ] {
            assert_eq!(reconcile_recurrent_fixture(REVIEWED_REVISION, e, &records), Err(error));
        }
        let zero = ExpectedBuffer { raw_bytes: 10*M, device_bound_bytes: 0,
            exact_device_payload_bytes: None };
        assert_eq!(reconcile_recurrent_fixture(REVIEWED_REVISION, zero,
            &[record(Backend::Cpu, 999), record(Backend::SelectedDevice, 1)]),
            Err(EvidenceError::Placement));
        assert_eq!(reconcile_recurrent_fixture(REVIEWED_REVISION, e,
            &vec![record(Backend::Cpu, 0); MAX_BUFFERS+1]), Err(EvidenceError::MissingOrAmbiguous));
        assert_eq!(reconcile_recurrent_fixture(REVIEWED_REVISION, e,
            &[record(Backend::Cpu, u64::MAX), record(Backend::Cpu, 1)]), Err(EvidenceError::Overflow));
    }

    #[test]
    fn compute_reuses_per_backend_maxima_and_checks_separate_contexts() {
        let target = [record(Backend::Cpu, 100), record(Backend::Cpu, 200),
            record(Backend::VulkanHost, 100), record(Backend::SelectedDevice, 400)];
        let draft = [record(Backend::CpuMapped, 100), record(Backend::SelectedDevice, 100)];
        let good = reconcile_compute_fixture(REVIEWED_REVISION, &[&target, &draft], &[3*M, M], 5*M).unwrap();
        assert_eq!(good, vec![BufferTotals { host_mib_hundredths: 300, device_mib_hundredths: 400 },
            BufferTotals { host_mib_hundredths: 100, device_mib_hundredths: 100 }]);
        assert_eq!(reconcile_compute_fixture(REVIEWED_REVISION, &[&target, &draft], &[2*M, M], 5*M), Err(EvidenceError::Envelope));
        assert_eq!(reconcile_compute_fixture(REVIEWED_REVISION, &[&target, &draft], &[3*M, M], 4*M), Err(EvidenceError::Placement));
        assert_eq!(reconcile_compute_fixture(REVIEWED_REVISION, &[&[]], &[M], M), Err(EvidenceError::MissingOrAmbiguous));
    }
    #[test]
    fn normalized_evidence_agrees_with_shared_python_positive_negative_vectors() {
        #[derive(serde::Deserialize)]
        struct Vector {
            regular_k_delta: u64, marker: bool, indexer_v: u64, regular_host: u64,
            unknown_backend: bool, compute: Vec<u64>, ok: bool,
        }
        let vectors: Vec<Vector> = serde_json::from_str(include_str!(
            "../../tests/fixtures/h03-allocation-evidence-vectors.json"
        )).unwrap();
        assert_eq!(vectors.len(), 8);
        for v in vectors {
            let e = expectations();
            let a = [record(if v.unknown_backend { Backend::Unknown } else { Backend::Cpu }, v.regular_host)];
            let b = [record(Backend::Cpu, 500)];
            let mut r = [observed(e[0], &a), observed(e[1], &b)];
            r[0].k_mib_hundredths += v.regular_k_delta;
            r[1].ordered_indexer_marker_cells = v.marker.then_some(524288);
            r[1].v_mib_hundredths = v.indexer_v;
            let compute: Vec<_> = v.compute.into_iter().map(|x| record(Backend::Cpu, x)).collect();
            let result = reconcile_cache_fixture(REVIEWED_REVISION, false, &e, &r)
                .and_then(|_| reconcile_compute_fixture(REVIEWED_REVISION, &[&compute], &[3*M], 0));
            assert_eq!(result.is_ok(), v.ok);
            if let Ok(result) = result { assert_eq!(result[0].host_mib_hundredths, 200); }
        }
    }

    #[test]
    fn separate_draft_summaries_and_markers_are_required() {
        let target = expectations();
        let e = [target[0], target[1],
            ExpectedCache { kind: CacheKind::DraftRegular, ..target[0] },
            ExpectedCache { kind: CacheKind::DraftIndexer, ..target[1] }];
        let a = [record(Backend::Cpu, 2000)];
        let b = [record(Backend::Cpu, 500)];
        let mut r = [observed(e[0], &a), observed(e[1], &b), observed(e[2], &a), observed(e[3], &b)];
        assert_eq!(reconcile_cache_fixture(REVIEWED_REVISION, true, &e, &r).unwrap().len(), 4);
        r.swap(1, 3);
        assert_eq!(reconcile_cache_fixture(REVIEWED_REVISION, true, &e, &r), Err(EvidenceError::Geometry));
    }

}
