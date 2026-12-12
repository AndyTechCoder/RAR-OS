//! Simulate a worker which supplies well-formed but misleading messages.
use super::*;
use crate::contract::{
    Cpu,
    bridge::Preference,
    digest,
    protocol::{Command, Item, Start},
    view::{Node, Phase},
};

fn file(name: &str, header: &[u8], value: &str) -> Files {
    let mut files = Files::EMPTY;
    files
        .replace(
            name,
            &[
                header,
                &(value.len() as u16).to_le_bytes(),
                value.as_bytes(),
            ]
            .concat(),
        )
        .unwrap();
    files
}
fn action(action: Action) -> Message<'static> {
    Message::Command(Command {
        invocation: 2,
        epoch: 7,
        action,
    })
}
fn picture(value: &str, saved: bool) -> Surface {
    use Role::*;
    let mut s = Surface::EMPTY;
    s.title = Text::new("Pocket card").unwrap();
    s.invocation = 2;
    s.epoch = 8;
    s.phase = Phase::Foreground;
    let rows: &[(Role, &str)] = if saved {
        &[
            (Column, ""),
            (Label, "Saved card"),
            (Label, value),
            (Label, "Back to edit"),
        ]
    } else {
        &[
            (Column, ""),
            (Label, "One thing to remember"),
            (Edit, value),
            (Button, "Save card"),
            (Label, "Private to this app"),
        ]
    };
    for (i, &(role, text)) in rows.iter().enumerate() {
        s.add(Node {
            id: i as u32 + 1,
            parent: u32::from(i != 0),
            role,
            text: Text::new(text).unwrap(),
            hint: Text::new(if role == Edit { "Write your card" } else { "" }).unwrap(),
            clickable: role == Button,
            ..Node::EMPTY
        })
        .unwrap();
    }
    if !saved {
        s.select(3).unwrap();
    }
    s.validate().unwrap();
    s
}
fn draft() -> Editor {
    let mut edit = Editor::load(&file(HOME, HEADER, "Bay")).unwrap();
    edit.observe(
        &Message::Start(
            crate::contract::view::Orientation::Portrait,
            Start {
                item: Item::Card,
                cpu: Cpu::X64,
                preference: Preference::Automatic,
            },
        ),
        &picture("Bay", false),
        0,
    )
    .unwrap();
    edit.observe(
        &action(Action::Event(Input::Replace(3, Text::new("Bays").unwrap()))),
        &picture("Bays", false),
        0,
    )
    .unwrap();
    assert!(edit.dirty());
    edit
}
#[test]
fn the_active_button_and_exact_record_are_required() {
    let hash = digest(&[b"RAR activity preferences\0", b"Lorg/example/card/Home;"]);
    let name: String = hash[..20].iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(HOME, format!("prefs-{name}"));
    let mut edit = draft();
    let save = action(Action::Event(Input::Activate(4)));
    let valid = file(HOME, HEADER, "Bays");
    assert!(edit.permits(&save, &valid, 1));
    for count in [0, 2, 3, u32::MAX] {
        assert!(!edit.permits(&save, &valid, count));
    }
    for wrong in [
        Action::Resize(crate::contract::view::Orientation::Portrait),
        Action::Resume(crate::contract::view::Orientation::Portrait),
        Action::Finish,
        Action::Event(Input::Activate(3)),
        Action::Event(Input::Back),
    ] {
        assert!(!edit.permits(&action(wrong), &valid, 1));
    }
    let mut extra = file(HOME, HEADER, "Bays");
    extra.replace("other", b"x").unwrap();
    for wrong in [
        Files::EMPTY,
        file("other", HEADER, "Bays"),
        file(HOME, HEADER, "Bay"),
        file(HOME, b"RARPREF0\x01\x04stop\x02", "Bays"),
        extra,
    ] {
        assert!(!edit.permits(&save, &wrong, 1));
    }
    edit.observe(&save, &picture("Bays", true), 1).unwrap();
    assert!(!edit.dirty());
    assert!(!edit.permits(&save, &valid, 1));
    edit.observe(
        &action(Action::Event(Input::Back)),
        &picture("Bays", false),
        0,
    )
    .unwrap();
    assert!(!edit.dirty());
}
#[test]
fn no_label_or_invalid_snapshot_acknowledges_an_edit() {
    let mut editor = draft();
    for (request, shown, preview, writes) in [
        (
            Action::Resize(crate::contract::view::Orientation::Portrait),
            "Bays",
            true,
            0,
        ),
        (Action::Event(Input::Activate(4)), "Bays", true, 0),
        (Action::Event(Input::Activate(4)), "Bay", true, 1),
        (Action::Event(Input::Activate(4)), "Bays", false, 1),
        (Action::Event(Input::Activate(4)), "Bays", true, 2),
        (
            Action::Resume(crate::contract::view::Orientation::Portrait),
            "Bay",
            false,
            0,
        ),
        (
            Action::Event(Input::Replace(3, Text::new("Bay").unwrap())),
            "Bays",
            false,
            0,
        ),
    ] {
        assert!(
            editor
                .observe(&action(request), &picture(shown, preview), writes)
                .is_err()
        );
        assert!(editor.dirty());
    }
    for malformed in [
        b"".as_slice(),
        b"RARPREF0",
        b"RARPREF0\x01\x04card\x02\x01\x00",
        b"RARPREF0\x01\x04card\x02\x01\x00\x00",
        b"RARPREF0\x01\x04card\x02\x01\x00\xff",
    ] {
        let mut f = Files::EMPTY;
        f.replace(HOME, malformed).unwrap();
        assert!(Editor::load(&f).is_err());
    }
}
