//! Expected state after every presentation in each exercise. Compute the
//! two names from independent tokens and the revision from the user actions.
use super::{Front, Item, Page, State};
use crate::{
    appview::checklist::Control,
    catalog::Store,
    contract::{Rights, bridge::Route, protocol::Channel, view::Phase},
    drawer::Profile,
    services::keyboard::{Keys, Return},
};

pub(super) fn check<S: Store, C: Channel>(
    ui: &mut Front<'_, '_, S, C>,
    boot: u16,
    step: u64,
    mark: char,
    first: &str,
    second: &str,
) {
    let context = format!("boot {boot} action {step} ({mark})");
    assert_eq!(ui.profile(), Some(Profile::Personal));
    let name = format!("Café {first}");
    let boots = format!("Boots {second}");
    let draft = match (boot, step) {
        (1, 9) => "Charger",
        (1, 10) => "Café ",
        (1, 11..=21) => name.as_str(),
        (1, 23) => "Water",
        (1, 24) => "skip",
        (2, 11) => "toggle 9",
        (2, 13) => "toggle 3",
        (2, 15) => "name 1 ",
        (2, 16) => "name 1 Boots ",
        (2, 17) => &format!("name 1 {boots}"),
        (2, 19) => "quit",
        _ => "",
    };
    assert_eq!(ui.draft(), draft, "{context}");
    if matches!((boot, step), (1, 9..=11 | 21 | 23 | 24)) {
        assert_eq!(
            ui.keyboard(),
            Some((Keys::Letters, Return::Save)),
            "{context}"
        );
    } else {
        assert_eq!(ui.keyboard(), None, "{context}")
    }
    match mark {
        '.' => {
            assert!(ui.active().is_none());
            assert_eq!(ui.checklist_focus().control, None);
            return;
        }
        '?' | '^' => {
            let Page::Sheet(r) = ui.page() else {
                panic!("{context}")
            };
            let v2 = mark == '^' || boot == 2 || step >= 32;
            assert_eq!(
                r.start.item,
                if v2 {
                    Item::PackingUpdate
                } else {
                    Item::Packing
                },
                "{context}"
            );
            return;
        }
        '!' => {
            assert_eq!(ui.page(), Page::Discard);
            assert_eq!(ui.checklist_focus().editing, Some(1));
            return;
        }
        '-' => {
            assert_eq!(ui.portal.phase(), Phase::Paused);
            assert!(ui.portal.picture().is_err());
            return;
        }
        'I' | 'O' | 'o' => (),
        _ => panic!("{context}"),
    }
    let direct = mark == 'o';
    let denied = matches!((boot, step), (1, 4) | (2, 5));
    let done = boot == 2 && step == 20;
    assert_eq!(
        ui.access(),
        if denied {
            Rights::VIEW
        } else {
            Rights::VIEW.with(Rights::DOCUMENT)
        }
    );
    let w = ui.window().unwrap();
    assert_eq!(
        w.route,
        if direct {
            Route::Direct
        } else {
            Route::Adapted
        }
    );
    if boot == 1 && (13..=21).contains(&step) {
        assert_eq!(
            w.selection.unwrap().span.range(),
            name.len() - 1..name.len(),
            "{context}"
        );
        assert!(!w.upgrade && w.unsaved);
    }
    if boot == 2 && step == 26 {
        assert_eq!(ui.checklist_focus().control, Some(Control::Check(0)));
    }
    let picture = ui.portal.picture().unwrap();
    let revision = match (boot, step) {
        (1, 0..=7) => 1,
        (1, 8..=21) => 2,
        (1, 22..=26) => 3,
        (1, 27) => 4,
        (1, _) | (2, 0..=13) => 5,
        (2, 14..=17) => 6,
        (2, 18..=26) => 7,
        (2, _) => 8,
        _ => unreachable!(),
    };
    assert_eq!(picture.stats.revision, revision, "{context}");
    if denied || done {
        assert_eq!(
            picture.state(),
            Some(State::Exit(if denied { 3 } else { 0 }))
        );
        assert!(picture.packing().is_none() && picture.stdout().is_empty());
        assert_eq!(
            picture.stderr(),
            if denied {
                &b"Cannot read list\n"[..]
            } else {
                &[]
            }
        );
        return;
    }
    assert_eq!(picture.state(), Some(State::Input));
    let mask = match revision {
        1 => 0,
        2..=4 => 1,
        5 => 3,
        6 | 7 => 7,
        _ => 6,
    };
    let rows = [
        if revision >= 7 {
            boots.as_str()
        } else {
            "Passport"
        },
        if revision >= 3 {
            name.as_str()
        } else {
            "Charger"
        },
        "Water",
    ];
    let mut expected = String::from("Packing\n");
    assert_eq!(picture.packing().is_none(), direct);
    for (i, text) in rows.into_iter().enumerate() {
        let on = mask & (1 << i) != 0;
        expected.push_str(&format!(
            "{} [{}] {text}{}\n",
            i + 1,
            if on { 'x' } else { ' ' },
            " ".repeat(32 - text.len())
        ));
        if let Some(list) = picture.packing() {
            assert_eq!(list.rows[i].label.as_str(), text, "{context}");
            assert_eq!(list.rows[i].checked, on, "{context}");
        }
    }
    expected.push_str("toggle N  name N TEXT  show  quit\n> ");
    assert_eq!(picture.stdout(), expected.as_bytes(), "{context}");
    let warning = matches!((boot, step), (2, 12 | 13));
    assert_eq!(
        picture.stderr(),
        if warning {
            &b"Invalid command\n"[..]
        } else {
            &[]
        },
        "{context}"
    );
}
