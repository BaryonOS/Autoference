//! Drive the repeated v6 prefix workload (`v6_repetition::Plan`) over one
//! trusted tokenized prompt and caller-run measurements. The first fault,
//! timeout, cancellation or resource refusal refuses the whole run: no
//! partial statistics. No endpoint, process or execution authority.
use crate::inference_measurement::{GuardedStreamError, MeasurementError, PrefixRun};
use crate::runtime::stream::StreamError;
use crate::supervision::StopReason;
use autoference_contracts::qualification::{
    v6_repetition::{Fault, Observation, Plan, Run},
    v6_workload::Cache,
};
use serde_json::Value;

/// Why a repeated run produced no manifest.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Reason {
    Fault(Fault),
    Timeout,
    Cancelled,
    /// Another guard stop (controller lost, protocol fault).
    Stopped(StopReason),
    /// The caller's resource sampler or progress report refused.
    Resource,
    Measurement(MeasurementError),
}

impl From<MeasurementError> for Reason {
    fn from(error: MeasurementError) -> Self {
        match error {
            MeasurementError::Codec(StreamError::Deadline) => Self::Timeout,
            MeasurementError::Codec(StreamError::Cancelled) => Self::Cancelled,
            // The codec already refuses occupancy mismatches, a cached cold
            // step and a prompt-cache step without a cache count as one
            // token-accounting error, before any contract classification.
            // shortcut: these three share `Occupancy` end to end; upgrade
            // when the R-owned codec reports which accounting rule failed.
            MeasurementError::Codec(StreamError::TokenMismatch) => Self::Fault(Fault::Occupancy),
            MeasurementError::Codec(StreamError::InvalidTiming) | MeasurementError::InvalidClock => {
                Self::Fault(Fault::Timing)
            }
            error => Self::Measurement(error),
        }
    }
}

impl<E> From<GuardedStreamError<E>> for Reason {
    fn from(error: GuardedStreamError<E>) -> Self {
        match error {
            GuardedStreamError::Stopped(StopReason::Deadline) => Self::Timeout,
            GuardedStreamError::Stopped(StopReason::Cancelled) => Self::Cancelled,
            GuardedStreamError::Stopped(other) => Self::Stopped(other),
            GuardedStreamError::Caller(_) => Self::Resource,
            GuardedStreamError::Measurement(error) => error.into(),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Refused {
    pub repetition: u32,
    pub phase: Cache,
    pub reason: Reason,
}

/// Run every step of `plan` in order over the same prompt IDs. `step(run,
/// repetition, index)` performs `run.measure(index, ..)` (0 cold, 1 populate,
/// 2 warm), for example through `run_guarded_stream` finished with
/// `ColdMeasurement::finish_observed`. Returns the manifest only when every
/// step was observed and accepted.
pub fn run_repetitions(
    plan: Plan,
    tokenized: &[i64],
    mut step: impl FnMut(&PrefixRun, u32, usize) -> Result<Observation, Reason>,
) -> Result<Value, Refused> {
    let prefix = PrefixRun::new(tokenized);
    let mut run = Run::new(plan);
    let mut last = (0, Cache::Cold);
    while let Some((repetition, request)) = run.expected() {
        last = (repetition, request.cache());
        let refused = |reason| Refused { repetition, phase: request.cache(), reason };
        let prefix = prefix.as_ref().map_err(|error| refused((*error).into()))?;
        let index = match request.cache() { Cache::Cold => 0, Cache::Populate => 1, Cache::Warm => 2 };
        let observation = step(prefix, repetition, index).map_err(refused)?;
        run.accept(&observation).map_err(|fault| refused(Reason::Fault(fault)))?;
    }
    run.manifest().map_err(|fault| Refused { repetition: last.0, phase: last.1,
        reason: Reason::Fault(fault) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codec_deadline_and_cancel_are_timeout_and_cancellation() {
        let codec = |e| Reason::from(MeasurementError::Codec(e));
        assert_eq!(codec(StreamError::Deadline), Reason::Timeout);
        assert_eq!(codec(StreamError::Cancelled), Reason::Cancelled);
        assert_eq!(codec(StreamError::Closed), Reason::Measurement(MeasurementError::Codec(StreamError::Closed)));
    }
}
