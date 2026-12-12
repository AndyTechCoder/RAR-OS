//! Independent expected effects of the launcher's fixed gestures.
//! Compare the real application outputs with arithmetic and hand-written
//! callback traces. Pixel agreement on its own cannot establish correctness.
use super::{Front, Page, State};
use crate::{
    catalog::Store,
    contract::{protocol::Channel, view::Role},
    drawer::Profile,
};

fn history(code: &[u64]) -> u64 {
    code.iter().fold(0, |bits, x| (bits << 5) | x)
}
fn expected(text: &str, seed: u32) -> String {
    let value = text.bytes().fold(seed, |current, byte| {
        (current ^ u32::from(byte)).wrapping_mul(16_777_619)
    });
    format!("Text to check\n{value:08X}  {:03} bytes\n", text.len())
}
pub(super) fn check<S: Store, C: Channel>(
    ui: &mut Front<'_, '_, S, C>,
    pass: u16,
    step: u16,
    mark: char,
    first: &str,
    second: &str,
) {
    assert_eq!(ui.profile(), Some(Profile::Personal));
    if ui.page() == Page::Library {
        assert!(ui.drawer().unwrap().all_apps);
        return;
    }
    if ui.page() != Page::Application {
        return;
    }
    if mark == '-' {
        assert_eq!((pass, step), (1, 31));
        assert!(ui.portal.picture().is_err());
        return;
    }
    let rights = ui.access().bits();
    let upgrade = ui.window().unwrap().upgrade;
    let nonce = if pass == 1 { first } else { second };
    let place = format!("Bay {first}");
    let context = format!("boot {pass} step {step} {mark}");
    if matches!(mark, 'S' | 's' | 'H' | 'h') {
        let after = matches!((pass,step),(1,9|16..=17|59..=60)|(2,40|50..=51));
        let old = matches!(mark, 'S' | 's');
        assert_eq!(rights, 1);
        assert_eq!(upgrade, old && matches!(step, 3 | 4 | 13 | 50), "{context}");
        match (pass, step) {
            (1, 5 | 6 | 14) => assert_eq!(ui.draft(), "r", "{context}"),
            (1, 7 | 8 | 15) => assert_eq!(ui.draft(), format!("r{nonce}"), "{context}"),
            _ if after => assert_eq!(ui.draft(), ""),
            _ => (),
        }
        let v = ui.portal.picture().unwrap();
        assert!(v.stderr().is_empty());
        assert_eq!(v.stats.timeline, None);
        if after {
            let text = if old {
                format!("r{nonce}")
            } else {
                format!("harbour at dawn by ferry route: {nonce}")
            };
            assert_eq!(text.len(), if old { 9 } else { 40 });
            let oracle = expected(&text, if old { 0x811c9dc5 } else { 0x12345678 });
            assert_eq!(v.state(), Some(State::Exit(0)), "{context}");
            assert_eq!(v.stdout(), oracle.as_bytes(), "{context}");
        } else {
            assert_eq!(v.state(), Some(State::Input), "{context}");
            assert_eq!(v.stdout(), b"Text to check\n");
        }
        return;
    }
    assert!(matches!(mark, 'W' | 'Y' | 'y' | 'Z' | 'v'));
    assert_eq!(
        rights,
        if pass == 2 && (18..=23).contains(&step) {
            1
        } else {
            3
        }
    );
    assert_eq!(
        upgrade,
        matches!((pass, step), (1, 20 | 37 | 38 | 41 | 46 | 47) | (2, 3)),
        "{context}"
    );
    assert_eq!(
        ui.window().unwrap().unsaved,
        matches!((pass,step),
        (1,21..=36|44..=45)|(2,8|11..=12|19..=21|23)),
        "{context}"
    );
    let v = ui.portal.picture().unwrap();
    let t = v.stats.timeline.unwrap();
    let n = v.controls.nodes();
    let child = matches!((pass,step),(1,24..=27|29..=34|42..=44)|(2,6..=8|10..=11|29));
    assert_eq!(t.pending, if child { Some(37) } else { None }, "{context}");
    assert_eq!(
        n[1].text.as_str(),
        if child {
            "Edit destination"
        } else {
            "Next stop"
        },
        "{context}"
    );
    assert_eq!(n[2].role, Role::Edit);
    let target = match (pass, step) {
        (1, 20) | (2, 18) => String::new(),
        (1, 21) => "Bay ".to_owned(),
        (1, 22..=25 | 28..=32) => place,
        (1, 26..=27) => format!("{place}o"),
        (1, 33..=43) => format!("{place} A"),
        (1, 44..=47) | (2, 3..=7 | 9..=10) => format!("{place} A2"),
        (2, 8) => format!("{place} A2cancel"),
        (2, 11..=13 | 28..=30) => format!("{place} A2 B"),
        (2, 19..=21 | 23) => second.to_owned(),
        _ => panic!("unexpected {context}"),
    };
    assert_eq!(n[2].text.as_str(), target, "{context}");
    let response = match (pass, step) {
        (1, 28) | (2, 9 | 30) => Some(0),
        // A blocked update does not dispatch a new callback.
        (1, 35 | 36 | 45) | (2, 12) => Some(-1),
        _ => None,
    };
    assert_eq!(
        t.delivered,
        response.map(|result| (37, result)),
        "{context}"
    );
    if let Some(result) = response {
        let order = if result == 0 {
            history(&[24, 20, 7, 2, 9, 3, 21, 22])
        } else {
            history(&[20, 7, 2, 9, 3, 21, 22])
        };
        assert_eq!(t.callbacks, order, "{context}");
        assert_eq!(v.controls.focus, n[3].id);
    }
    assert_eq!(
        t.returns,
        match (pass, step) {
            (1, 28..=34 | 45..=47) | (2, 9..=11 | 30) => 1,
            (1, 35..=38) | (2, 12..=13) => 2,
            _ => 0,
        },
        "{context}"
    );
    if child {
        assert_eq!(v.controls.focus, n[2].id);
        let progress = n.iter().find(|c| c.role == Role::Progress);
        assert_eq!(
            progress.map(|c| c.value),
            if pass == 2 { Some(75) } else { None }
        );
        let button = n.iter().find(|c| c.role == Role::Button).unwrap();
        assert_eq!(
            button.text.as_str(),
            if mark == 'W' {
                "Use this stop"
            } else {
                "Confirm stop"
            }
        );
    } else {
        let status = match (pass, step) {
            (1, 28) | (2, 9 | 30) => "Kept your draft",
            (1, 35..=36) => "Stop updated",
            (1, 45) | (2, 12) => "Stop confirmed",
            (1, 37..=38 | 46..=47) | (2, 13) => "Trip saved",
            (2, 20..=21 | 23) => "Storage is off",
            _ => "Private to this app",
        };
        assert_eq!(n[5].text.as_str(), status, "{context}");
    }
}
