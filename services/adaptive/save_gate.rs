//! The shell's one exchange carries both document and private snapshots.
//! A late reply is ambiguous even if it has the expected length. Do not
//! release the exchange for any later write until a positive reply.
#![forbid(unsafe_code)]
use super::tree::Error;
use core::sync::atomic::{AtomicBool, Ordering};

pub struct SaveGate(AtomicBool);
impl SaveGate {
    pub const fn new() -> Self {
        Self(AtomicBool::new(false))
    }
    pub fn submit(&self, send: impl FnOnce() -> Result<(), Error>) -> Result<(), Error> {
        if self.0.swap(true, Ordering::AcqRel) {
            return Err(Error::Uncertain);
        }
        send()?;
        self.0.store(false, Ordering::Release);
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn timeout_blocks_both_lanes_before_next_copy() {
        let gate = SaveGate::new();
        let mut page = [0; 4];
        // Positive acknowledgment permits reuse by the second volume.
        gate.submit(|| {
            page.copy_from_slice(b"home");
            Ok(())
        })
        .unwrap();
        let result = gate.submit(|| {
            page.copy_from_slice(b"apps");
            assert_eq!(gate.submit(|| panic!("in flight")), Err(Error::Uncertain));
            Err(Error::Uncertain)
        });
        assert_eq!(result, Err(Error::Uncertain));
        // Both subsequent requests would also have acknowledged 4 bytes.
        for bytes in [b"note", b"data"] {
            assert_eq!(
                gate.submit(|| {
                    page.copy_from_slice(bytes);
                    Ok(())
                }),
                Err(Error::Uncertain)
            );
            assert_eq!(&page, b"apps");
        }
    }
}
