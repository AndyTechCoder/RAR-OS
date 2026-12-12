//! Expectations for the two-boot handoff. Read both trees independently.
//! A matching picture cannot substitute for delivery of the correct bytes.
use super::{Front, Page};
use crate::{
    catalog::Store,
    contract::{
        bridge::Route,
        protocol::Channel,
        view::{Phase, Role},
    },
    drawer::Profile,
    services::{tree::ROOT, ui::App},
};

pub(super) fn check<S: Store, C: Channel>(
    ui: &mut Front<'_, '_, S, C>,
    pass: u16,
    step: u64,
    mark: char,
    first: &str,
    second: &str,
) {
    let context = format!("boot {pass}, input {step}, {mark}");
    assert_eq!(ui.profile(), Some(Profile::Personal));
    let note = format!("Café {first}");
    let copy = format!("{note} + {second}");
    let shared = if pass == 1 { &note } else { &copy };
    let docs = ui.workspace.docs();
    let old = docs.find(ROOT, "Shared card");
    let new = docs.find(ROOT, "Shared card 2");
    assert_eq!(old.is_ok(), pass == 2 || step >= 23, "{context}");
    assert_eq!(new.is_ok(), pass == 2 && step >= 16, "{context}");
    if let Ok(id) = old {
        assert_eq!(docs.get(id).unwrap().data, note.as_bytes());
    }
    if let Ok(id) = new {
        assert_eq!(docs.get(id).unwrap().data, copy.as_bytes());
    }
    assert_eq!(
        docs.count(),
        5 + usize::from(old.is_ok()) + usize::from(new.is_ok())
    );
    let coast = docs.resolve(ROOT, "Journal/Coast path").unwrap();
    assert!(
        docs.get(coast)
            .unwrap()
            .data
            .starts_with(b"Saturday morning\nRoute")
    );
    assert!(!ui.workspace.dirty());
    match ui.page() {
        Page::Send => {
            assert_eq!(ui.portal.phase(), Phase::Stopped);
            assert!(ui.portal.picture().is_err());
            let (stage, _, _, value) = ui.offer_status().unwrap();
            assert_eq!(stage, mark as u8);
            assert_eq!(value, shared.as_bytes());
        }
        Page::Application => {
            let selected = ui.portal.selected().unwrap();
            assert_eq!(selected.release.name.as_str(), "org.example.card");
            assert_eq!(selected.release.version, if mark == 'C' { 1 } else { 2 });
            assert_eq!(
                selected.route,
                if mark == 'k' {
                    Route::Direct
                } else {
                    Route::Adapted
                }
            );
            assert_eq!(ui.access().bits(), 3);
            let s = &ui.portal.picture().unwrap().controls;
            let value = match (pass, step) {
                (1, 2) => String::new(),
                (1, 3) => "Café ".into(),
                (1, _) | (2, 7..=9) => note.clone(),
                (2, 10) => format!("{note} + "),
                _ => copy.clone(),
            };
            assert_eq!(s.nodes()[2].text.as_str(), value, "{context}");
            assert_eq!(
                s.nodes()[2].role == Role::Edit,
                matches!((pass, step), (1, 2..=4 | 7) | (2, 7..=12)),
                "{context}"
            );
            if s.nodes()[2].role == Role::Label && mark != 'C' {
                assert_eq!(s.nodes()[4].text.as_str(), "Share card");
            }
        }
        Page::Native => {
            let opened = matches!((pass, step), (1, 29) | (2, 3 | 21));
            assert_eq!(
                ui.workspace.app(),
                if opened { App::Notes } else { App::Files },
                "{context}"
            );
            if opened {
                let expected = if step == 21 {
                    copy.as_str()
                } else {
                    note.as_str()
                };
                assert_eq!(ui.workspace.note.text(), expected, "{context}");
            }
        }
        Page::Sheet(r) => assert_eq!(r.update, mark == '^'),
        Page::Library => assert_eq!(mark, '.'),
        _ => panic!("Unexpected page {context}"),
    }
}
