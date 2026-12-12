//! The only link to a separately mapped RAR native client. No pointers,
//! document bytes, device events, preferences or foreign handles cross it.
#![forbid(unsafe_code)]
use crate::{
    native::{abi::*, call, line, park, read, ticks},
    services::{terminal::Text, workspace::Workspace},
};
use core::{
    fmt::Write,
    sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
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

static READY: AtomicBool = AtomicBool::new(false);
static TOTAL: AtomicU64 = AtomicU64::new(0);
static WORST: AtomicU64 = AtomicU64::new(0);

pub fn begin(ok: bool) {
    READY.store(ok, Relaxed);
}

pub fn attach(w: &mut Workspace<'_>) {
    w.pad
        .connect(
            |word| {
                let (reply, cost) = request::exchange(&mut Registers, word)?;
                TOTAL.fetch_add(cost, Relaxed);
                WORST.fetch_max(cost, Relaxed);
                Some(reply)
            },
            || {
                assert_eq!(call(CLOSE_NATIVE, CALCULATOR, 0), 0);
            },
        )
        .unwrap();
    if !READY.load(Relaxed) || call(LIVE, 0, 0) & (1 << CALCULATOR) == 0 {
        w.pad.disconnect();
    }
}

// Only after leaving the event loop, on an independent controller
// handshake. The normal register transport rejects zero requests.
#[inline(never)]
pub fn finish(w: &mut Workspace<'_>) {
    let count = w.pad.requests().unwrap_or(0);
    let client = call(STACK_SAMPLE, CALCULATOR, 0);
    let shell = call(STACK_SAMPLE, 0, 0);
    let measured =
        count > 0 && client > 0 && client < TOP - STACK && shell > 0 && shell < TOP - STACK;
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
    let deadline = ticks().saturating_add(500);
    let acknowledged = read(deadline) == Some(b'Y') && ticks() < deadline;
    let finished = acknowledged && measured && terminal_check();
    w.pad.disconnect();
    assert!(!w.pad.live() && w.pad.display().is_empty() && w.pad.result().is_none());
    // Failure is evidence of an unsuccessful run, never authorization
    // to retry the last application action or abort native storage.
    if finished {
        line(b"RAR-CLIENT:RETIRED");
    } else {
        line(b"RAR-CLIENT:FAILED");
    }
}

fn terminal_check() -> bool {
    let until = ticks().saturating_add(request::LIMIT);
    if call(SEND, CALCULATOR, 0) != 0 {
        return false;
    }
    while call(LIVE, 0, 0) & (1 << CALCULATOR) != 0 {
        if ticks() >= until {
            return false;
        }
        park(1);
    }
    call(SEND, CALCULATOR, 0) == DEAD && call(RECV, CALCULATOR, 0) == DEAD && ticks() < until
}
