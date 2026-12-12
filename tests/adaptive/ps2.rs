//! i8042 response model. Only the controller, keyboard and standard mouse
//! are present. A missing byte, different origin or translated stream fails.
use super::*;
use std::collections::VecDeque;

#[derive(Default)]
struct Controller {
    queue: VecDeque<(bool, u8)>,
    ctl: u8,
    next: u8,
    set: bool,
    count: usize,
    writes: usize,
    stall: u8,
    bad: u8,
    resend: u8,
}
impl Controller {
    fn enqueue(&mut self, mouse: bool, bytes: &[u8]) {
        self.queue.extend(bytes.iter().map(|&v| (mouse, v)));
    }
}
impl Bus for Controller {
    fn status(&mut self) -> u8 {
        self.count += 1;
        if self.stall != 0 {
            return self.stall;
        }
        match self.queue.front() {
            Some((true, _)) => 33,
            Some(_) => 1,
            None => 0,
        }
    }
    fn read(&mut self) -> u8 {
        self.queue.pop_front().unwrap().1
    }
    fn command(&mut self, b: u8) {
        self.writes += 1;
        assert_eq!(self.next, 0);
        match b {
            0x20 => self.enqueue(false, &[self.ctl]),
            0x60 | 0xd4 => self.next = b,
            0xad => self.ctl |= 16,
            0xae => self.ctl &= !16,
            0xa7 => self.ctl |= 32,
            0xa8 => self.ctl &= !32,
            _ => panic!("controller command"),
        }
    }
    fn write(&mut self, b: u8) {
        self.writes += 1;
        let target = core::mem::take(&mut self.next);
        if target == 0x60 {
            self.ctl = b | if self.bad == 1 { 64 } else { 0 };
            return;
        }
        let mouse = target == 0xd4;
        if self.resend > 0 {
            self.resend -= 1;
            self.enqueue(mouse, &[0xfe]);
            return;
        }
        match self.bad {
            2 => return,
            3 => {
                self.enqueue(!mouse, &[0xfa]);
                return;
            }
            4 => {
                self.enqueue(mouse, &[0xaa]);
                return;
            }
            5 if mouse => {
                self.enqueue(false, &[0xfa]);
                return;
            }
            _ => (),
        }
        self.enqueue(mouse, &[0xfa]);
        match (mouse, b) {
            (true, 0xf2) => self.enqueue(true, &[if self.bad == 6 { 3 } else { 0 }]),
            (false, 0xf0) => self.set = true,
            (false, 0 | 2) if self.set => {
                self.set = false;
                if b == 0 {
                    self.enqueue(false, &[if self.bad == 7 { 0x41 } else { 2 }]);
                }
            }
            (false, 0xf5) | (true, 0xf6) | (_, 0xf4) => (),
            _ => panic!("device command"),
        }
    }
}

#[test]
fn confirmed_untranslated_controller_and_no_unbounded_waits() {
    for ctl in 0..=255 {
        let mut bus = Controller {
            ctl,
            resend: 2,
            ..Controller::default()
        };
        bus.enqueue(true, &[0xfa, 0x84, 0]);
        assert_eq!(start(&mut bus), Some(()));
        assert!(bus.queue.is_empty());
        assert_eq!(bus.ctl, ctl & !0x73);
        stop(&mut bus);
        assert_eq!(bus.ctl, ctl & !0x73 | 0x30);
    }
    for bad in 1..=7 {
        let mut bus = Controller {
            bad,
            ..Controller::default()
        };
        assert_eq!(start(&mut bus), None);
        assert!(bus.count < 4200);
    }
    for stall in [2, 0x40, 0x80, 0xff] {
        let mut bus = Controller {
            stall,
            ..Controller::default()
        };
        assert_eq!(start(&mut bus), None);
        assert!(bus.count <= READY);
        assert_eq!(bus.writes, 0);
        stop(&mut bus);
        assert!(bus.count <= 3 * READY + 1);
    }
    let mut bus = Controller {
        resend: 4,
        ..Controller::default()
    };
    assert_eq!(start(&mut bus), None);
    assert_eq!(bus.resend, 1);
    let mut bus = Controller::default();
    bus.enqueue(false, &[1; 128]);
    assert_eq!(start(&mut bus), None);
    assert_eq!(bus.queue.len(), 64);
}
#[test]
fn every_key_and_extension_interleaved_with_auxiliary_packets() {
    let mut bus = Controller::default();
    let mut decoder = Decoder::EMPTY;
    let mut b = Batch::new();
    for &(_, key, code) in &MAP {
        for down in [true, false] {
            if key > 255 {
                bus.enqueue(false, &[0xe0]);
            }
            bus.enqueue(true, &[0x39]);
            if !down {
                bus.enqueue(false, &[0xf0]);
            }
            assert_eq!(decoder.poll(&mut bus, 17, &mut b), Some(()));
            assert_eq!(b.pop(), None);
            bus.enqueue(true, &[0xfa]);
            bus.enqueue(false, &[key as u8]);
            bus.enqueue(true, &[0xfe]);
            decoder.poll(&mut bus, 18, &mut b).unwrap();
            assert_eq!(b.pop(), Some(Report::Key { code, down }));
            assert_eq!(
                b.pop(),
                Some(Report::Pointer {
                    dx: -6,
                    dy: 2,
                    left: true
                })
            );
            assert_eq!(b.pop(), None);
        }
    }
    bus.enqueue(false, &[0x1c; CAPACITY + 2]);
    decoder.poll(&mut bus, 19, &mut b).unwrap();
    assert_eq!(bus.queue.len(), 2);
    for _ in 0..CAPACITY {
        assert!(b.pop().is_some());
    }
    assert_eq!(b.pop(), None);
}

#[test]
fn reject_prefix_loss_mouse_overflow_and_torn_reports() {
    let mut cases: Vec<(bool, &[u8])> = vec![
        (false, &[0xe0, 0xe0]),
        (false, &[0xf0, 0xf0]),
        (false, &[0xf0, 0xe0]),
        (false, &[0xe1, 0x14]),
        (false, &[0xe0, 0x12]),
        (false, &[0xe0, 0xf0, 0x7c]),
        (false, &[0x11]),
        (false, &[0xe0, 0x11]),
        (false, &[0x58]),
        (false, &[0xe0, 0x1f]),
        (true, &[0x18, 0, 0]),
        (true, &[0x28, 0, 0]),
        (true, &[0x0a, 1, 0]),
    ];
    cases.extend([(true, &[0x88][..]), (true, &[0x48][..]), (true, &[0][..])]);
    for (mouse, packet) in cases {
        let mut bus = Controller::default();
        bus.enqueue(mouse, packet);
        let mut d = Decoder::EMPTY;
        let mut b = Batch::new();
        assert_eq!(d.poll(&mut bus, 0, &mut b), None);
        assert_eq!(b.pop(), None);
    }
    for mouse in [true, false] {
        let mut bus = Controller::default();
        let mut d = Decoder::EMPTY;
        let mut b = Batch::new();
        bus.enqueue(mouse, if mouse { &[8] } else { &[0xe0] });
        assert_eq!(d.poll(&mut bus, 0, &mut b), Some(()));
        bus.enqueue(mouse, if mouse { &[1] } else { &[0xf0] });
        assert_eq!(d.poll(&mut bus, 24, &mut b), Some(()));
        bus.enqueue(mouse, &[0x75]);
        assert_eq!(d.poll(&mut bus, 25, &mut b), None);
        assert_eq!(b.pop(), None);
    }
}

#[test]
fn all_motion_byte_pairs_and_signs() {
    for x in -255i16..=255 {
        for y in [-255, -127, -1, 0, 1, 127, 255] {
            for left in [true, false] {
                let mut b = Batch::new();
                let mut d = Decoder::EMPTY;
                let flags = 8 | (u8::from(x < 0) << 4) | (u8::from(y > 0) << 5) | u8::from(left);
                for n in [flags, x as u8, (-y) as u8] {
                    d.motion(0, n, &mut b).unwrap();
                }
                assert_eq!(b.pop(), Some(Report::Pointer { dx: x, dy: y, left }));
            }
        }
    }
}

#[test]
fn cached_reports_require_a_healthy_source() {
    for fail in 0..4 {
        let mut pair = Pair::new();
        let mut bus = Controller::default();
        assert!(pair.start(&mut bus, true));
        bus.enqueue(false, &[0x1c, 0x32]);
        match fail {
            0 => bus.enqueue(false, &[0xe0]),
            1 => bus.enqueue(true, &[0x08, 10]),
            _ => (),
        }
        let mut b = Batch::new();
        pair.poll(&mut bus, 1, &mut b).unwrap();
        assert_eq!(
            b.pop(),
            Some(Report::Key {
                code: b'a',
                down: true
            })
        );
        assert!(pair.current(&mut bus, 25));
        if fail > 1 {
            bus.stall = if fail == 2 { 0x80 } else { 0x40 };
        }
        assert!(!pair.current(&mut bus, 26));
        pair.stop(&mut bus);
        assert!(!pair.current(&mut bus, 27));
    }
}
#[test]
fn precondition_failure_makes_no_controller_access() {
    let mut pair = Pair::new();
    let mut bus = Controller::default();
    assert!(!pair.start(&mut bus, false));
    assert!(!pair.current(&mut bus, 1));
    pair.stop(&mut bus);
    assert_eq!((bus.count, bus.writes), (0, 0));
    bus.bad = 6;
    assert!(!pair.start(&mut bus, true));
    assert_eq!(bus.ctl & 0x30, 0);
    pair.stop(&mut bus);
    assert_eq!(bus.ctl & 0x30, 0x30);
    let writes = bus.writes;
    pair.stop(&mut bus);
    assert!(!pair.start(&mut bus, true));
    assert_eq!(bus.writes, writes);
}
