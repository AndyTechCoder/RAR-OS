//! The only native access to the optional exchange. One processor,
//! preemptible user tasks, fixed RW/NX mappings and one producer per turn.
use crate::{
    contract::{
        protocol::{HEADER, LIMIT, Port},
        types::{Error, Result},
    },
    native::{self, abi::*, call, ticks},
};
use core::sync::atomic::{Ordering, fence};

const _: () = assert!(APP_BYTES as usize == LIMIT && APP_EXCHANGE % 8 == 0 && LIMIT % 8 == 0);

// SAFETY: in this board composition the current caller is always slot 0
// or slot 4. Both retain all 64 KiB in their own page tables until exit.
// Never form a slice or a Rust reference to the untrusted pages. Word
// access is aligned and bounds checked independently of the peer's length.
fn store(index: usize, word: u64) {
    assert!(index < LIMIT / 8);
    unsafe {
        ((APP_EXCHANGE + index as u64 * 8) as *mut u64).write_volatile(word);
    }
}
fn load(index: usize) -> u64 {
    assert!(index < LIMIT / 8);
    unsafe { ((APP_EXCHANGE + index as u64 * 8) as *const u64).read_volatile() }
}
fn clear() {
    for i in 0..LIMIT / 8 {
        store(i, 0);
    }
    fence(Ordering::Release);
}
pub fn empty() -> bool {
    (0..LIMIT / 8).all(|i| load(i) == 0)
}
pub fn mark() {
    for i in 0..LIMIT / 8 {
        store(i, u64::MAX);
    }
    fence(Ordering::Release);
}

pub struct Mailport {
    peer: u64,
}
impl Mailport {
    pub fn shell() -> Self {
        Self { peer: 4 }
    }
    pub fn worker() -> Self {
        Self { peer: 0 }
    }
}
impl Port for Mailport {
    fn peer_alive(&self) -> bool {
        self.peer == 4 && call(LIVE, 0, 0) & (1 << self.peer) != 0
    }
    fn put(&mut self, data: &[u8]) -> Result<()> {
        if !(HEADER..=LIMIT).contains(&data.len()) {
            return Err(Error::Bounds);
        }
        for (i, chunk) in data.chunks(8).enumerate() {
            let mut word = [0; 8];
            word[..chunk.len()].copy_from_slice(chunk);
            store(i, u64::from_le_bytes(word));
        }
        fence(Ordering::Release);
        if call(SEND, self.peer, data.len() as u64) != 0 {
            clear();
            return Err(Error::Closed);
        }
        Ok(())
    }
    fn get(&mut self, out: &mut [u8]) -> Result<usize> {
        // The shell times out an unresponsive service. The service parks
        // between user actions and can never time out an idle desktop.
        let end = ticks().saturating_add(1500);
        let n = loop {
            match call(RECV, self.peer, 0) {
                RETRY if self.peer == 0 || ticks() < end => native::park(25),
                word if (HEADER as u64..=APP_BYTES).contains(&word) && word <= out.len() as u64 => {
                    break word as usize;
                }
                other => {
                    clear();
                    return Err(if other == RETRY {
                        Error::Interrupted
                    } else {
                        Error::Closed
                    });
                }
            }
        };
        #[cfg(rar_seat)]
        if self.peer == 0 {
            // Only this lab combination has both devices and an optional
            // worker. Check denials again on every worker receive, including
            // the exchanges while the shell is actively polling its seat.
            for op in 0..=3 {
                assert_eq!(call(SEAT, op, 0), DENIED);
            }
        }
        fence(Ordering::Acquire);
        let mut canonical = true;
        for (i, chunk) in out[..n].chunks_mut(8).enumerate() {
            let word = load(i).to_le_bytes();
            store(i, 0);
            chunk.copy_from_slice(&word[..chunk.len()]);
            canonical &= word[chunk.len()..].iter().all(|&byte| byte == 0);
        }
        fence(Ordering::Release);
        if !canonical {
            return Err(Error::Format);
        }
        Ok(n)
    }
}
