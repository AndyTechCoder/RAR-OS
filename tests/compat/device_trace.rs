//! Replay the public synthetic input schedule as position reports. The
//! board consumes only the real device transports. Compute expected text,
//! revisions and content independently of the renderer and of the guest.
use super::{Change, Front, Item, Page, State, Trace, digest, hex};
use crate::{
    catalog::Store,
    contract::{Rights, bridge::Route, protocol::Channel},
    launch::AppSeat,
    services::report::*,
};

#[derive(Default)]
pub(super) struct Reader {
    seat: Option<AppSeat>,
    left: bool,
    count: usize,
    events: usize,
}

fn challenge(token: &str) -> String {
    hex(digest(&[b"RAR input ", token.as_bytes()]))[..8].to_owned()
}
fn key(name: &str, code: &str, fixture: &str) -> u8 {
    match name {
        "ctrl" => CTRL,
        "shift" => SHIFT,
        "ret" => ENTER,
        "esc" => ESC,
        "spc" => b' ',
        "left" => LEFT,
        "right" => RIGHT,
        "delete" => DELETE,
        _ => {
            if let Some((index, expected)) = name.split_once('@') {
                let i = index.parse::<usize>().unwrap();
                assert_eq!(expected, &fixture[i..i + 1]);
                code.as_bytes()[i]
            } else {
                assert_eq!(name.len(), 1);
                name.as_bytes()[0]
            }
        }
    }
}

impl Reader {
    pub(super) fn raw<S: Store, C: Channel>(
        &mut self,
        ui: &mut Front<'_, '_, S, C>,
        packet: &str,
        now: u64,
        token: &str,
        pass: u16,
    ) -> Option<Change> {
        if self.seat.is_none() {
            self.seat = Some(AppSeat::bind(ui, now).unwrap());
        }
        let seat = self.seat.as_mut().unwrap();
        let (action, word) = packet.split_at(1);
        let report = match word {
            "press" | "release" => {
                let pressed = word == "press";
                assert_ne!(pressed, self.left);
                self.left = pressed;
                Report::Pointer {
                    dx: 0,
                    dy: 0,
                    left: self.left,
                }
            }
            w if w.starts_with(['+', '-']) => {
                let fixture = challenge(if pass == 1 { "feedc0de" } else { "decafbad" });
                Report::Key {
                    code: key(&w[1..], &challenge(token), &fixture),
                    down: w.starts_with('+'),
                }
            }
            w => {
                let n = w[1..].parse::<i16>().unwrap();
                assert!((1..=32).contains(&n.unsigned_abs()));
                let (dx, dy) = match &w[..1] {
                    "x" => (n, 0),
                    "y" => (0, n),
                    _ => panic!(),
                };
                Report::Pointer {
                    dx,
                    dy,
                    left: self.left,
                }
            }
        };
        self.count += 1;
        let result = seat.submit(ui, report.pack().unwrap(), now).unwrap();
        assert_eq!(
            result,
            (action == ":").then_some(Change::View),
            "boot {pass} physical input {} ({word})",
            self.count
        );
        self.events += usize::from(result.is_some());
        result
    }
    pub(super) fn retire<S: Store, C: Channel>(
        &mut self,
        ui: &mut Front<'_, '_, S, C>,
        trace: Trace,
        pass: u16,
    ) {
        let mut seat = self.seat.take().unwrap();
        seat.retire(ui);
        let expected = match (trace, pass) {
            (Trace::Keys, 1) => (53, 32, 2),
            (Trace::Keys, 2) => (81, 38, 0),
            (Trace::Type, 1) => (40, 19, 1),
            (Trace::Type, 2) => (48, 22, 1),
            _ => panic!(),
        };
        assert_eq!((self.count, self.events, seat.cancellations()), expected);
    }
}

pub(super) fn check<S: Store, C: Channel>(
    ui: &mut Front<'_, '_, S, C>,
    trace: Trace,
    pass: u16,
    step: u64,
    mark: char,
    tokens: [&str; 2],
) {
    let context = format!("pass {pass} action {step} ({mark})");
    match mark {
        '.' => {
            assert_eq!(ui.page(), Page::Library);
            return;
        }
        '?' => {
            assert!(matches!(ui.page(),Page::Sheet(r) if !r.update));
            return;
        }
        _ => (),
    }
    assert_eq!(ui.page(), Page::Application);
    assert_eq!(ui.access(), Rights::VIEW.with(Rights::DOCUMENT));
    let direct = mark.is_lowercase();
    let w = ui.window().unwrap();
    assert_eq!(
        w.route,
        if direct {
            Route::Direct
        } else {
            Route::Adapted
        }
    );
    assert!(ui.notice().is_none());
    let a = challenge(tokens[0]);
    let b = challenge(tokens[1]);
    let draft = ui.draft().to_owned();
    let pic = ui.portal.picture().unwrap();
    match trace {
        Trace::Keys => {
            assert_eq!(w.item, Item::Packing);
            assert_eq!(pic.state(), Some(State::Input));
            assert!(pic.stderr().is_empty());
            assert_eq!(pic.packing().is_none(), direct);
            let checked = pass == 2 || step >= 10;
            let renamed = pass == 2 || step >= 39;
            let third = pass == 2 && step >= 14;
            let new = pass == 2 && step >= 34;
            let version =
                1 + u64::from(checked) + u64::from(renamed) + u64::from(third) + u64::from(new);
            assert_eq!(pic.stats.revision, version, "{context}");
            let mut expected = "Packing\n".to_string();
            let bag = format!("Bag {b}");
            let tea = format!("Tea {a}");
            let names = [
                if new { &bag[..] } else { "Passport" },
                if renamed { &tea[..] } else { "Charger" },
                "Water",
            ];
            for (i, label) in names.into_iter().enumerate() {
                let on = [checked, false, third][i];
                if let Some(list) = pic.packing() {
                    assert_eq!(list.rows[i].checked, on);
                    assert_eq!(list.rows[i].label.as_str(), label);
                }
                expected.push_str(&format!(
                    "{} [{}] {label}{}\n",
                    i + 1,
                    if on { 'x' } else { ' ' },
                    " ".repeat(32 - label.len())
                ));
            }
            expected.push_str("toggle N  name N TEXT  show  quit\n> ");
            assert_eq!(pic.stdout(), expected.as_bytes(), "{context}");
            match (pass, step) {
                (1, 19) => assert_eq!(draft, "Charger"),
                (1, 32..=37) => {
                    assert_eq!(draft, tea);
                    assert_eq!(w.selection.unwrap().span.range(), tea.len() - 1..tea.len());
                }
                (2, 33) => assert_eq!(draft, format!("name 1 {bag}")),
                (2, 43..=45) => assert_eq!(draft, "show"),
                (1, 39) | (2, 46..) => assert!(draft.is_empty()),
                _ => (),
            }
        }
        Trace::Type => {
            assert_eq!(w.item, Item::Card);
            assert!(pic.state().is_none());
            let nodes = pic.controls.nodes();
            let revision = match (pass, step) {
                (1, ..18) => 1,
                (1, 18..26) => 2,
                (1, 26..) => 3,
                (2, ..20) => 3,
                (2, 20..29) => 4,
                (2, 29..) => 5,
                _ => panic!(),
            };
            assert_eq!(pic.stats.revision, revision, "{context}");
            let first = format!("Café {a}!");
            let value = match (pass, step) {
                (1, 2) => String::new(),
                (1, 3..=24) => format!("Café {}", &a[..step.saturating_sub(4).min(8) as usize]),
                (1, 25..) | (2, 3..=5) => first,
                (2, 6..=27) => format!("{first} {}", &b[..step.saturating_sub(6).min(8) as usize]),
                (2, 28..) => format!("{first} {}✓", &b[..7]),
                _ => panic!(),
            };
            assert_eq!(nodes[2].text.as_str(), value, "{context}");
            if matches!((pass, step), (1, 13) | (2, 15) | (2, 26..=27)) {
                assert_eq!(
                    w.selection.unwrap().span.range(),
                    value.len() - 1..value.len()
                );
            }
            if matches!((pass, step), (1, 18 | 26) | (2, 20 | 29)) {
                assert_eq!(nodes[1].text.as_str(), "Saved card");
            }
        }
        _ => panic!(),
    }
}
