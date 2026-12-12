use super::super::report::SHIFT_R;
use super::*;

fn event(kind: u16, code: u16, value: i32) -> u64 {
    (u64::from(value as u32) << 32) | (u64::from(code) << 16) | u64::from(kind)
}
#[test]
fn capability_extent_all_keys_and_no_double_binding() {
    let mut keys = [0; 128];
    for &(v, _, _) in &MAP {
        keys[usize::from(v / 8)] |= 1 << (v & 7);
    }
    assert_eq!(identify(&keys[..14], &[], &[]), Some(Device::Keyboard));
    assert_eq!(identify(&keys[..13], &[], &[]), None);
    for &(v, _, _) in &MAP {
        let mut shorter = keys;
        shorter[usize::from(v / 8)] &= !(1 << (v & 7));
        assert_eq!(identify(&shorter, &[], &[]), None);
    }
    assert_eq!(identify(&keys, &[1], &[]), None);
    let mut mouse = [0; 35];
    mouse[34] = 1;
    assert_eq!(identify(&mouse, &[3], &[]), Some(Device::Mouse));
    assert_eq!(identify(&mouse[..34], &[3], &[]), None);
    assert_eq!(identify(&mouse, &[1], &[]), None);
    assert_eq!(identify(&mouse, &[3], &[2]), None);
    assert_eq!(identify(&mouse, &[3], &[0; 129]), None);
    mouse[1] = 1;
    assert_eq!(identify(&mouse, &[3], &[]), None);
    keys[34] = 1;
    assert_eq!(identify(&keys, &[], &[]), None);
    assert_eq!(identify(&keys, &[3], &[]), None);
}

#[test]
fn wrap_overrun_and_duplicate_completion() {
    for from in [0u16, 1, 32, 33, 65503, 65504, 65505, 65534, 65535] {
        for n in 0..=DEPTH {
            let end = from.wrapping_add(n);
            let mut d = Drain::begin(from, end).unwrap();
            for i in 0..n {
                assert_eq!(d.slot(), Some(from.wrapping_add(i) % DEPTH));
                let id = DEPTH - 1 - i;
                for invalid in [0, 7, 9, 65535, u32::MAX] {
                    assert_eq!(d.take(u32::from(id), invalid), None);
                }
                assert_eq!(d.take(u32::from(DEPTH), 8), None);
                assert_eq!(d.take(u32::MAX, 8), None);
                assert_eq!(d.take(u32::from(id), 8), Some(id));
                assert_eq!(d.take(u32::from(id), 8), None);
            }
            assert_eq!(d.slot(), None);
            assert_eq!(d.take(0, 8), None);
        }
        assert!(Drain::begin(from, from.wrapping_add(33)).is_none());
        assert!(Drain::begin(from, from.wrapping_sub(1)).is_none());
    }
}

#[test]
fn synchronized_multi_event_reports_ignore_repeat() {
    let mut k = Decoder::new(Device::Keyboard);
    let mut m = Decoder::new(Device::Mouse);
    let mut b = Batch::new();
    for e in [
        event(1, 54, 1),
        event(1, 30, 1),
        event(1, 30, 2),
        event(1, 30, 0),
        event(1, 54, 0),
    ] {
        k.receive(17, e, &mut b).unwrap();
        assert_eq!(b.pop(), None);
    }
    for e in [
        event(1, BTN_LEFT, 1),
        event(2, 1, 100),
        event(2, 0, -64),
        event(2, 1, -41),
    ] {
        m.receive(23, e, &mut b).unwrap();
        assert_eq!(b.pop(), None);
    }
    k.receive(24, 0, &mut b).unwrap();
    for (code, down) in [
        (SHIFT_R, true),
        (b'a', true),
        (b'a', false),
        (SHIFT_R, false),
    ] {
        assert_eq!(b.pop(), Some(Report::Key { code, down }));
    }
    m.receive(25, 0, &mut b).unwrap();
    assert_eq!(
        b.pop(),
        Some(Report::Pointer {
            dx: -64,
            dy: 59,
            left: true
        })
    );
    m.receive(27, event(2, 1, -1), &mut b).unwrap();
    m.receive(28, 0, &mut b).unwrap();
    assert_eq!(
        b.pop(),
        Some(Report::Pointer {
            dx: 0,
            dy: -1,
            left: true
        })
    );
    m.receive(29, event(1, BTN_LEFT, 0), &mut b).unwrap();
    m.receive(29, 0, &mut b).unwrap();
    assert_eq!(b.pop(), Some(Report::EMPTY));
    assert_eq!(b.pop(), None);
}
#[test]
fn no_partial_delivery_across_syn_dropped_timeout_or_bad_values() {
    for dev in [Device::Mouse, Device::Keyboard] {
        let lead = if dev == Device::Keyboard {
            event(1, 30, 1)
        } else {
            event(2, 1, 120)
        };
        let mut malformed = vec![
            event(0, 3, 0),
            event(0, 0, 1),
            event(4, 4, 1),
            event(1, 127, 1),
            event(1, BTN_LEFT, -1),
            event(2, 0, i32::MIN),
            event(2, 0, i32::MAX),
            event(2, 0, 256),
        ];
        if dev == Device::Mouse {
            malformed.extend([event(2, 1, 136), event(2, 2, 1), event(1, 30, 1)]);
        } else {
            malformed.extend([event(1, 30, 3), event(2, 0, 1), event(1, BTN_LEFT, 1)]);
        }
        for bad in malformed {
            let mut d = Decoder::new(dev);
            let mut b = Batch::new();
            d.receive(1, lead, &mut b).unwrap();
            assert_eq!(d.receive(2, bad, &mut b), None);
            assert_eq!(b.pop(), None);
        }
        let mut d = Decoder::new(dev);
        let mut b = Batch::new();
        d.receive(16, lead, &mut b).unwrap();
        assert!(d.valid(40));
        assert!(!d.valid(41));
        assert_eq!(d.receive(41, 0, &mut b), None);
        assert_eq!(b.pop(), None);
    }
    let mut m = Decoder::new(Device::Mouse);
    let mut b = Batch::new();
    m.receive(0, event(1, BTN_LEFT, 1), &mut b).unwrap();
    assert_eq!(m.receive(1, event(1, BTN_LEFT, 0), &mut b), None);
    assert_eq!(b.pop(), None);
}
#[test]
fn bounded_queue_and_missing_sync() {
    let mut d = Decoder::new(Device::Keyboard);
    let mut b = Batch::new();
    for _ in 0..DEPTH {
        d.receive(1, event(1, 16, 1), &mut b).unwrap();
    }
    assert_eq!(b.pop(), None);
    assert_eq!(d.receive(1, event(1, 16, 1), &mut b), None);
    assert_eq!(b.pop(), None);
    for _ in 0..DEPTH {
        b.push(Report::EMPTY).unwrap();
    }
    assert_eq!(b.push(Report::EMPTY), None);
    b.pop();
    assert_eq!(b.push(Report::EMPTY), None);
}
