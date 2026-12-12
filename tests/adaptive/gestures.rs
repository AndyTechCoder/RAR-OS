//! Native contact trajectories across density and lifecycle changes.
use super::{
    connector::{self, Event, Frame},
    display::{Change, Contact, KEYBOARD, POINTER, Phase, Point, TOUCH},
    input::{self, Dispatch},
    layout::Scene,
    ui::{Action, App},
    workspace::{EXTERNAL, Failure, Focus, Workspace},
};
fn send(w: &mut Workspace<'_>, event: Event<'_>, now: u64) -> Result<Dispatch, Failure> {
    let epoch = w.seat.epoch();
    input::frame(w, Frame { epoch, event }, now)
}
fn step(
    w: &mut Workspace<'_>,
    device: u8,
    slot: u8,
    phase: u8,
    (x, y): (i32, i32),
    now: u64,
) -> Dispatch {
    let d = w.seat.active();
    let mut wire = [b'G', w.seat.epoch() as u8, device, slot, phase, 0, 0, 0, 0];
    wire[5..7].copy_from_slice(&d.to_pixels(x.try_into().unwrap()).to_le_bytes());
    wire[7..].copy_from_slice(&d.to_pixels(y.try_into().unwrap()).to_le_bytes());
    input::frame(w, connector::parse(&wire).unwrap(), now).unwrap()
}
#[test]
fn hold_drag_extend_replace_and_undo_across_screens() {
    for scale in [100, 110, 125] {
        let (mut docs, mut buf) = ([0; 8192], [0; 4096]);
        let mut w = Workspace::sample(1, &mut docs, &mut buf).unwrap();
        send(&mut w, Event::Scale(scale), 1).unwrap();
        let s = Scene::new(&w);
        let body = s.g.body;
        let p = (body.x + 8, body.y + 5);
        let route = body.x + s.style.body.measure("Route");
        let original = w.note.text().to_owned();
        step(&mut w, TOUCH, 1, 0, p, 2);
        step(&mut w, TOUCH, 1, 2, p, 42);
        assert_eq!(&w.note.text()[w.note.position().selection()], "Route");
        assert!(!w.dirty());
        step(&mut w, TOUCH, 1, 0, (body.x, p.1), 43);
        step(&mut w, TOUCH, 1, 1, (route, p.1), 44);
        step(&mut w, TOUCH, 1, 2, (route, p.1), 45);
        assert_eq!(&w.note.text()[w.note.position().selection()], "Route");
        let before = w.continuity();
        step(&mut w, TOUCH, 0, 0, p, 46);
        let stale = Frame {
            epoch: w.seat.epoch(),
            event: Event::Contact {
                device: TOUCH,
                slot: 0,
                phase: Phase::Up,
                position: Point {
                    x: p.0 as u16,
                    y: p.1 as u16,
                },
            },
        };
        send(
            &mut w,
            Event::Change(Change::Dock(EXTERNAL, POINTER | KEYBOARD)),
            47,
        )
        .unwrap();
        assert!(input::frame(&mut w, stale, 48).is_err());
        assert_eq!(w.continuity(), before);
        send(&mut w, Event::Key(22), 49).unwrap();
        assert_eq!(&w.note.text()[w.note.position().selection()], "Route ");
        send(&mut w, Event::Text(KEYBOARD, "Café "), 50).unwrap();
        assert!(w.note.text().contains("\nCafé  \n"));
        send(&mut w, Event::Key(6), 51).unwrap();
        assert_eq!(w.note.text(), original);
        send(&mut w, Event::Key(27), 52).unwrap();
        assert_eq!(w.note.position().selection(), 0..original.len());
        send(&mut w, Event::Scale(scale), 53).unwrap();
        let s = Scene::new(&w);
        let body = s.g.body;
        let end = (body.x + s.style.body.measure("Route"), body.y + 3);
        step(&mut w, POINTER, 0, 0, end, 54);
        step(&mut w, POINTER, 0, 1, (body.x, end.1), 55);
        step(&mut w, POINTER, 0, 3, (body.x, end.1), 56);
        assert_eq!(&w.note.text()[w.note.position().selection()], "Route");
        assert_eq!(w.note.text(), original);
        assert!(w.cursor.is_none());
        assert_eq!(w.focus, Focus::Editor);
    }
}

#[test]
fn scrolling_rows_cannot_open_or_delete_files_even_after_reversal() {
    for scale in [100, 110, 125] {
        let (mut docs, mut buf) = ([0; 16384], [0; 4096]);
        let mut w = Workspace::sample(1, &mut docs, &mut buf).unwrap();
        send(&mut w, Event::Scale(scale), 1).unwrap();
        w.switch(App::Terminal).unwrap();
        for i in 0..20 {
            w.command(&format!("touch Journal/File{i}"), 1).unwrap();
        }
        w.command("ls Journal", 2).unwrap();
        for app in [App::Terminal, App::Files, App::Notes] {
            w.switch(app).unwrap();
            if app == App::Notes {
                let end = w.note.text().len();
                w.note.select(end, end).unwrap();
                w.commit_text(
                    w.seat.epoch(),
                    TOUCH,
                    &"\nA long walk along the coast.".repeat(26),
                    3,
                )
                .unwrap();
                w.note.scroll_to(0).unwrap();
            }
            let s = Scene::new(&w);
            let b = s.g.body;
            let line = if app == App::Files {
                s.file_height()
            } else {
                s.style.body.line()
            };
            let a = (b.right() - 7, b.y + line + 5);
            let dest = (a.0, a.1 - line);
            let start = |w: &Workspace<'_>| match app {
                App::Terminal => w.terminal.top,
                App::Notes => w.note.position().top,
                _ => w.first_visible,
            };
            let prior = start(&w);
            let snapshot = w.docs().snapshot().to_vec();
            let current = (w.note.document(), w.selected, w.folder);
            if app == App::Files {
                let mut trash = None;
                s.visit(|c| {
                    if c.node.action == Action::Trash && c.interactive() {
                        trash = Some(c.node.bounds.center());
                    }
                });
                step(&mut w, TOUCH, 4, 0, trash.unwrap(), 3);
            }
            step(&mut w, TOUCH, 0, 0, a, 4);
            step(&mut w, TOUCH, 0, 1, dest, 5);
            assert!(start(&w) > prior, "{app:?} {scale}");
            step(&mut w, TOUCH, 0, 1, a, 6);
            assert_eq!(start(&w), prior);
            step(&mut w, TOUCH, 0, 2, a, 7);
            if app == App::Files {
                let mut trash = None;
                Scene::new(&w).visit(|c| {
                    if c.node.action == Action::Trash && c.interactive() {
                        trash = Some(c.node.bounds.center());
                    }
                });
                step(&mut w, TOUCH, 4, 2, trash.unwrap(), 8);
            }
            assert_eq!(w.app(), app);
            assert_eq!((w.note.document(), w.selected, w.folder), current);
            assert_eq!(w.docs().snapshot(), snapshot);
        }
    }
}

#[test]
fn button_cannot_rearm_after_drag_duplicate_or_other_input() {
    let (mut docs, mut buf) = ([0; 8192], [0; 4096]);
    let mut w = Workspace::sample(1, &mut docs, &mut buf).unwrap();
    let base = Contact {
        epoch: 1,
        display: 1,
        device: TOUCH,
        slot: 0,
        phase: Phase::Down,
        position: Point { x: 110, y: 450 },
    };
    for mode in 0..4 {
        input::contact(&mut w, base, 1).unwrap();
        match mode {
            0 => {
                step(&mut w, TOUCH, 0, 1, (71, 440), 2);
                step(&mut w, TOUCH, 0, 1, (110, 450), 3);
            }
            1 => assert!(input::contact(&mut w, base, 2).is_err()),
            2 => {
                send(&mut w, Event::Text(TOUCH, "x"), 2).unwrap();
            }
            _ => {
                w.leave_surface();
                assert!(
                    input::contact(
                        &mut w,
                        Contact {
                            phase: Phase::Up,
                            ..base
                        },
                        3
                    )
                    .is_err()
                );
                continue;
            }
        }
        input::contact(
            &mut w,
            Contact {
                phase: Phase::Up,
                ..base
            },
            4,
        )
        .unwrap();
        assert_eq!(w.app(), App::Notes);
    }
    send(&mut w, Event::Touch(110, 450), 5).unwrap();
    assert_eq!(w.app(), App::Files);
}

fn tap_action(w: &mut Workspace<'_>, action: Action) {
    let s = Scene::new(w);
    let mut chosen = None;
    let mut rects = Vec::new();
    s.visit(|c| {
        if !c.interactive() {
            return;
        }
        let r = c.node.bounds;
        assert_eq!(r.clip(s.g.screen), r);
        for &(a, b) in &rects {
            assert!(
                r.clip(b).empty(),
                "overlap {:?} {a:?} in {:?}",
                c.node.action,
                s.g.screen
            );
        }
        rects.push((c.node.action, r));
        if c.node.action == action {
            chosen = Some(r);
        }
    });
    let r = chosen.unwrap_or_else(|| panic!("expected {action:?}"));
    let (x, y) = r.center();
    assert_eq!(s.hit(x, y), Some(action));
    let d = w.seat.active();
    let (x, y) = (d.to_pixels(x as u16), d.to_pixels(y as u16));
    let event = if w.seat.inputs() & TOUCH != 0 {
        Event::Touch(x, y)
    } else {
        Event::Click(x, y)
    };
    send(w, event, 10).unwrap();
}
#[test]
fn private_copy_moves_exact_clusters_across_display_changes_and_never_crosses_apps() {
    for scale in [100, 110, 125] {
        for large in [false, true] {
            let (mut docs, mut buf) = ([0; 16384], [0; 12288]);
            let mut w = Workspace::sample(1, &mut docs, &mut buf).unwrap();
            w.preferences.large_text = large;
            send(&mut w, Event::Scale(scale), 1).unwrap();
            let value = "cafe\u{301} 🏝️ ".repeat(102);
            w.note.select(17, 22).unwrap();
            w.commit_text(w.seat.epoch(), TOUCH, &value, 2).unwrap();
            w.note.select(17 + value.len(), 17).unwrap();
            tap_action(&mut w, Action::CopyText);
            assert!(w.has_copy() && w.can_paste());
            assert!(w.note.position().selection().is_empty());
            tap_action(&mut w, Action::PasteText);
            assert!(w.note.text().contains(&value.repeat(2)));
            w.note.select(17, 17 + value.len()).unwrap();
            tap_action(&mut w, Action::CutText);
            let prior = w.note.text().to_owned();
            send(
                &mut w,
                Event::Change(Change::Dock(EXTERNAL, KEYBOARD | POINTER)),
                14,
            )
            .unwrap();
            send(&mut w, Event::Scale(scale), 15).unwrap();
            assert!(w.has_copy());
            send(&mut w, Event::Key(30), 16).unwrap();
            assert!(w.note.text().contains(&value.repeat(2)));
            send(&mut w, Event::Key(6), 17).unwrap();
            assert!(w.note.text() == prior);
            w.note.select(17, 17 + value.len()).unwrap();
            send(&mut w, Event::Key(29), 18).unwrap();
            w.note.select(17, 17 + value.len()).unwrap();
            send(&mut w, Event::Key(28), 19).unwrap();
            assert!(!w.note.text().contains(&value));
            tap_action(&mut w, Action::PasteText);
            assert_eq!(w.note.text(), prior);
            w.note.select(17, 17 + value.len()).unwrap();
            tap_action(&mut w, Action::SelectText);
            assert_eq!(w.note.position().selection(), 0..prior.len());
            tap_action(&mut w, Action::EndSelection);
            assert!(w.note.position().selection().is_empty());
            w.switch(App::Terminal).unwrap();
            assert!(!w.has_copy() && !w.can_paste());
            assert!(w.perform(Action::PasteText, 20).is_err());
            assert!(w.terminal.input.as_str().is_empty());
            w.switch(App::Notes).unwrap();
            assert!(!w.has_copy() && !w.can_paste());
            assert!(send(&mut w, Event::Key(30), 21).is_err());
            assert_eq!(w.note.text(), prior);
        }
    }
}

#[test]
fn copy_and_cut_refuse_oversize_atomically_and_clear_on_surface_loss() {
    let (mut docs, mut buf) = ([0; 16384], [0; 12288]);
    let mut w = Workspace::sample(1, &mut docs, &mut buf).unwrap();
    w.note.select(17, 22).unwrap();
    w.perform(Action::CopyText, 1).unwrap();
    let start = w.note.position().caret;
    let value = "ñ".repeat(3000);
    w.note.insert(&value, 2).unwrap();
    assert!(w.note.select(start, start + value.len() - 1).is_err());
    w.note.select(start, start + value.len()).unwrap();
    let before = (w.note.text().to_owned(), w.continuity());
    for action in [Action::CutText, Action::CopyText] {
        assert!(Scene::new(&w).index_of(action).is_none());
        assert!(w.perform(action, 3).is_err());
        assert_eq!(w.note.text(), before.0);
        assert_eq!(w.continuity(), before.1);
    }
    w.note.select(0, 0).unwrap();
    w.perform(Action::PasteText, 4).unwrap();
    assert!(w.note.text().starts_with("Route"));
    w.save(|_| Ok(())).unwrap();
    assert!(w.has_copy());
    w.perform(Action::Open(3), 5).unwrap();
    assert!(!w.has_copy());
    w.note.select(0, 3).unwrap();
    w.perform(Action::CopyText, 6).unwrap();
    w.leave_surface();
    assert!(!w.has_copy());
}
