//! Independent interpretation of the controller's physical actions.
//! The host never consumes guest events, timing, pixels or device words.
use super::{
    connector::{Event, Frame},
    desktop::Desktop,
    display::{Change, KEYBOARD, POINTER, Point, TOUCH},
    font::Cache,
    input::{self, Dispatch},
    layout::Scene,
    render,
    report::*,
    session::{capture, hex},
    tree::Tree,
    ui::Action,
    workspace::{EXTERNAL, Focus, Workspace},
};

fn apply(w: &mut Workspace<'_>, event: Event<'_>, now: u64) -> Dispatch {
    input::frame(
        w,
        Frame {
            epoch: w.seat.epoch(),
            event,
        },
        now,
    )
    .unwrap()
}

fn report(i: usize, token: &str, words: &[&str], left: &mut bool) -> Report {
    match words {
        [kind @ ("make" | "break"), name] => {
            let code = if (18..34).contains(&i) {
                token.as_bytes()[(i - 18) / 2]
            } else {
                match *name {
                    "shift" => SHIFT,
                    "shift_r" => SHIFT_R,
                    "spc" => b' ',
                    "backspace" => BACKSPACE,
                    "left" => LEFT,
                    "right" => RIGHT,
                    "tab" => TAB,
                    "esc" => ESC,
                    s if s.len() == 1 => s.as_bytes()[0],
                    _ => panic!("unknown key"),
                }
            };
            Report::Key {
                code,
                down: *kind == "make",
            }
        }
        ["move", axis, n] => {
            let delta = n.parse::<i16>().unwrap();
            assert!((1..=32).contains(&delta.unsigned_abs()));
            let (dx, dy) = match *axis {
                "x" => (delta, 0),
                "y" => (0, delta),
                _ => panic!("axis"),
            };
            Report::Pointer {
                dx,
                dy,
                left: *left,
            }
        }
        [action @ ("press" | "release")] => {
            *left = *action == "press";
            Report::Pointer {
                dx: 0,
                dy: 0,
                left: *left,
            }
        }
        _ => panic!("invalid command"),
    }
}

// Even the unobserved frames between QMP snapshots must match a clean paint.
fn paint(w: &Workspace<'_>, buffer: &mut [u32], d: Dispatch, i: usize, cache: &mut Cache) {
    let full = Scene::new(w).g.screen;
    let mut render = |area| assert!(render::physical(w, buffer, cache, area));
    match d {
        Dispatch::Mode | Dispatch::Save => render(full),
        Dispatch::Redraw(r) => render(r),
        Dispatch::Edit(regions) => {
            for r in regions {
                if !r.empty() {
                    render(r);
                }
            }
        }
        Dispatch::Ignored => (),
        _ => panic!("unexpected dispatch"),
    }
    let mut reference = vec![0; buffer.len()];
    assert!(super::render::physical(
        w,
        &mut reference,
        &mut Cache::new(),
        full
    ));
    if let Some(n) = buffer.iter().zip(&reference).position(|(x, y)| x != y) {
        panic!("after step {i}, {d:?} differed at {},{}", n % 640, n / 640);
    }
}

#[test]
fn keyboard_and_mouse_replay() {
    let jobs = std::env::var("RAR_SEAT_REPLAY").unwrap_or_else(|_| "feedc0de".into());
    assert!((1..=8).contains(&jobs.split(',').count()));
    for nonce in jobs.split(',') {
        assert_eq!(nonce.len(), 8);
        assert!(
            nonce
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        );
        println!("DESKTOP {nonce}");
        journey(nonce);
    }
}

fn journey(nonce: &str) {
    let digest = hex(format!("RAR seat {nonce}").as_bytes());
    let token = &digest[..8];
    let typed = format!("Route  Desk Rar 7 {token}");
    let mut snapshot = Vec::new();
    let mut saves = 0;
    let mut persist = |t: &Tree<'_>| {
        snapshot = t.snapshot().to_vec();
        saves += 1;
        Ok(())
    };
    let (mut docs, mut scratch) = ([0; 32 * 1024], [0; 16 * 1024]);
    let mut w = Workspace::sample(
        u64::from_str_radix(nonce, 16).unwrap(),
        &mut docs,
        &mut scratch,
    )
    .unwrap();
    w.save(&mut persist).unwrap();
    apply(&mut w, Event::Touch(277, 208), 1);
    apply(&mut w, Event::Text(TOUCH, "Desk "), 2);
    assert_eq!(w.note.text().lines().nth(1), Some("Route  Desk "));
    capture(&w, 0);
    let state = w.continuity();
    let mut pixels = vec![0u32; 640 * 480];
    let mut cache = Cache::new();
    let initial = apply(
        &mut w,
        Event::Change(Change::Dock(EXTERNAL, KEYBOARD | POINTER)),
        3,
    );
    assert_eq!(state, w.continuity());
    paint(&w, &mut pixels, initial, 0, &mut cache);
    let mut d = Desktop::bind(&w).unwrap();
    let mut left = false;
    let mut next = 1;
    let mut reports = 0;
    let mut painted = 0;
    for (i, line) in include_str!("seat.txt").lines().enumerate() {
        let (name, rest) = line.split_once(' ').unwrap();
        if name != "-" {
            match name {
                "docked" => assert_eq!(w.seat.active(), EXTERNAL),
                "typed" => assert_eq!(w.note.text().lines().nth(1), Some(typed.as_str())),
                "selected" => assert_eq!(w.note.position().selection().len(), 1),
                "focus" => assert!(matches!(w.focus, Focus::Control(_))),
                "target" => {
                    assert_eq!(w.cursor, Some(Point { x: 584, y: 64 }));
                    assert_eq!(Scene::new(&w).hit(584, 64), Some(Action::Save));
                }
                "cancelled" => assert!(w.dirty()),
                "saved" => assert!(!w.dirty()),
                "held" => {
                    assert!(left && w.dirty() && w.captured[10].is_some());
                    assert_eq!(d.pending(&w, i as u64 + 4), Some(Action::Save));
                    assert_eq!(Scene::new(&w).hit(584, 64), Some(Action::Save));
                }
                _ => panic!("unknown observation"),
            }
            capture(&w, next);
            next += 1;
        }
        if rest == "stop" {
            assert_eq!(i, 72);
            break;
        }
        let words: Vec<_> = rest.split_whitespace().collect();
        let r = report(i, token, &words, &mut left);
        let change = d.submit(&mut w, r.pack().unwrap(), i as u64 + 4).unwrap();
        assert_eq!(change == Dispatch::Save, i == 66);
        if change == Dispatch::Save {
            w.save(&mut persist).unwrap();
        }
        paint(&w, &mut pixels, change, i, &mut cache);
        reports += 1;
        painted += usize::from(change != Dispatch::Ignored);
    }
    assert_eq!((reports, next), (72, 9));
    let state = w.continuity();
    d.retire(&mut w);
    assert_eq!(
        apply(&mut w, Event::Change(Change::Undock(2, TOUCH)), 100),
        Dispatch::Mode
    );
    assert_eq!(w.continuity(), state);
    assert_eq!(w.cursor, None);
    capture(&w, 9);
    apply(&mut w, Event::Text(TOUCH, " ·"), 101);
    assert_eq!(w.note.text().lines().nth(1).unwrap(), format!("{typed}! ·"));
    assert!(w.autosave(176, &mut persist).unwrap());
    assert_eq!(saves, 3);
    capture(&w, 10);
    assert_eq!(w.docs().snapshot(), snapshot);
    println!("SNAPSHOT {}", hex(&snapshot));

    let mut other = [0; 16 * 1024];
    let size = snapshot.len();
    let tree = Tree::open(&mut snapshot, size).unwrap();
    let id = tree.resolve(0, "Journal/Coast path").unwrap();
    let mut reader = Workspace::new(1, tree, &mut other, id, true).unwrap();
    reader.gallery = id;
    reader.note.scroll(1);
    assert_eq!(reader.note.text(), w.note.text());
    assert_eq!(reader.note.version(), 3);
    capture(&reader, 11);
    println!("PAINTED {painted}");
}
