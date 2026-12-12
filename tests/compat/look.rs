//! Independently check each step of the two-boot location journey.
//! No status, selection or grant can survive a fresh invocation.
use super::{Front, Page};
use crate::{
    catalog::Store,
    contract::{
        Rights,
        bridge::{Bridge, Route},
        protocol::Channel,
        view::Phase,
    },
    drawer::Profile,
};

pub(super) fn check<S: Store, C: Channel>(
    ui: &mut Front<'_, '_, S, C>,
    pass: u16,
    step: u64,
    mark: char,
    accuracy: u32,
) {
    let context = format!("boot {pass}, input {step}, {mark}");
    assert_eq!(ui.profile(), Some(Profile::Personal));
    assert_eq!(ui.workspace.docs().count(), 5);
    assert!(!ui.workspace.dirty());
    match ui.page() {
        Page::Sheet(r) => {
            assert!(!r.update);
            assert_eq!(r.rights, Rights::VIEW);
        }
        Page::Library => assert_eq!(mark, '.'),
        Page::Location | Page::Application => {
            let c = ui.portal.selected().unwrap();
            assert_eq!(c.release.name.as_str(), "org.example.lookout");
            assert_eq!(c.release.version, 1);
            let direct = matches!((pass, step), (1, 31..=37) | (2, 4..=12));
            assert_eq!(
                c.route,
                if direct {
                    Route::Direct
                } else {
                    Route::Adapted
                }
            );
            let gate = ui.portal.catalog();
            let id = gate.invocation().unwrap();
            assert_eq!(gate.consented(id), Ok(Rights::VIEW));
            assert!(gate.check(id, Rights::COARSE).is_err());
            assert!(gate.check(id, Rights::PRECISE).is_err());
            if mark == '@' {
                assert_eq!(ui.portal.phase(), Phase::Paused);
                assert!(ui.portal.picture().is_err());
                let expected = match (pass, step) {
                    (1, 10 | 11 | 33) | (2, 17) => [1, 0],
                    (1, 14 | 16 | 36) | (2, 6) => [2, 0],
                    (1, 19) => [0, 1],
                    (1, 20) => [0, 2],
                    (1, 21 | 22) => [2, 2],
                    (1, 23) => [2, 3],
                    (1, 24) => [2, 4],
                    _ => [0, 0],
                };
                assert_eq!(ui.location_status().unwrap(), expected, "{context}");
            } else {
                assert_eq!(ui.portal.phase(), Phase::Foreground);
                let fine = format!("Precise · {accuracy} m");
                let expected = match (pass, step) {
                    (1, 3 | 31) | (2, 4 | 15) => "No fix requested",
                    (1, 6) => "Location declined",
                    (1, 8) | (2, 11 | 12) => "Request cancelled",
                    (1, 12 | 34) => "Area · 16000 m",
                    (1, 25..=27 | 37) => &fine,
                    (2, 7..=9 | 18) => "No recent fix",
                    _ => panic!("Unexpected result {context}"),
                };
                let s = &ui.portal.picture().unwrap().controls;
                assert_eq!(s.nodes()[2].text.as_str(), expected, "{context}");
            }
        }
        _ => panic!("Unexpected page {context}"),
    }
}
