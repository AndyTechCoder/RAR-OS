//! One docked session on one trusted display task. Neither a fault nor a
//! mode change may make a report available to the next surface.
#![forbid(unsafe_code)]
use super::{
    Board,
    abi::{DENIED, RETRY},
    report::Report,
};

pub const CAPACITY: usize = 32;
pub struct Batch {
    reports: [Report; CAPACITY],
    head: usize,
    len: usize,
}
impl Batch {
    pub const fn new() -> Self {
        Self {
            reports: [Report::EMPTY; CAPACITY],
            head: 0,
            len: 0,
        }
    }
    pub fn push(&mut self, value: Report) -> Option<()> {
        if self.head != 0 || self.len == CAPACITY {
            return None;
        }
        let word = value.pack()?;
        debug_assert_eq!(Report::parse(word), Some(value));
        self.reports[self.len] = value;
        self.len += 1;
        Some(())
    }
    pub fn pop(&mut self) -> Option<Report> {
        if self.len == 0 {
            return None;
        }
        let value = core::mem::replace(&mut self.reports[self.head], Report::EMPTY);
        self.head += 1;
        self.len -= 1;
        if self.len == 0 {
            self.head = 0;
        }
        Some(value)
    }
}

pub struct Gate {
    armed: bool,
    used: bool,
    active: bool,
    deadline: u64,
    credits: u16,
    pending: Batch,
    peak: usize,
}
impl Gate {
    pub const fn new() -> Self {
        Self {
            armed: false,
            used: false,
            active: false,
            deadline: 0,
            credits: 0,
            pending: Batch::new(),
            peak: 0,
        }
    }

    pub fn retire(&mut self, io: &mut impl Board) -> u64 {
        if !self.active {
            return DENIED;
        }
        self.active = false;
        self.armed = false;
        self.pending = Batch::new();
        self.peak = 0;
        io.stop_seat();
        0
    }
    pub fn mode(&mut self, width: u64, reserved: u64, io: &mut impl Board) -> u64 {
        self.retire(io);
        self.armed = false;
        if reserved != 0 || !matches!(width, 320 | 640) {
            return DENIED;
        }
        let result = io.mode(width as u32);
        self.armed = !self.used && width == 640 && result == (640 | (1u64 << 32));
        result
    }
    pub fn reconcile(&mut self, live: u8, now: u64, io: &mut impl Board) {
        if self.active && (live & 1 == 0 || now >= self.deadline || self.credits == 0) {
            self.retire(io);
        }
    }
    pub fn call(&mut self, operation: u64, reserved: u64, now: u64, io: &mut impl Board) -> u64 {
        if reserved == 0 && operation == 1 && self.armed && !self.used && !self.active {
            let Some(deadline) = now.checked_add(3600) else {
                return DENIED;
            };
            self.used = true;
            self.armed = false;
            self.active = true;
            self.deadline = deadline;
            self.credits = 8192;
            if io.start_seat() {
                return 0;
            }
        } else if self.active && self.credits > 0 && reserved == 0 {
            self.credits -= 1;
            match operation {
                0 => return self.retire(io),
                2 => {
                    if (self.pending.len != 0 && io.seat_current(now))
                        || (self.pending.len == 0 && io.poll_seat(now, &mut self.pending).is_some())
                    {
                        self.peak = self.peak.max(self.pending.len);
                        return self.pending.pop().and_then(Report::pack).unwrap_or(RETRY);
                    }
                }
                3 => return self.peak as u64,
                _ => (),
            }
        }
        self.retire(io);
        DENIED
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Scheduler, abi::*};
    use super::*;
    #[derive(Default)]
    struct Device {
        starts: u32,
        polls: u32,
        stops: u32,
        fail: u8,
    }
    impl Board for Device {
        fn input(&mut self) -> Option<u8> {
            None
        }
        fn output(&mut self, _: u8) {}
        fn display(&self) -> u64 {
            640 | (1 << 32)
        }
        fn mode(&mut self, width: u32) -> u64 {
            u64::from(width) | (1 << 32)
        }
        fn start_seat(&mut self) -> bool {
            self.starts += 1;
            self.fail != 1
        }
        fn poll_seat(&mut self, _: u64, b: &mut Batch) -> Option<()> {
            self.polls += 1;
            if self.polls != 2 {
                b.push(Report::Key {
                    code: b'z',
                    down: true,
                })?;
                b.push(Report::Key {
                    code: b'z',
                    down: false,
                })?;
            }
            (self.fail != 2).then_some(())
        }
        fn seat_current(&mut self, _: u64) -> bool {
            self.fail != 9
        }
        fn stop_seat(&mut self) {
            self.stops += 1;
        }
    }

    #[test]
    fn malformed_mode_disarms_the_owner_only() {
        for (a, b) in [(0, 0), (321, 0), (640, 1), (640 | (1 << 32), 0)] {
            let mut s = Scheduler::new();
            let mut io = Device::default();
            s.call(MODE, 640, 0, &mut io);
            assert_eq!(s.call(MODE, a, b, &mut io), DENIED);
            assert_eq!(s.call(SEAT, 1, 0, &mut io), DENIED);
            s.call(MODE, 640, 0, &mut io);
            assert_eq!(s.call(SEAT, 1, 0, &mut io), 0);
            s.current = 1;
            assert_eq!(s.call(MODE, a, b, &mut io), DENIED);
            s.current = 0;
            assert!(Report::parse(s.call(SEAT, 2, 0, &mut io)).is_some());
            assert_eq!(s.call(MODE, a, b, &mut io), DENIED);
            assert_eq!(s.call(SEAT, 2, 0, &mut io), DENIED);
            assert_eq!((io.starts, io.stops), (1, 1));
        }
    }

    #[test]
    fn docked_owner_only_and_revoke_even_between_events() {
        let mut s = Scheduler::new();
        let mut io = Device::default();
        assert_eq!(s.call(SEAT, 1, 0, &mut io), DENIED);
        s.call(MODE, 320, 0, &mut io);
        assert_eq!(s.call(SEAT, 1, 0, &mut io), DENIED);
        s.call(MODE, 640, 0, &mut io);
        for i in 1..super::super::TASKS {
            s.current = i;
            for op in 0..=3 {
                assert_eq!(s.call(SEAT, op, 0, &mut io), DENIED);
            }
        }
        s.current = 0;
        assert_eq!(s.call(SEAT, 1, 0, &mut io), 0);
        assert_eq!(s.call(SEAT, 3, 0, &mut io), 0);
        assert_eq!(
            Report::parse(s.call(SEAT, 2, 0, &mut io)),
            Some(Report::Key {
                code: b'z',
                down: true
            })
        );
        assert_eq!(s.call(SEAT, 3, 0, &mut io), 2);
        s.current = 1;
        assert_eq!(s.call(SEAT, 0, 0, &mut io), DENIED);
        assert_eq!(s.call(SEAT, 2, 0, &mut io), DENIED);
        s.current = 0;
        assert_eq!(
            Report::parse(s.call(SEAT, 2, 0, &mut io)),
            Some(Report::Key {
                code: b'z',
                down: false
            })
        );
        assert_eq!(s.call(SEAT, 2, 0, &mut io), RETRY);
        assert_ne!(s.call(SEAT, 2, 0, &mut io), RETRY);
        s.call(MODE, 320, 0, &mut io);
        s.call(MODE, 640, 0, &mut io);
        assert_eq!(s.seat.pending.len, 0);
        for op in 0..=3 {
            assert_eq!(s.call(SEAT, op, 0, &mut io), DENIED);
        }
        assert_eq!((io.starts, io.polls, io.stops), (1, 3, 1));
    }

    #[test]
    fn timer_budget_death_partial_batch_and_protocol_errors() {
        for kind in 0..=10 {
            let mut s = Scheduler::new();
            let mut io = Device {
                fail: kind,
                ..Device::default()
            };
            s.call(MODE, 640, 0, &mut io);
            assert_eq!(
                s.call(SEAT, 1, 0, &mut io),
                if kind == 1 { DENIED } else { 0 }
            );
            match kind {
                0 => assert_eq!(s.call(SEAT, 0, 0, &mut io), 0),
                1 => (),
                2 => assert_eq!(s.call(SEAT, 2, 0, &mut io), DENIED),
                3 => {
                    s.retire();
                    s.reconcile(&mut io);
                }
                4 => {
                    for _ in 0..3599 {
                        s.idle_tick();
                    }
                    assert_eq!(s.call(SEAT, 3, 0, &mut io), 0);
                    s.interrupt();
                    s.reconcile(&mut io);
                }
                5 => {
                    for _ in 0..8192 {
                        assert_eq!(s.call(SEAT, 3, 0, &mut io), 0);
                    }
                }
                6 => assert_eq!(s.call(SEAT, 2, 1, &mut io), DENIED),
                7 => assert_eq!(s.call(SEAT, 1, 0, &mut io), DENIED),
                8 => assert_eq!(s.call(SEAT, 4, 0, &mut io), DENIED),
                9 => {
                    assert!(Report::parse(s.call(SEAT, 2, 0, &mut io)).is_some());
                    assert_eq!(s.call(SEAT, 2, 0, &mut io), DENIED);
                    assert_eq!(io.polls, 1);
                }
                _ => {
                    s.call(MODE, 640, 0, &mut io);
                }
            }
            s.reconcile(&mut io);
            assert_eq!(s.seat.pending.len, 0);
            assert_eq!(s.call(SEAT, 2, 0, &mut io), DENIED);
            assert_eq!(s.call(SEAT, 1, 0, &mut io), DENIED);
            assert_eq!((io.starts, io.stops), (1, 1));
        }
    }
}
