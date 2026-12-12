//! The shell has only an exchange function. In these tests that function
//! talks to an independently instantiated server on the same test thread.
use super::{
    calculator::Machine,
    calculator_api::{Issue, Key, Op},
    client::Server,
    connector::{Event, Frame},
    display::{Change, KEYBOARD, POINTER, TOUCH},
    font::Cache,
    input::{Dispatch, frame},
    layout::Scene,
    render,
    tree::{Error, ROOT, Tree},
    ui::{Action, App, Role, Theme},
    workspace::{EXTERNAL, Failure, Focus, Life, Workspace},
};
use std::cell::RefCell;

thread_local! {
    static DEVICE:RefCell<(Server,Machine)>=RefCell::new(Default::default());
}
pub fn attach(w: &mut Workspace<'_>) {
    DEVICE.replace(Default::default());
    w.pad
        .attach(|word| {
            DEVICE.with_borrow_mut(|(port, app)| port.serve(word, |code| app.reply(code)).ok())
        })
        .unwrap();
}

fn event(w: &mut Workspace<'_>, event: Event<'_>) -> Dispatch {
    let epoch = w.seat.epoch();
    frame(w, Frame { event, epoch }, 100).unwrap()
}

fn tap(w: &mut Workspace<'_>, action: Action) -> Dispatch {
    let s = Scene::new(w);
    let mut at = None;
    s.visit(|c| {
        if c.interactive() && c.node.action == action {
            at = Some(c.node.bounds.center());
        }
    });
    let (x, y) = at.unwrap_or_else(|| panic!("missing {action:?}"));
    let scale = i32::from(w.seat.active().scale);
    let (x, y) = ((x * scale / 100) as u16, (y * scale / 100) as u16);
    event(
        w,
        if w.seat.inputs() & TOUCH != 0 {
            Event::Touch(x, y)
        } else {
            Event::Click(x, y)
        },
    )
}

#[test]
fn explicitly_transfer_only_a_final_result_into_the_retained_selection() {
    let (mut docs, mut scratch) = ([0; 8192], [0; 4096]);
    let mut w = Workspace::sample(123, &mut docs, &mut scratch).unwrap();
    attach(&mut w);
    let prior = w.note.text().to_string();
    w.note.select(8, 0).unwrap();
    let selection = w.note.position();
    assert!(w.pad.view().is_none());
    assert!(w.perform(Action::Calculate(Key::Digit(1)), 2).is_err());
    tap(&mut w, Action::Switch(App::Calculator));
    assert_eq!(w.pad.requests(), Some(1));
    for key in [Key::Digit(1), Key::Digit(2), Key::Apply(Op::Multiply)] {
        tap(&mut w, Action::Calculate(key));
        assert!(!w.can_insert_result());
        assert_eq!(w.perform(Action::InsertResult, 5), Err(Failure::Busy));
    }
    let before = w.continuity();
    event(
        &mut w,
        Event::Change(Change::Dock(EXTERNAL, KEYBOARD | POINTER)),
    );
    event(&mut w, Event::Scale(125));
    assert_eq!(w.continuity(), before);
    assert_eq!(w.pad.requests(), Some(4));
    for s in ["", "9+2k", "9×", "5 6", "123456789"] {
        assert_eq!(
            w.commit_text(w.seat.epoch(), KEYBOARD, s, 10),
            Err(Failure::Unsupported)
        );
    }
    assert!(w.commit_text(1, KEYBOARD, "99=", 10).is_err());
    assert_eq!(w.pad.requests(), Some(4));
    event(&mut w, Event::Text(KEYBOARD, "3.5"));
    event(&mut w, Event::Key(1));
    assert_eq!(w.pad.result(), Some("42"));
    assert_eq!(w.note.text(), prior);
    assert_eq!(w.note.position(), selection);
    event(&mut w, Event::Key(32));
    assert!(w.perform(Action::InsertResult, 13).is_err());
    event(&mut w, Event::Key(35));
    assert_eq!(w.continuity(), before);
    assert_eq!(w.pad.requests(), Some(8));
    tap(&mut w, Action::InsertResult);
    assert_eq!(w.focus, Focus::Editor);
    let after = prior.replacen("Saturday", "42", 1);
    assert_eq!(w.note.text(), after);
    event(&mut w, Event::Key(6));
    assert_eq!(w.note.text(), prior);
    assert_eq!(w.note.position().selection(), 0..8);
    event(&mut w, Event::Key(7));
    assert_eq!(w.note.text(), after);
    assert_eq!(w.pad.requests(), Some(8));
    w.save(|_| Ok(())).unwrap();
    w.suspend(App::Calculator).unwrap();
    assert_eq!(w.instance(App::Calculator).status, Life::Suspended);
    w.close(App::Calculator).unwrap();
    assert_eq!(w.pad.requests(), Some(9));
    w.switch(App::Calculator).unwrap();
    assert_ne!(w.instance(App::Calculator).id, before.instance.id);
    assert_eq!(w.pad.display(), "0");
    assert_eq!(w.pad.result(), None);
}

#[test]
fn result_requires_a_live_authorized_editor_and_space() {
    for read_only in [false, true] {
        let (mut store, mut scratch) = ([0; 4096], [0; 4]);
        let mut docs = Tree::fresh(&mut store).unwrap();
        let id = docs.create(ROOT, "Small", b"note").unwrap();
        let mut w = Workspace::new(12, docs, &mut scratch, id, read_only).unwrap();
        attach(&mut w);
        w.switch(App::Calculator).unwrap();
        for key in [
            Key::Digit(5),
            Key::Apply(Op::Divide),
            Key::Digit(0),
            Key::Equals,
        ] {
            w.perform(Action::Calculate(key), 2).unwrap();
        }
        assert!(!w.can_insert_result());
        assert_eq!(w.pad.view().unwrap().issue, Issue::DivideByZero);
        w.perform(Action::Calculate(Key::Digit(4)), 3).unwrap();
        w.perform(Action::Submit, 3).unwrap();
        assert!(!w.can_insert_result());
        assert_eq!(
            w.perform(Action::InsertResult, 4),
            Err(if read_only {
                Failure::ReadOnly
            } else {
                Failure::File(Error::Full)
            })
        );
        assert_eq!(w.note.text(), "note");
        assert_eq!(w.app(), App::Calculator);
    }
}

#[test]
fn missing_peer_or_bad_stamp_invalidates_cached_digits() {
    let (mut docs, mut scratch) = ([0; 8192], [0; 4096]);
    let mut w = Workspace::sample(99, &mut docs, &mut scratch).unwrap();
    w.pad
        .attach(|word| match word >> 8 {
            1 => Some([256, 0, 0, 0]),
            2 => Some([512 + 192, 7, 0, 0]),
            3 => Some([512 + 192, 7, 0, 0]),
            _ => panic!("reused retired channel"),
        })
        .unwrap();
    assert!(w.pad.attach(|_| None).is_err());
    w.switch(App::Calculator).unwrap();
    w.perform(Action::Submit, 1).unwrap();
    assert_eq!(w.pad.result(), Some("7"));
    assert_eq!(w.perform(Action::Erase, 2), Err(Failure::Offline));
    assert!(!w.pad.live());
    assert_eq!(w.pad.display(), "");
    assert!(!w.can_insert_result());
    assert!(w.perform(Action::InsertResult, 4).is_err());
    w.switch(App::Files).unwrap();
    w.switch(App::Calculator).unwrap();
    assert_eq!(w.pad.status(), "Unavailable");
    assert!(w.perform(Action::Submit, 5).is_err());
}

#[test]
fn every_button_is_reachable_and_partial_paint_matches_full() {
    let (mut docs, mut scratch) = ([0; 8192], [0; 4096]);
    let mut w = Workspace::sample(84, &mut docs, &mut scratch).unwrap();
    attach(&mut w);
    let mut cache = Cache::new();
    for desktop in [false, true] {
        if desktop {
            event(
                &mut w,
                Event::Change(Change::Dock(EXTERNAL, KEYBOARD | POINTER)),
            );
        }
        for scale in [100, 110, 125] {
            event(&mut w, Event::Scale(scale));
            for library in [false, true] {
                w.app_library = library;
                for (theme, large) in [
                    (Theme::Paper, false),
                    (Theme::Ink, true),
                    (Theme::Contrast, true),
                ] {
                    w.preferences.theme = theme;
                    w.preferences.large_text = large;
                    w.switch(App::Calculator).unwrap();
                    w.cursor = None;
                    w.perform(Action::Calculate(Key::Clear), 1).unwrap();
                    let mut count = 0;
                    let mut areas = Vec::new();
                    let s = Scene::new(&w);
                    s.visit(|c| {
                        if matches!(c.node.action, Action::Calculate(_)) {
                            count += 1;
                        }
                        let r = c.node.bounds;
                        if c.interactive() {
                            let (x, y) = r.center();
                            assert_eq!(s.hit(x, y), Some(c.node.action));
                            if c.node.role == Role::Button {
                                assert!(r.w >= 44 && r.h >= 44, "{:?}", c.node);
                            }
                            for prior in &areas {
                                assert!(r.clip(*prior).empty());
                            }
                            areas.push(r);
                        }
                        assert_eq!(r.clip(s.g.screen), r);
                    });
                    assert_eq!(count, 20);
                    let d = w.seat.active();
                    let mut retained = vec![0u32; usize::from(d.width) * usize::from(d.height)];
                    let all = s.g.screen;
                    assert!(render::physical(&w, &mut retained, &mut cache, all));
                    for key in [
                        Key::Digit(9),
                        Key::Apply(Op::Add),
                        Key::Digit(7),
                        Key::Equals,
                    ] {
                        let Dispatch::Redraw(damage) = tap(&mut w, Action::Calculate(key)) else {
                            panic!()
                        };
                        if !desktop {
                            assert!(damage.h < all.h / 3);
                        }
                        assert!(render::physical(&w, &mut retained, &mut cache, damage));
                        let mut full = vec![u32::MAX; retained.len()];
                        assert!(render::physical(&w, &mut full, &mut cache, all));
                        assert!(retained == full, "{scale} {theme:?} {key:?}");
                    }
                    assert_eq!(w.pad.result(), Some("16"));
                }
            }
        }
    }
}

#[test]
fn quarantining_a_client_abandons_its_endpoint_exactly_once() {
    use std::cell::Cell;
    thread_local! {static CLOSED:Cell<u32>=const{Cell::new(0)};}
    CLOSED.set(0);
    let (mut docs, mut scratch) = ([0; 8192], [0; 4096]);
    let mut w = Workspace::sample(77, &mut docs, &mut scratch).unwrap();
    w.pad
        .connect(|_| None, || CLOSED.set(CLOSED.get() + 1))
        .unwrap();
    w.switch(App::Calculator).unwrap();
    assert_eq!(CLOSED.get(), 1);
    w.pad.disconnect();
    assert!(w.pad.attach(|_| None).is_err());
    assert!(w.perform(Action::Submit, 3).is_err());
    assert_eq!(CLOSED.get(), 1);
}
