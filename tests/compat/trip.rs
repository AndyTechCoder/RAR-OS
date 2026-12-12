//! A well-framed worker response can still disagree with the trusted
//! action. These checks exercise that boundary without an interpreter.
use super::*;
use crate::contract::{
    Cpu,
    bridge::Preference,
    digest,
    protocol::{Command, Item, Start},
    view::Node,
};

fn file(text: &str) -> Files {
    let mut f = Files::EMPTY;
    f.replace(
        HOME,
        &[
            HEADER,
            &(text.len() as u16).to_le_bytes()[..],
            text.as_bytes(),
        ]
        .concat(),
    )
    .unwrap();
    f
}
fn start() -> Message<'static> {
    Message::Start(
        crate::contract::view::Orientation::Portrait,
        Start {
            cpu: Cpu::Arm64,
            item: Item::Waypoints,
            preference: Preference::Automatic,
        },
    )
}
fn command(a: Action) -> Message<'static> {
    Message::Command(Command {
        invocation: 9,
        epoch: 3,
        action: a,
    })
}
fn event(input: Input) -> Message<'static> {
    command(Action::Event(input))
}
fn frame(child: bool, text: &str) -> Surface {
    use Role::*;
    let mut s = Surface::EMPTY;
    s.invocation = 9;
    s.epoch = 4;
    s.phase = Phase::Foreground;
    s.title = Text::new("Waypoints").unwrap();
    let rows = &[
        (Column, ""),
        (Label, "Title"),
        (Edit, text),
        (Button, if child { "Use this stop" } else { "Edit stop" }),
        (Button, "Save trip"),
        (Label, "Status"),
    ];
    for (i, (role, value)) in rows.iter().enumerate() {
        if i == 4 && child {
            continue;
        }
        let root = if child { 11 } else { 1 };
        s.add(Node {
            role: *role,
            id: root + i as u32,
            parent: if i == 0 { 0 } else { root },
            text: Text::new(value).unwrap(),
            clickable: *role == Button,
            ..Node::EMPTY
        })
        .unwrap();
    }
    s.select(if child { 13 } else { 3 }).unwrap();
    s.validate().unwrap();
    s
}
fn initialized() -> Editor {
    let mut e = Editor::load("org.example.waypoints", 1, &file("Bay")).unwrap();
    e.observe(
        &start(),
        Phase::Destroyed,
        &frame(false, "Bay"),
        Timeline {
            callbacks: history(&[1, 2, 3]),
            ..Default::default()
        },
        0,
    )
    .unwrap();
    e
}

#[test]
fn only_the_presented_value_of_the_registered_action_can_be_committed() {
    let hash = digest(&[
        b"RAR activity preferences\0",
        b"Lorg/example/waypoints/Home;",
    ]);
    let name: String = hash[..20].iter().map(|n| format!("{n:02x}")).collect();
    assert_eq!(HOME, format!("prefs-{name}"));
    let mut e = initialized();
    let saving = event(Input::Activate(5));
    let exact = file("Bay");
    assert!(e.permits(&saving, &exact, 1));
    assert!(!e.permits(&saving, &exact, 2));
    for other in [
        start(),
        command(Action::Resize(crate::contract::view::Orientation::Portrait)),
        command(Action::Resume(crate::contract::view::Orientation::Portrait)),
        event(Input::Activate(4)),
        event(Input::Focus(5)),
        event(Input::Back),
    ] {
        assert!(!e.permits(&other, &exact, 1));
    }
    let bytes = exact.open(0).unwrap().data();
    for i in 0..bytes.len() {
        let mut changed = bytes.to_vec();
        changed[i] ^= 1;
        for data in [&changed[..], &bytes[..i]] {
            let mut f = Files::EMPTY;
            f.replace(HOME, data).unwrap();
            assert!(!e.permits(&saving, &f, 1));
        }
    }
    let mut other = Files::EMPTY;
    other.replace("other", bytes).unwrap();
    assert!(!e.permits(&saving, &other, 1));
    let mut extra = exact.clone();
    extra.replace("another", b"extra").unwrap();
    assert!(!e.permits(&saving, &extra, 1));
    let value = "Bay É";
    e.observe(
        &event(Input::Replace(3, Text::new(value).unwrap())),
        Phase::Foreground,
        &frame(false, value),
        Timeline::default(),
        0,
    )
    .unwrap();
    assert!(e.dirty());
    assert!(!e.permits(&saving, &exact, 1));
    assert!(e.permits(&saving, &file(value), 1));
    assert!(
        e.observe(
            &saving,
            Phase::Foreground,
            &frame(false, "different"),
            Timeline::default(),
            1
        )
        .is_err()
    );
    e.observe(
        &saving,
        Phase::Foreground,
        &frame(false, value),
        Timeline::default(),
        0,
    )
    .unwrap();
    assert!(e.dirty());
    e.observe(
        &saving,
        Phase::Foreground,
        &frame(false, value),
        Timeline::default(),
        1,
    )
    .unwrap();
    assert!(e.ready());
}
#[test]
fn request_history_ownership_and_frozen_draft_are_checked_across_views() {
    let mut e = initialized();
    let launch = event(Input::Activate(4));
    let child = frame(true, "Bay");
    let open = Timeline {
        pending: Some(37),
        callbacks: history(&[4, 17, 18, 19, 5]),
        ..Default::default()
    };
    for t in [
        Timeline {
            pending: Some(38),
            ..open
        },
        Timeline { returns: 1, ..open },
        Timeline {
            callbacks: 0,
            ..open
        },
    ] {
        assert!(e.observe(&launch, Phase::Foreground, &child, t, 0).is_err());
    }
    assert!(
        e.observe(
            &command(Action::Resize(crate::contract::view::Orientation::Portrait)),
            Phase::Foreground,
            &child,
            open,
            0
        )
        .is_err()
    );
    e.observe(&launch, Phase::Foreground, &child, open, 0)
        .unwrap();
    assert!(e.pending());
    assert!(!e.permits(&event(Input::Activate(5)), &file("Bay"), 1));
    assert!(
        e.observe(
            &command(Action::Resize(crate::contract::view::Orientation::Portrait)),
            Phase::Foreground,
            &child,
            Timeline {
                pending: Some(38),
                ..Default::default()
            },
            0
        )
        .is_err()
    );
    let cancel = event(Input::Back);
    let cancelled = Timeline {
        delivered: Some((37, 0)),
        returns: 1,
        callbacks: history(&[24, 20, 7, 2, 9, 3, 21, 22]),
        pending: None,
    };
    let mut home = frame(false, "Bay");
    home.select(4).unwrap();
    for t in [
        Timeline {
            delivered: Some((38, 0)),
            ..cancelled
        },
        Timeline {
            returns: 3,
            ..cancelled
        },
        Timeline {
            delivered: Some((37, -1)),
            ..cancelled
        },
    ] {
        assert!(e.observe(&cancel, Phase::Foreground, &home, t, 0).is_err());
    }
    assert!(
        e.observe(
            &cancel,
            Phase::Foreground,
            &frame(false, "changed"),
            cancelled,
            0
        )
        .is_err()
    );
    e.observe(&cancel, Phase::Foreground, &home, cancelled, 0)
        .unwrap();
    assert!(e.ready());
    assert!(
        e.observe(&cancel, Phase::Foreground, &home, cancelled, 0)
            .is_err()
    );
}

#[test]
fn private_namespaces_and_their_save_actions_cannot_be_swapped() {
    let hash = digest(&[
        b"RAR activity preferences\0",
        b"Lorg/example/postcard/Home;",
    ]);
    let name: String = hash[..20].iter().map(|n| format!("{n:02x}")).collect();
    assert_eq!(POST_HOME, format!("prefs-{name}"));
    let record = |name: &str, magic: &[u8]| {
        let mut f = Files::EMPTY;
        f.replace(name, &[magic, &b"\x03\0Bay"[..]].concat())
            .unwrap();
        f
    };
    let saving = event(Input::Activate(5));
    let mut post =
        Editor::load("org.example.postcard", 2, &record(POST_HOME, POST_HEADER)).unwrap();
    assert!(Editor::load("org.example.postcard", 3, &Files::EMPTY).is_err());
    let way = initialized();
    let (field, actual) = Controls::read(&frame(false, "Bay"), false, way.edition).unwrap();
    assert_eq!(actual.as_str(), "Bay");
    assert!(Controls::read(&frame(false, "Bay"), false, post.edition).is_err());
    // Even if the two programs issue identical local handle numbers, only
    // the authenticated package's own single-file transaction can pass.
    post.parent = Some(field);
    for name in [HOME, POST_HOME] {
        for header in [HEADER, POST_HEADER] {
            let files = record(name, header);
            for (e, path, key) in [(&way, HOME, HEADER), (&post, POST_HOME, POST_HEADER)] {
                let exact = name == path && key == header;
                assert_eq!(e.edition.saved(&files).is_ok(), exact);
                assert_eq!(e.permits(&saving, &files, 1), exact);
            }
        }
    }
}

#[test]
fn only_the_busy_indicator_is_permitted_for_the_second_postcard_release() {
    for role in [Role::Busy, Role::Progress, Role::Label] {
        let mut s = Surface::EMPTY;
        s.invocation = 9;
        s.epoch = 4;
        s.phase = Phase::Foreground;
        s.title = Text::new("Postcard").unwrap();
        for mut n in frame(true, "Bay").nodes().iter().copied() {
            if n.role == Role::Button {
                s.add(Node {
                    id: 19,
                    role,
                    parent: 11,
                    ..Node::EMPTY
                })
                .unwrap();
                n.text = Text::new("Use changes").unwrap();
            }
            s.add(n).unwrap();
        }
        s.select(13).unwrap();
        s.validate().unwrap();
        assert_eq!(
            Controls::read(&s, true, Edition::Postcard(2)).is_ok(),
            role == Role::Busy
        );
        assert!(Controls::read(&s, true, Edition::Postcard(1)).is_err());
        assert!(Controls::read(&s, true, Edition::Waypoints(3)).is_err());
    }
}
