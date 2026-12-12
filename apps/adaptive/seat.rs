//! Device exercise for the offline ARM64 and x86-64 native images.
//! Display and touch synchronization uses the virtual connector. Only
//! the kernel's normalized reports drive the desktop.
use super::{MAX_PIXELS, mode, next, paint, proof, switch};
use crate::{
    native::{self, abi::*, call, line, park, read, ticks},
    services::{
        connector::{self, Event},
        desktop::Desktop,
        display::{Change, TOUCH},
        font::Cache,
        input::{self, Dispatch},
        layout::Scene,
        terminal::Text,
        workspace::Workspace,
    },
    storage,
};
use core::fmt::Write;

struct Surface<'a> {
    frame: &'a mut [u32],
    cache: Cache,
}

impl Surface<'_> {
    fn show(&mut self, w: &Workspace<'_>, result: Dispatch) {
        let mut rect = |r| {
            paint(w, self.frame, &mut self.cache, r);
        };
        match result {
            Dispatch::Edit(changes) => {
                for r in changes {
                    if !r.empty() {
                        rect(r);
                    }
                }
            }
            Dispatch::Redraw(r) => rect(r),
            Dispatch::Mode | Dispatch::Save => rect(Scene::new(w).g.screen),
            Dispatch::Ignored => (),
            _ => panic!(),
        }
    }
    fn resize(&mut self, w: &Workspace<'_>) {
        self.frame.fill(0);
        switch(self.frame, w.seat.active().width);
        self.show(w, Dispatch::Mode);
    }
    fn send(&mut self, w: &mut Workspace<'_>, request: &[u8]) {
        line(request);
        let mut packet = [0; connector::MAX_PACKET];
        let event = next(&mut packet);
        assert!(matches!(
            (request, event.event),
            (b"RAR-LAB:TOUCH", Event::Touch(..))
                | (
                    b"RAR-LAB:COMPOSE" | b"RAR-LAB:RESUME",
                    Event::Text(TOUCH, _)
                )
                | (b"RAR-LAB:COMPACT", Event::Change(Change::Dock(..)))
                | (b"RAR-LAB:UNDOCK", Event::Change(Change::Undock(..)))
        ));
        let state = w.continuity();
        let result = input::frame(w, event, ticks()).unwrap();
        if result == Dispatch::Mode {
            assert_eq!(w.continuity(), state);
            self.resize(w);
        } else {
            self.show(w, result);
        }
    }
    fn lost(&mut self, w: &mut Workspace<'_>, d: &mut Desktop, why: &[u8]) -> ! {
        // A missing keyboard must not abandon the draft. Preserve the normal
        // dirty state on failure. Never retry an uncertain write.
        d.retire(w);
        let _ = call(SEAT, 0, 0);
        let _ = w.change(w.seat.epoch(), Change::Undock(w.seat.active().id, TOUCH));
        if w.dirty() && w.save_error.is_none() {
            let _ = w.save(storage::save);
        }
        self.resize(w);
        line(why);
        line(if w.dirty() {
            b"RAR-SEAT:UNSAVED"
        } else {
            b"RAR-SEAT:CHECKPOINT"
        });
        storage::finish_session();
        // An interrupted input proof is never a successful session.
        line(b"RAR-LAB:SEAT-LOST");
        native::exit()
    }
}

const COUNT: usize = 72;

#[inline(never)]
fn desktop(surface: &mut Surface<'_>, w: &mut Workspace<'_>) {
    let mut d = Desktop::bind(w).unwrap();
    if call(SEAT, 1, 0) != 0 {
        surface.lost(w, &mut d, b"RAR-SEAT:SETUP");
    }
    let start = ticks();
    let idle = call(IDLE, 0, 0);
    for _ in 0..12 {
        if call(SEAT, 2, 0) != RETRY {
            surface.lost(w, &mut d, b"RAR-SEAT:EARLY");
        }
        park(1);
    }
    let idle = call(IDLE, 0, 0) - idle;
    let span = ticks() - start;
    assert!(span >= 12 && idle > 0 && idle <= span);
    let mut times = [0u64; COUNT];
    let mut saves = 0;
    let mut misses = 0u32;
    let mut painted = 0;
    for cost in &mut times {
        line(b"RAR-LAB:INPUT");
        let deadline = ticks() + 300;
        let (began, report) = loop {
            let now = ticks();
            if now >= deadline {
                surface.lost(w, &mut d, b"RAR-SEAT:TIMEOUT");
            }
            let word = call(SEAT, 2, 0);
            if word == DENIED {
                surface.lost(w, &mut d, b"RAR-SEAT:RETIRED");
            }
            if word != RETRY {
                break (now, word);
            }
            misses += 1;
            d.tick(w, ticks()).unwrap();
            park(1);
        };
        let now = ticks();
        if now >= deadline {
            surface.lost(w, &mut d, b"RAR-SEAT:LATE");
        }
        let Ok(result) = d.submit(w, report, now) else {
            surface.lost(w, &mut d, b"RAR-SEAT:INVALID");
        };
        if result == Dispatch::Save {
            if w.save(storage::save).is_err() {
                surface.lost(w, &mut d, b"RAR-SEAT:STORAGE");
            }
            saves += 1;
        }
        surface.show(w, result);
        *cost = ticks() - began;
        painted += usize::from(result != Dispatch::Ignored);
    }
    assert_eq!(saves, 1);
    assert!(w.dirty());
    let peak = call(SEAT, 3, 0);
    if !(1..=32).contains(&peak) {
        surface.lost(w, &mut d, b"RAR-SEAT:COUNTERS");
    }
    times.sort_unstable();
    let mut info = Text::<160>::new();
    write!(
        &mut info,
        "RAR-SEAT:TIMES={COUNT},{painted},{saves},{peak},{misses},{idle},{span},{},{},{}",
        times[(COUNT - 1) / 2],
        times[(COUNT * 95).div_ceil(100) - 1],
        times[COUNT - 1]
    )
    .unwrap();
    line(info.as_str().as_bytes());
    if d.pending(w, ticks()) != Some(crate::services::ui::Action::Save) {
        surface.lost(w, &mut d, b"RAR-SEAT:CAPTURE");
    }
    d.retire(w);
    surface.send(w, b"RAR-LAB:UNDOCK");
    for op in [2, 3, 1, 0] {
        assert_eq!(call(SEAT, op, 0), DENIED);
    }
    assert!(w.cursor.is_none() && w.dirty());
    line(b"RAR-SEAT:RETIRED");
}

#[inline(never)]
pub fn run(token: u32) {
    let mut frame = [0; MAX_PIXELS];
    let mut surface = Surface {
        frame: &mut frame,
        cache: Cache::new(),
    };
    let mut store = [0; 32 * 1024];
    let mut scratch = [0; 16 * 1024];
    let mut w = Workspace::sample(u64::from(token), &mut store, &mut scratch).unwrap();
    storage::start_session().unwrap();
    w.save(storage::save).unwrap();
    mode(320);
    assert_eq!(call(SEAT, 1, 0), DENIED);
    surface.show(&w, Dispatch::Mode);
    for request in [
        b"RAR-LAB:TOUCH".as_slice(),
        b"RAR-LAB:COMPOSE",
        b"RAR-LAB:COMPACT",
    ] {
        surface.send(&mut w, request);
    }
    desktop(&mut surface, &mut w);
    surface.send(&mut w, b"RAR-LAB:RESUME");
    let until = ticks() + 300;
    while !w.due(ticks()) {
        assert!(ticks() < until);
        park(5);
    }
    assert!(w.autosave(ticks(), storage::save).unwrap());
    assert!(!w.dirty());
    storage::finish_session();
    surface.show(&w, Dispatch::Save);
    proof(&w);
    line(b"RAR-LAB:STORED");
    assert_eq!(read(ticks() + 500), Some(b'Y'));
}

#[inline(never)]
pub fn reader() {
    let mut frame = [0; MAX_PIXELS];
    let mut store = [0; 32 * 1024];
    let mut scratch = [0; 16 * 1024];
    // This existing reader requires exactly generation three and both
    // authenticated banks. Neither desktop reports nor the prior UART
    // challenge cross the power cycle.
    let docs = storage::reopen_pair(&mut store, true);
    let id = docs.resolve(0, "Journal/Coast path").unwrap();
    let mut w = Workspace::new(1, docs, &mut scratch, id, true).unwrap();
    w.gallery = id;
    w.note.scroll(1);
    assert_eq!(w.note.version(), 3);
    assert!(!w.dirty() && w.read_only());
    assert_eq!(call(SEAT, 2, 0), DENIED);
    mode(320);
    paint(&w, &mut frame, &mut Cache::new(), Scene::new(&w).g.screen);
    proof(&w);
    line(b"RAR-LAB:REOPEN");
    assert_eq!(read(ticks() + 500), Some(b'Y'));
}
