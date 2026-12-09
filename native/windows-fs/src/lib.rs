//! Narrow Windows OS evidence boundary for local model quarantine.
//! No path acquisition, mutation, ACL repair, download or execution.
//! Unsafe is confined to documented OS calls in the Windows adapter.
#![deny(unsafe_op_in_unsafe_fn)]
#[cfg(any(windows,test))]
mod policy;
#[cfg(windows)]
mod native;
#[cfg(windows)]
pub use native::{inspect_directory_chain,inspect_private,DirectoryChainEvidence,InspectError,ObjectKind,PrivateIdentity};

#[cfg(windows)]
pub use native::{private_volume_capacity,PrivateVolumeCapacity};
