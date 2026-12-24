//! The trust store in Autoference's own folder on Windows, reached by the path
//! that was read back from the held folder.
#![cfg(windows)]
use autoference_core::runtime::trust::TrustState;
use autoference_storage::runtime_trust::{RuntimeTrustStore, STORE_FILE};

#[test]
fn a_decision_is_kept_in_the_private_folder() {
    let root = std::env::temp_dir().join(format!("autoference-trust-{}", std::process::id()));
    let identity = "a".repeat(64);
    let (held, path) = autoference_windows_fs::private_folder(&root).unwrap();
    RuntimeTrustStore::open_at(&path.join(STORE_FILE)).unwrap().revoke(&identity).unwrap();
    drop(held);
    let (held, path) = autoference_windows_fs::private_folder(&root).unwrap();
    let store = RuntimeTrustStore::open_at(&path.join(STORE_FILE)).unwrap();
    assert_eq!(store.state(&identity), Ok(TrustState::Revoked));
    assert!(root.join(STORE_FILE).is_file());
    drop((store, held));
    std::fs::remove_dir_all(&root).unwrap();
}
