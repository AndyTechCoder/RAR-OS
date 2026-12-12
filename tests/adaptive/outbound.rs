//! The invitation only exposes a choice. It cannot connect an adapter.
use super::{
    connector::{Event, Frame},
    display::{Change, KEYBOARD, POINTER, TOUCH},
    font::Cache,
    input::{self, Dispatch},
    layout::Scene,
    render,
    share::{Error, Feedback, Page, valid_note},
    tree::Tree,
    ui::{Action, App, Preferences, Theme},
    workspace::{EXTERNAL, Failure, Resulting, Workspace},
};
const BODY: &[u8] = "Café 01a286cd".as_bytes();

fn fresh<'a>(
    storage: &'a mut [u8],
    scratch: &'a mut [u8],
    data: &[u8],
    recovery: bool,
) -> Workspace<'a> {
    let mut tree = Tree::fresh(storage).unwrap();
    let id = tree.create(0, "Shared card", data).unwrap();
    Workspace::new(118, tree, scratch, id, recovery).unwrap()
}
#[test]
fn current_note_needs_an_independent_nonreplayed_approval() {
    let mut frame = vec![u32::MAX; 640 * 480];
    let mut cache = Cache::new();
    for desktop in [false, true] {
        for theme in [Theme::Paper, Theme::Ink, Theme::Contrast] {
            for large_text in [false, true] {
                for scale in [100, 110, 125] {
                    let mut storage = vec![0; 32768];
                    let mut scratch = vec![0; 16384];
                    let mut w = fresh(&mut storage, &mut scratch, BODY, false);
                    w.preferences = Preferences {
                        theme,
                        large_text,
                        ..Preferences::STANDARD
                    };
                    if desktop {
                        w.change(1, Change::Dock(EXTERNAL, POINTER | KEYBOARD))
                            .unwrap();
                    }
                    let mut d = w.seat.active();
                    if scale != 100 {
                        d.scale = scale;
                        w.change(w.seat.epoch(), Change::Mode(d)).unwrap();
                    }
                    assert_eq!(Scene::new(&w).index_of(Action::Nearby), None);
                    assert_eq!(w.perform(Action::Nearby, 1), Err(Failure::Unsupported));
                    w.offer_nearby(2).unwrap();
                    assert_eq!(w.offer_nearby(3), Err(Failure::Busy));
                    let layout = Scene::new(&w);
                    let mut target = None;
                    layout.visit(|c| {
                        if c.node.action == Action::Nearby {
                            assert_eq!(c.node.name, "Share");
                            assert!(target.replace(c.node.bounds.center()).is_none());
                        }
                    });
                    let (x, y) = target.unwrap();
                    assert_eq!(layout.hit(x, y), Some(Action::Nearby));
                    assert!(layout.index_of(Action::Nearby).is_some());
                    assert!(render::physical(
                        &w,
                        &mut frame,
                        &mut cache,
                        layout.g.screen
                    ));
                    let epoch = w.seat.epoch();
                    let point = (d.to_pixels(x as u16), d.to_pixels(y as u16));
                    if !desktop && scale == 100 {
                        assert_eq!(point, (266, 70));
                    }
                    let event = if desktop {
                        Event::Click(point.0, point.1)
                    } else {
                        Event::Touch(point.0, point.1)
                    };
                    let submitted = Frame { epoch, event };
                    assert_eq!(input::frame(&mut w, submitted, 4), Ok(Dispatch::Nearby));
                    assert!(!w.share_available());
                    let (mut review, t, id) = w.take_nearby(5).ok().unwrap();
                    assert_eq!(review.scene().page, Page::Current(BODY.len() as u32));
                    assert!(!review.scene().primary);
                    assert_eq!(review.scene().display, d);
                    assert_eq!(review.epoch(), epoch + 1);
                    assert_eq!(review.frame(submitted, 6), Ok(Feedback::Stale));
                    let (x, y) = review.scene().layout().unwrap().positive.center();
                    let (x, y) = (d.to_pixels(x as u16), d.to_pixels(y as u16));
                    let vote = if desktop {
                        Event::Click(x, y)
                    } else {
                        Event::Touch(x, y)
                    };
                    assert_eq!(
                        review.frame(Frame { epoch, event: vote }, 7),
                        Ok(Feedback::Stale)
                    );
                    assert_eq!(
                        review.frame(
                            Frame {
                                epoch: epoch + 1,
                                event: vote
                            },
                            8
                        ),
                        Ok(Feedback::Answer(true))
                    );
                    assert_eq!(t.get(id).unwrap().data, BODY);
                    assert!(review.activate(Some(t.get(id).unwrap().data), 9).is_ok());
                    assert_eq!(review.activate(Some(BODY), 10), Err(Error::Binding));
                }
            }
        }
    }
}
#[test]
fn unavailable_changed_or_expired_notes_do_not_leave_a_lending_action() {
    for case in 0..16 {
        let mut storage = vec![0; 32768];
        let mut scratch = vec![0; 16384];
        let mut w = fresh(&mut storage, &mut scratch, BODY, false);
        w.offer_nearby(10).unwrap();
        if case == 0 {
            // Arming has no effect on its own.
            let w = w.take_nearby(11).err().unwrap();
            assert!(!w.share_available());
            continue;
        }
        if case >= 10 {
            assert_eq!(w.perform(Action::Nearby, 14), Ok(Resulting::Nearby));
            match case {
                10 => w.switch(App::Files).unwrap(),
                11 => w.note.select(0, 2).unwrap(),
                12 => w.commit_text(1, TOUCH, "changed", 15).unwrap(),
                13 => assert_eq!(w.perform(Action::Nearby, 15), Err(Failure::Busy)),
                _ => (),
            }
            let w = w
                .take_nearby(match case {
                    14 => 510,
                    15 => 13,
                    _ => 17,
                })
                .err()
                .unwrap();
            assert!(!w.share_available());
            continue;
        }
        match case {
            1 => {
                w.switch(App::Files).unwrap();
                w.switch(App::Notes).unwrap();
            }
            2 => {
                w.change(1, Change::Dock(EXTERNAL, KEYBOARD | POINTER))
                    .unwrap();
            }
            3 => {
                w.commit_text(1, TOUCH, "changed", 12).unwrap();
            }
            4 => w.note.select(0, 3).unwrap(),
            5 => w.app_library = true,
            6 => w.save_error = Some(Failure::Offline),
            7 => w.leave_surface(),
            _ => (),
        }
        let when = match case {
            8 => 9,
            9 => 510,
            _ => 15,
        };
        assert!(w.perform(Action::Nearby, when).is_err());
        assert!(!w.share_available());
        assert_eq!(w.perform(Action::Nearby, 16), Err(Failure::Unsupported));
    }
}
#[test]
fn validate_text_before_offer_and_again_on_receipt() {
    assert!(valid_note("Café\n🕊".as_bytes()));
    assert!(valid_note(&[b'a'; 16384]));
    for rejected in [
        &[][..],
        b"\t",
        b"x\r",
        b"\x00",
        &[255],
        "x\u{061c}".as_bytes(),
        "\u{200f}".as_bytes(),
        "title\u{202a}".as_bytes(),
        "\u{2066}".as_bytes(),
        &[b'x'; 16385],
    ] {
        assert!(!valid_note(rejected));
    }
    let mut storage = vec![0; 32768];
    let mut scratch = vec![0; 16384];
    let mut w = fresh(&mut storage, &mut scratch, BODY, true);
    assert!(w.offer_nearby(10).is_err());
    let mut w = fresh(&mut storage, &mut scratch, b"one\ttwo", false);
    assert!(w.offer_nearby(10).is_err());
}

#[test]
fn keyboard_moves_to_share_but_enter_on_the_new_sheet_cancels() {
    use super::workspace::Focus;
    let mut storage = vec![0; 32768];
    let mut scratch = vec![0; 16384];
    let mut w = fresh(&mut storage, &mut scratch, BODY, false);
    w.change(1, Change::Dock(EXTERNAL, KEYBOARD | POINTER))
        .unwrap();
    w.offer_nearby(100).unwrap();
    let stride = Scene::new(&w).index_of(Action::Nearby).unwrap();
    let key = |code| Frame {
        epoch: 2,
        event: Event::Key(code),
    };
    for _ in 0..=stride {
        input::frame(&mut w, key(3), 101).unwrap();
    }
    assert_eq!(w.focus, Focus::Control(Action::Nearby));
    assert_eq!(input::frame(&mut w, key(1), 102), Ok(Dispatch::Nearby));
    let (mut review, _, _) = w.take_nearby(103).ok().unwrap();
    assert_eq!(review.frame(key(1), 104), Ok(Feedback::Stale));
    let again = Frame { epoch: 3, ..key(1) };
    assert_eq!(review.frame(again, 105), Ok(Feedback::Answer(false)));
    assert!(review.activate(Some(BODY), 106).is_err());
}
