//! The only link to a separately mapped RAR native client. No pointers,
//! document bytes, device events, preferences or foreign handles cross it.
#![forbid(unsafe_code)]
use crate::{
    native::{abi::*, call, line, park, read, ticks},
    services::{terminal::Text, workspace::Workspace},
};
use core::{
    fmt::Write,
    sync::atomic::{AtomicU64, Ordering::Relaxed},
};
#[path = "../../sdk/adaptive/request.rs"]
mod request;
use request::{Channel, Input};

struct Registers;

impl Channel for Registers {
    fn ticks(&self) -> u64 {
        ticks()
    }
    fn send(&mut self, word: u32) -> bool {
        call(SEND, CALCULATOR, u64::from(word)) == 0
    }
    fn receive(&mut self) -> Input {
        match call(RECV, CALCULATOR, 0) {
            RETRY => Input::Empty,
            other => u32::try_from(other).map_or(Input::Closed, Input::Word),
        }
    }
    fn park_one(&mut self) {
        park(1);
    }
}

static TOTAL: AtomicU64 = AtomicU64::new(0);
static WORST: AtomicU64 = AtomicU64::new(0);

pub fn attach(w: &mut Workspace<'_>) {
    w.pad
        .attach(|word| {
            let (reply, cost) = request::exchange(&mut Registers, word)?;
            TOTAL.fetch_add(cost, Relaxed);
            WORST.fetch_max(cost, Relaxed);
            Some(reply)
        })
        .unwrap();
}

// Only after leaving the event loop, on an independent controller
// handshake. The normal register transport rejects zero requests.
#[inline(never)]
pub fn finish(w: &mut Workspace<'_>) {
    let count = w.pad.requests().unwrap();
    assert!(count > 0);
    let client = call(STACK_SAMPLE, CALCULATOR, 0);
    let shell = call(STACK_SAMPLE, 0, 0);
    assert!(client > 0 && client < TOP - STACK && shell > 0 && shell < TOP - STACK);
    let mut report = Text::<96>::new();
    write!(
        report,
        "RAR-CLIENT:{CALCULATOR},{count},{},{},{client},{shell}",
        TOTAL.load(Relaxed),
        WORST.load(Relaxed)
    )
    .unwrap();
    line(report.as_str().as_bytes());
    line(b"RAR-LAB:CLIENT-CHECK");
    assert_eq!(read(ticks() + 500), Some(b'Y'));
    let until = ticks() + request::LIMIT;
    assert_eq!(call(SEND, CALCULATOR, 0), 0);
    while call(LIVE, 0, 0) & (1 << CALCULATOR) != 0 {
        assert!(ticks() < until);
        park(1);
    }
    assert_eq!(call(SEND, CALCULATOR, 0), DEAD);
    assert_eq!(call(RECV, CALCULATOR, 0), DEAD);
    w.pad.disconnect();
    assert!(!w.pad.live() && w.pad.display().is_empty() && w.pad.result().is_none());
    line(b"RAR-CLIENT:RETIRED");
}
