//! Native startup probe for the app-owned closed fixture outbox.
use std::path::PathBuf;

pub(crate) struct OfflineOutbox(pub(crate) &'static str);

impl OfflineOutbox {
    pub(crate) fn from_launch(directory: Option<PathBuf>) -> Self {
        #[cfg(debug_assertions)]
        if std::env::var("AUTOFERENCE_STARTUP_PROBE").as_deref() == Ok("1") {
            if let (Some(directory), Ok(step)) =
                (directory, std::env::var("AUTOFERENCE_FIXTURE_OUTBOX_STEP"))
            {
                return Self(exercise(directory, &step).unwrap_or_else(|code| {
                    eprintln!("essential-offline-outbox-error:{code}");
                    "unavailable"
                }));
            }
            return Self("unconfigured");
        }
        let _ = directory;
        Self("unconfigured")
    }
}

#[cfg(debug_assertions)]
fn exercise(directory: PathBuf, step: &str) -> Result<&'static str, &'static str> {
    use autoference_core::participation::Disclosure;
    use autoference_storage::collective_outbox::{
        FixtureOutbox, OutboxError, OutboxState, ReceiptEffect,
    };

    let outbox_error = |error| match error {
        OutboxError::Unavailable => "storage_unavailable",
        OutboxError::Refused => "transition_refused",
        OutboxError::InvalidReceipt => "invalid_receipt",
    };
    let vector: serde_json::Value = serde_json::from_str(include_str!(
        "../../../native/contracts/src/collective_fixture/fixtures/closed-receipt-vector.json"
    ))
    .map_err(|_| "invalid_fixture")?;
    let hex = vector["expected"].as_str().ok_or("invalid_fixture")?;
    if !hex.is_ascii() || hex.len() != 64 {
        return Err("invalid_fixture");
    }
    let mut sample = [0; 32];
    for (index, byte) in sample.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[2 * index..2 * index + 2], 16)
            .map_err(|_| "invalid_fixture")?;
    }
    let disclosure = Disclosure::new(1, 1, [1; 32], sample).ok_or("invalid_fixture")?;
    let mut outbox = FixtureOutbox::new(
        directory.join("collective-outbox-fixture-v1.sqlite3"),
        disclosure,
    );
    let response = |key: &str| {
        vector[key]
            .as_str()
            .map(str::as_bytes)
            .ok_or("invalid_fixture")
    };
    match step {
        "enqueue" => {
            outbox.acknowledge_fixture(10).map_err(outbox_error)?;
            outbox.enqueue(10).map_err(outbox_error)?;
        }
        "claim" => {
            outbox.acknowledge_fixture(10).map_err(outbox_error)?;
            outbox.claim(10).map_err(outbox_error)?;
        }
        "resume" => {
            outbox.acknowledge_fixture(20).map_err(outbox_error)?;
            outbox.claim(20).map_err(outbox_error)?;
            if outbox
                .reconcile_lookup(20, response("lookup")?)
                .map_err(outbox_error)?
                != ReceiptEffect::Recorded
                || outbox
                    .reconcile_submit(20, response("replay")?)
                    .map_err(outbox_error)?
                    != ReceiptEffect::Duplicate
            {
                return Err("unexpected_receipt_disposition");
            }
            return Ok("receipt_deduplicated");
        }
        "withdraw" => outbox.withdraw().map_err(outbox_error)?,
        "late_receipt" => {
            if outbox.acknowledge_fixture(30) != Err(OutboxError::Refused)
                || outbox.reconcile_submit(30, response("submit")?) != Err(OutboxError::Refused)
                || outbox.state().map_err(outbox_error)? != OutboxState::Withdrawn
            {
                return Err("withdrawal_not_enforced");
            }
            return Ok("late_receipt_refused");
        }
        "observe" => {}
        _ => return Err("unknown_step"),
    }
    Ok(match outbox.state().map_err(outbox_error)? {
        OutboxState::Empty => "empty",
        OutboxState::Pending => "pending",
        OutboxState::Claimed => "claimed",
        OutboxState::Received => "received",
        OutboxState::Withdrawn => "withdrawn",
    })
}
