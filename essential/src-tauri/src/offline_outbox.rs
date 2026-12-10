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
                return Self(exercise(directory, &step).unwrap_or("unavailable"));
            }
            return Self("unconfigured");
        }
        let _ = directory;
        Self("unconfigured")
    }
}

#[cfg(debug_assertions)]
fn exercise(directory: PathBuf, step: &str) -> Option<&'static str> {
    use autoference_core::participation::Disclosure;
    use autoference_storage::collective_outbox::{
        FixtureOutbox, OutboxError, OutboxState, ReceiptEffect,
    };

    let vector: serde_json::Value = serde_json::from_str(include_str!(
        "../../../native/contracts/src/collective_fixture/fixtures/closed-receipt-vector.json"
    ))
    .ok()?;
    let hex = vector["expected"].as_str()?;
    if !hex.is_ascii() || hex.len() != 64 {
        return None;
    }
    let mut sample = [0; 32];
    for (index, byte) in sample.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[2 * index..2 * index + 2], 16).ok()?;
    }
    let disclosure = Disclosure::new(1, 1, [1; 32], sample)?;
    let mut outbox = FixtureOutbox::new(
        directory.join("collective-outbox-fixture-v1.sqlite3"),
        disclosure,
    );
    let response = |key: &str| vector[key].as_str().map(str::as_bytes);
    match step {
        "enqueue" => {
            outbox.acknowledge_fixture(10).ok()?;
            outbox.enqueue(10).ok()?;
        }
        "claim" => {
            outbox.acknowledge_fixture(10).ok()?;
            outbox.claim(10).ok()?;
        }
        "resume" => {
            outbox.acknowledge_fixture(20).ok()?;
            outbox.claim(20).ok()?;
            if outbox.reconcile_lookup(20, response("lookup")?) != Ok(ReceiptEffect::Recorded)
                || outbox.reconcile_submit(20, response("replay")?) != Ok(ReceiptEffect::Duplicate)
            {
                return None;
            }
            return Some("receipt_deduplicated");
        }
        "withdraw" => outbox.withdraw().ok()?,
        "late_receipt" => {
            if outbox.acknowledge_fixture(30) != Err(OutboxError::Refused)
                || outbox.reconcile_submit(30, response("submit")?) != Err(OutboxError::Refused)
                || outbox.state().ok()? != OutboxState::Withdrawn
            {
                return None;
            }
            return Some("late_receipt_refused");
        }
        "observe" => {}
        _ => return None,
    }
    Some(match outbox.state().ok()? {
        OutboxState::Empty => "empty",
        OutboxState::Pending => "pending",
        OutboxState::Claimed => "claimed",
        OutboxState::Received => "received",
        OutboxState::Withdrawn => "withdrawn",
    })
}
