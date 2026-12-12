//! The shell's one exchange carries both document and private snapshots.
//! A late reply is ambiguous even if it has the expected length. Do not
//! release the exchange for any later write until a positive reply.
#![forbid(unsafe_code)]
use super::tree::Error;
use core::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Receipt {
    Published,
    Park(u64),
}

/// Sample the monotonic clock after taking the reply. None represents an
/// empty queue. Treat the deadline itself as late, even for an exact match.
pub fn receipt(bytes: usize, reply: Option<u64>, now: u64, end: u64) -> Result<Receipt, Error> {
    if now >= end || bytes == 0 {
        return Err(Error::Uncertain);
    }
    match reply {
        None => Ok(Receipt::Park((end - now).min(20))),
        Some(n) if n == bytes as u64 => Ok(Receipt::Published),
        _ => Err(Error::Uncertain),
    }
}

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
    fn no_late_acknowledgement_or_oversleep() {
        use Receipt::*;
        assert_eq!(receipt(50, None, 1, 50), Ok(Park(20)));
        assert_eq!(receipt(50, None, 49, 50), Ok(Park(1)));
        assert_eq!(receipt(50, Some(50), 49, 50), Ok(Published));
        for n in [None, Some(1), Some(50)] {
            for time in [50, 51, u64::MAX] {
                assert_eq!(receipt(50, n, time, 50), Err(Error::Uncertain));
            }
        }
        assert_eq!(receipt(50, Some(51), 1, 50), Err(Error::Uncertain));
        assert_eq!(receipt(0, Some(0), 1, 50), Err(Error::Uncertain));
    }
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
