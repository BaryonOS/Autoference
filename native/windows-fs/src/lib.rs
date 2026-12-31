//! Narrow Windows OS evidence boundary for local model quarantine.
//! Handle observations and bounded provisioning of the fixed private child.
//! Unsafe is confined to documented OS calls in the Windows adapter.
#![deny(unsafe_op_in_unsafe_fn)]
#[cfg(any(windows,test))]
mod policy;
#[cfg(any(all(windows, target_pointer_width = "64"), test))]
mod processors;
#[cfg(windows)]
pub mod dialog;
#[cfg(windows)]
pub mod listener;
#[cfg(windows)]
pub mod program;
#[cfg(all(windows, target_pointer_width = "64"))]
pub mod readings;
#[cfg(windows)]
pub mod job;
#[cfg(windows)]
pub mod moves;
#[cfg(windows)]
mod native;
#[cfg(windows)]
pub use native::{
    inspect_directory_chain, inspect_private, inspect_private_stage_child, private_volume_capacity,
    create_private_folder, create_private_stage, private_folder, provision_private_quarantine, DirectoryChainEvidence, InspectError, ObjectKind, PrivateIdentity, PrivateJournalFiles,
    PrivateVolumeCapacity, QUARANTINE_DIRECTORY,
};
