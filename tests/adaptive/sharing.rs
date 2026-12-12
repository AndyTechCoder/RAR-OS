//! No worker, socket, or disk. Exercise the trusted input and copy rules.
use super::{
    connector::{Event, Frame},
    display::{Change, KEYBOARD, POINTER, TOUCH},
    font::Cache,
    nearby,
    sha256::sha256,
    share::{Error, Feedback, Page, Review, Scene},
    ui::{Preferences, Theme},
    workspace::{EXTERNAL, PANEL},
};
const DATA: &[u8] = b"North pier walk";
fn input(review: &mut Review, event: Event<'_>, now: u64) -> Feedback {
    review
        .frame(
            Frame {
                epoch: review.epoch(),
                event,
            },
            now,
        )
        .unwrap()
}
fn choose(review: &mut Review, yes: bool, t: u64) {
    let g = review.scene().layout().unwrap();
    let (x, y) = if yes { g.positive } else { g.negative }.center();
    let d = review.scene().display;
    let (x, y) = (d.to_pixels(x as u16), d.to_pixels(y as u16));
    assert_eq!(
        input(
            review,
            if d.id == PANEL.id {
                Event::Touch(x, y)
            } else {
                Event::Click(x, y)
            },
            t
        ),
        Feedback::Answer(yes)
    );
}
fn listening() -> Review {
    let mut r = Review::new(Preferences::STANDARD, None, 80).unwrap();
    choose(&mut r, true, 81);
    assert_eq!(r.activate(None, 82), Ok(6082));
    r
}
fn proposed() -> Review {
    let mut r = listening();
    r.offer(DATA.len() as u32, sha256(DATA).unwrap(), 1250, 100)
        .unwrap();
    r
}
fn consented() -> Review {
    let mut r = proposed();
    choose(&mut r, true, 102);
    r
}
#[test]
fn session_and_snapshot_bound_one_shot_grant() {
    for data in [
        None,
        Some(&b"North Pier walk"[..]),
        Some(&DATA[1..]),
        Some(DATA),
    ] {
        let mut r = Review::new(Preferences::STANDARD, Some(DATA), 1).unwrap();
        assert_eq!(r.scene().page, Page::Share(15));
        choose(&mut r, true, 10);
        let grant = r.activate(data, 10);
        assert_eq!(grant.is_ok(), data == Some(DATA));
        assert!(r.activate(Some(DATA), 11).is_err());
    }
    assert!(Review::new(Preferences::STANDARD, Some(&[]), 1).is_err());
    assert!(Review::new(Preferences::STANDARD, Some(&[0; 16385]), 1).is_err());
    assert!(listening().start_copy(DATA, 1200, 100).is_err());
    assert!(proposed().start_copy(DATA, 1200, 100).is_err());
    assert!(consented().complete().is_err());
    let mut r = consented();
    assert!(
        r.offer(DATA.len() as u32, sha256(DATA).unwrap(), 1250, 110)
            .is_err()
    );
    assert!(r.start_copy(DATA, 1200, 100).is_err());
    for i in 0..DATA.len() {
        let mut value = DATA.to_vec();
        value[i] ^= 1;
        let mut r = consented();
        assert_eq!(r.start_copy(&value, 1200, 105), Err(Error::Binding));
        assert!(r.start_copy(DATA, 1200, 106).is_err());
    }
    let mut r = consented();
    r.start_copy(DATA, 1200, 105).unwrap();
    r.committed(160).unwrap();
    r.complete().unwrap();
    assert!(r.start_copy(DATA, 1200, 200).is_err());
}
#[test]
fn silence_sequences_and_dock_cancel_prior_focus() {
    let mut receiver = proposed();
    let earlier = Frame {
        epoch: 1,
        event: Event::Touch(222, 395),
    };
    assert_eq!(receiver.frame(earlier, 101), Ok(Feedback::Stale));
    assert_eq!(
        input(
            &mut receiver,
            Event::Change(Change::Dock(EXTERNAL, KEYBOARD | POINTER)),
            102
        ),
        Feedback::Draw
    );
    input(&mut receiver, Event::Key(3), 105);
    assert!(receiver.scene().primary);
    input(&mut receiver, Event::Scale(125), 106);
    assert!(!receiver.scene().primary);
    input(&mut receiver, Event::Key(4), 107);
    input(&mut receiver, Event::Change(Change::Undock(2, TOUCH)), 108);
    assert!(!receiver.scene().primary);
    assert_eq!(receiver.frame(earlier, 108), Ok(Feedback::Stale));
    choose(&mut receiver, false, 109);
    receiver.cancellation().unwrap();
    assert_eq!(receiver.scene().page, Page::Declined);
    assert!(receiver.start_copy(DATA, 1200, 110).is_err());
    let mut r = proposed();
    for _ in 0..23 {
        assert_eq!(r.frame(earlier, 105), Ok(Feedback::Stale));
    }
    assert_eq!(r.frame(earlier, 105), Err(Error::Denied));
    for event in [
        Event::Key(1),
        Event::Touch(321, 158),
        Event::Click(225, 387),
        Event::Text(1, "Yes"),
    ] {
        let mut r = proposed();
        assert!(
            r.frame(
                Frame {
                    epoch: r.epoch(),
                    event
                },
                102
            )
            .is_err()
        );
        assert!(r.start_copy(DATA, 1200, 104).is_err());
    }
    let mut r = proposed();
    input(
        &mut r,
        Event::Change(Change::Dock(EXTERNAL, KEYBOARD | POINTER)),
        110,
    );
    assert_eq!(input(&mut r, Event::Key(1), 112), Feedback::Answer(false));
}
#[test]
fn cancellation_and_clock_boundaries() {
    let mut r = Review::new(Preferences::STANDARD, Some(DATA), 1).unwrap();
    choose(&mut r, false, 5);
    assert_eq!(r.scene().page, Page::Offline);
    assert!(r.activate(Some(DATA), 6).is_err());
    for t in [99, 700, u64::MAX] {
        let mut r = proposed();
        assert_eq!(
            r.frame(
                Frame {
                    epoch: r.epoch(),
                    event: Event::Touch(221, 391)
                },
                t
            ),
            Err(Error::Clock)
        );
    }
    for n in [0, 16385, u32::MAX] {
        let mut r = listening();
        assert!(r.offer(n, [0; 32], 640, 110).is_err());
    }
    for (until, t) in [(1200, 101), (1200, 1200), (6083, 111), (5000, 1802)] {
        let mut r = consented();
        assert_eq!(r.start_copy(DATA, until, t), Err(Error::Clock));
    }
    let mut r = consented();
    r.start_copy(DATA, 111, 106).unwrap();
    assert_eq!(r.committed(111), Err(Error::Clock));
    r.failed(true);
    assert_eq!(r.scene().page, Page::CheckJournal);
    let mut r = consented();
    r.start_copy(DATA, 111, 106).unwrap();
    r.committed(110).unwrap();
    r.failed(true);
    assert_eq!(r.scene().page, Page::SavedHere);
}

#[test]
fn exact_buttons_on_each_display_and_scale() {
    for wide in [false, true] {
        for scale in [100, 110, 125] {
            for yes in [false, true] {
                let mut r = proposed();
                if wide {
                    input(
                        &mut r,
                        Event::Change(Change::Dock(EXTERNAL, KEYBOARD | POINTER)),
                        110,
                    );
                }
                input(&mut r, Event::Scale(scale), 111);
                let g = r.scene().layout().unwrap();
                assert!(g.positive.h >= 44 && g.negative.h >= 44);
                assert!(g.negative.clip(g.positive).empty());
                assert_eq!(g.positive.clip(g.panel), g.positive);
                assert_eq!(g.negative.clip(g.panel), g.negative);
                choose(&mut r, yes, 112);
                if yes {
                    r.start_copy(DATA, 1200, 115).unwrap();
                } else {
                    r.cancellation().unwrap();
                }
            }
        }
    }
}
#[test]
fn whole_prompt_is_renderable_in_every_theme() {
    let mut cache = Cache::new();
    let mut pixels = vec![u32::MAX; 640 * 480];
    for d in [PANEL, EXTERNAL] {
        let area = d.width as usize * d.height as usize;
        for scale in [100, 110, 125] {
            for large_text in [false, true] {
                for theme in [Theme::Paper, Theme::Ink, Theme::Contrast] {
                    for page in [
                        Page::Listen,
                        Page::Share(1),
                        Page::Current(16384),
                        Page::Review(16384),
                        Page::SavedHere,
                        Page::Connecting,
                        Page::Sending,
                        Page::Receiving,
                        Page::Waiting,
                        Page::Declined,
                        Page::Offline,
                        Page::Stopped,
                        Page::CheckPeer,
                        Page::CheckJournal,
                    ] {
                        let s = Scene {
                            display: super::display::Display { scale, ..d },
                            page,
                            prefs: Preferences {
                                theme,
                                large_text,
                                ..Preferences::STANDARD
                            },
                            primary: true,
                            pointer: None,
                        };
                        pixels[..area].fill(u32::MAX);
                        assert!(
                            nearby::render(s, &mut pixels[..area], &mut cache).is_some(),
                            "failed to render {s:?}"
                        );
                        assert!(!pixels[..area].contains(&u32::MAX), "{s:?}");
                        assert!(pixels[area..].iter().all(|&v| v == u32::MAX));
                    }
                }
            }
        }
    }
}

#[test]
fn interruption_uses_last_possible_effect() {
    for data in [None, Some(DATA)] {
        let mut r = Review::new(Preferences::STANDARD, data, 1).unwrap();
        let expired = Frame {
            epoch: 1,
            event: Event::Touch(231, 391),
        };
        assert_eq!(r.frame(expired, 601), Err(Error::Clock));
        r.interrupted(false, false);
        assert_eq!(r.scene().page, Page::Offline);
        assert!(r.activate(data, 602).is_err());
        let mut r = Review::new(Preferences::STANDARD, data, 1).unwrap();
        choose(&mut r, true, 2);
        r.interrupted(false, false);
        assert_eq!(r.scene().page, Page::Offline);
        assert!(r.activate(data, 3).is_err());
    }
    let mut r = proposed();
    r.interrupted(true, false);
    assert_eq!(r.scene().page, Page::Stopped);
    assert!(r.start_copy(DATA, 1200, 104).is_err());
    let mut r = Review::new(Preferences::STANDARD, Some(DATA), 1).unwrap();
    choose(&mut r, true, 2);
    r.activate(Some(DATA), 3).unwrap();
    r.interrupted(true, true);
    assert_eq!(r.scene().page, Page::CheckPeer);
    let mut r = consented();
    r.start_copy(DATA, 1200, 105).unwrap();
    r.interrupted(true, false);
    assert_eq!(r.scene().page, Page::CheckJournal);
    let mut r = consented();
    r.start_copy(DATA, 1200, 105).unwrap();
    r.committed(106).unwrap();
    r.interrupted(true, true);
    assert_eq!(r.scene().page, Page::SavedHere);
}

#[test]
fn matching_digest_cannot_authorize_unsafe_document_text() {
    for data in [b"tab\t" as &[u8], b"\xff", "isolate\u{2068}".as_bytes()] {
        assert!(Review::new(Preferences::STANDARD, Some(data), 80).is_err());
        let mut r = listening();
        r.offer(data.len() as u32, sha256(data).unwrap(), 1250, 100)
            .unwrap();
        choose(&mut r, true, 102);
        assert_eq!(r.start_copy(data, 1200, 105), Err(Error::Malformed));
        assert!(r.committed(110).is_err());
    }
}
