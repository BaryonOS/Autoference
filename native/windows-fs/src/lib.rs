//! Narrow Windows OS evidence boundary for local model quarantine.
//! Handle observations and bounded provisioning of the fixed private child.
//! Unsafe is confined to documented OS calls in the Windows adapter.
#![deny(unsafe_op_in_unsafe_fn)]
#[cfg(any(windows,test))]
mod policy;
#[cfg(any(all(windows, target_pointer_width = "64"), test))]
mod processors;
#[cfg(windows)]
pub mod listener;
#[cfg(all(windows, target_pointer_width = "64"))]
pub mod readings;
#[cfg(windows)]
mod native;
#[cfg(windows)]
pub use native::{
    inspect_directory_chain, inspect_private, inspect_private_stage_child, private_volume_capacity,
    provision_private_quarantine, DirectoryChainEvidence, InspectError, ObjectKind, PrivateIdentity, PrivateJournalFiles,
    PrivateVolumeCapacity, QUARANTINE_DIRECTORY,
};
