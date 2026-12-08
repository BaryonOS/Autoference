//! Shared software-only leaf-process cleanup helper. Not production containment.
use std::io;
use std::process::Child;

/// Only a handle returned from our own spawn can be terminated. Never reuse
/// a PID after reaping; a successful terminal record requires observed reaping.
pub(super) struct OwnedChild(pub Child);

impl OwnedChild {
    pub(super) fn terminate(&mut self) -> io::Result<()> {
        if self.0.try_wait()?.is_some() {
            return Ok(());
        }
        match self.0.kill() {
            Ok(()) => self.0.wait().map(|_| ()),
            Err(error) => {
                if self.0.try_wait()?.is_some() {
                    Ok(())
                } else {
                    Err(error)
                }
            }
        }
    }
}

impl Drop for OwnedChild {
    fn drop(&mut self) {
        let _ = self.terminate();
    }
}

