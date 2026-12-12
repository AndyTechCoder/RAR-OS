//! Independent challenge to trusted presentation and write authorization.
//! A valid worker message proves neither a gesture nor a durable edit.
use super::*;
use crate::contract::{
    Cpu,
    bridge::Preference,
    protocol::{Command, Item, Start},
    view::Orientation,
};

fn packet(line: &str) -> Message<'static> {
    call(Action::Keys(Text::new(line).unwrap()))
}
fn call(action: Action) -> Message<'static> {
    Message::Command(Command {
        invocation: 3,
        epoch: 2,
        action,
    })
}
fn initial() -> Message<'static> {
    Message::Start(
        Orientation::Portrait,
        Start {
            item: Item::Packing,
            cpu: Cpu::Arm64,
            preference: Preference::Automatic,
        },
    )
}
fn paper(labels: [&str; 3], mask: u8) -> Vec<u8> {
    let mut bytes = b"Packing\n".to_vec();
    for (i, label) in labels.iter().enumerate() {
        let mark = if mask & (1 << i) == 0 { ' ' } else { 'x' };
        bytes.extend(format!("{} [{mark}] {label}", i + 1).as_bytes());
        bytes.extend(vec![b' '; 32 - label.len()]);
        bytes.push(b'\n');
    }
    bytes
}
fn saved(labels: [&str; 3], mask: u8) -> Files {
    let mut files = Files::EMPTY;
    files.replace(FILE, &paper(labels, mask)).unwrap();
    files
}
fn output(data: &[u8]) -> Console<'_> {
    Console {
        invocation: 3,
        epoch: 3,
        state: State::Input,
        stdout: data,
        stderr: b"",
        screen: None,
        frame: 0,
    }
}
fn transcript(labels: [&str; 3], mask: u8) -> Vec<u8> {
    [paper(labels, mask).as_slice(), HELP].concat()
}

const ONE: [&str; 3] = ["Passport", "Charger", "Water"];

fn ready() -> Monitor {
    let mut monitor = Monitor::load(1, true, &Files::EMPTY).unwrap();
    assert!(monitor.list().is_none());
    monitor
        .observe(&initial(), output(&transcript(ONE, 0)), 0)
        .unwrap();
    monitor
}

#[test]
fn mismatched_content_an_extra_file_or_repeat_must_never_get_a_receipt() {
    let mut guard = ready();
    let after = ["Passport", "Café", "Water"];
    let command = packet("name 2 Café\n");
    let file = saved(after, 0);
    assert!(guard.permits(&command, &file, 1));
    for count in [0, 2, u32::MAX] {
        assert!(!guard.permits(&command, &file, count));
    }
    // A protocol message can hold a complete snapshot. Materialize one
    // at a time just as the bounded real mailbox does.
    assert!(!guard.permits(&initial(), &file, 1));
    for action in [
        Action::Pause,
        Action::Eof,
        Action::Resize(Orientation::Landscape),
        Action::Finish,
    ] {
        assert!(!guard.permits(&call(action), &file, 1));
    }
    for line in [
        "name 3 Café\n",
        "name 2 Cafe\u{301}\n",
        "name 2 Café\nshow\n",
        "show\n",
        "name 2 Café",
        "toggle 1\n",
        "quit\n",
    ] {
        assert!(!guard.permits(&packet(line), &file, 1));
    }
    let mut extra = file.clone();
    extra.replace("extra.txt", b"").unwrap();
    let mut wrong = Files::EMPTY;
    wrong.replace("other.txt", &paper(after, 0)).unwrap();
    for other in [&extra, &wrong, &Files::EMPTY] {
        assert!(!guard.permits(&command, other, 1));
    }
    for (labels, mask) in [(ONE, 0), (after, 1), (["Passport", "Café", "Bottle"], 0)] {
        assert!(!guard.permits(&command, &saved(labels, mask), 1));
    }
    let frame = transcript(after, 0);
    assert!(guard.observe(&command, output(&frame), 0).is_err());
    assert!(guard.observe(&command, output(&frame), 2).is_err());
    assert!(
        guard
            .observe(&command, output(&transcript(ONE, 0)), 1)
            .is_err()
    );
    guard.observe(&command, output(&frame), 1).unwrap();
    assert!(!guard.permits(&command, &file, 1));
    guard.observe(&command, output(&frame), 0).unwrap();
    assert_eq!(guard.list().unwrap().rows[1].label.as_str(), "Café");
}

#[test]
fn no_controls_from_partial_or_deceptive_console_messages() {
    let frame = transcript(ONE, 0);
    let mut guard = Monitor::load(1, true, &Files::EMPTY).unwrap();
    for n in 0..frame.len() {
        assert!(guard.observe(&initial(), output(&frame[..n]), 0).is_err());
        let mut bad = frame.clone();
        bad[n] ^= 1;
        assert!(guard.observe(&initial(), output(&bad), 0).is_err());
    }
    let sample = output(&frame);
    for forged in [
        Console {
            stderr: &frame,
            ..sample
        },
        Console {
            state: State::Exit(0),
            ..sample
        },
        Console { frame: 1, ..sample },
        Console {
            screen: Some(&[]),
            ..sample
        },
        Console {
            state: State::Output,
            ..sample
        },
    ] {
        assert!(guard.observe(&initial(), forged, 0).is_err());
    }
    for suffix in [b"\x1b[2J".as_slice(), b"Saved\n", b" ", &frame] {
        assert!(
            guard
                .observe(&initial(), output(&[frame.as_slice(), suffix].concat()), 0)
                .is_err()
        );
    }
    assert!(guard.list().is_none());
    guard.observe(&initial(), sample, 0).unwrap();
    let bad = packet("toggle 9\n");
    assert!(guard.observe(&bad, sample, 0).is_err());
    let warning = Console {
        stderr: b"Invalid command\n",
        ..sample
    };
    guard.observe(&bad, warning, 0).unwrap();
    guard
        .observe(&call(Action::Resize(Orientation::Landscape)), warning, 0)
        .unwrap();
    guard.observe(&packet("show\n"), sample, 0).unwrap();
    assert!(guard.observe(&call(Action::Eof), sample, 0).is_err());
    guard
        .observe(
            &call(Action::Eof),
            Console {
                state: State::Exit(0),
                ..output(b"")
            },
            0,
        )
        .unwrap();
    assert!(guard.list().is_none());
}

#[test]
fn each_gesture_has_one_unambiguous_command() {
    let mut guard = ready();
    for index in 0..3 {
        let toggle = List::command(index, None).unwrap();
        assert_eq!(toggle.as_str(), format!("toggle {}\n", index + 1));
        let mask = (2u8 << index) - 1;
        let change = packet(toggle.as_str());
        assert!(guard.permits(&change, &saved(ONE, mask), 1));
        guard
            .observe(&change, output(&transcript(ONE, mask)), 1)
            .unwrap();
        let list = guard.list().unwrap();
        for i in 0..3 {
            assert_eq!(list.rows[i].checked, i <= index);
        }
    }
    assert_eq!(List::command(3, None), Err(Error::Bounds));
    for invalid in [
        "",
        " ",
        " x",
        "x ",
        "\n",
        "a\0",
        "a\u{2068}",
        "x\t",
        "x\u{3000}",
        "y\u{2028}z",
        "\u{feff}x",
        "x\u{200e}",
        "\u{61c}x",
        "123456789012345678901234567890123",
    ] {
        assert_eq!(List::command(0, Some(invalid)), Err(Error::Format));
    }
    for literal in [
        "[x] Water",
        "name 1 a",
        "toggle 3",
        "✓",
        "🧤",
        "Café",
        "Cafe\u{301}",
        "12345678901234567890123456789012",
    ] {
        let name = List::command(0, Some(literal)).unwrap();
        assert_eq!(name.as_str(), format!("name 1 {literal}\n"));
        let action = packet(name.as_str());
        let values = [literal, "Charger", "Water"];
        assert!(guard.permits(&action, &saved(values, 7), 1));
        guard
            .observe(&action, output(&transcript(values, 7)), 1)
            .unwrap();
    }
}

#[test]
fn absent_file_corruption_and_denial_are_distinct() {
    let file = saved(ONE, 0);
    assert!(Monitor::load(1, false, &file).is_err());
    assert!(Monitor::load(3, true, &Files::EMPTY).is_err());
    let mut denied = Monitor::load(1, false, &Files::EMPTY).unwrap();
    assert!(
        denied
            .observe(&initial(), output(&transcript(ONE, 0)), 0)
            .is_err()
    );
    denied
        .observe(
            &initial(),
            Console {
                state: State::Exit(3),
                stderr: b"Cannot read list\n",
                ..output(b"")
            },
            0,
        )
        .unwrap();
    assert!(denied.list().is_none());
    let text = paper(ONE, 0);
    for n in 0..text.len() {
        let mut damaged = Files::EMPTY;
        damaged.replace(FILE, &text[..n]).unwrap();
        assert!(Monitor::load(1, true, &damaged).is_err());
    }
    let mut updated = Monitor::load(2, true, &file).unwrap();
    let new = transcript(["Passport", "Charger", "Bottle"], 0);
    assert!(updated.observe(&initial(), output(&new), 0).is_err());
    updated
        .observe(&initial(), output(&transcript(ONE, 0)), 0)
        .unwrap();
    let mut plain = Monitor::load(2, true, &Files::EMPTY).unwrap();
    plain.observe(&initial(), output(&new), 0).unwrap();
}
