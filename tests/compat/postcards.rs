//! Independent expectation for the fixed serial journey. Check every
//! accepted frame including ones beyond the readable serial preview.
use super::{Front, Page};
use crate::{
    catalog::Store,
    contract::{protocol::Channel, view::Role},
    drawer::Profile,
};

pub(super) fn check<S: Store, C: Channel>(
    ui: &mut Front<'_, '_, S, C>,
    pass: u16,
    step: u64,
    mark: char,
    first: &str,
    second: &str,
) {
    assert_eq!(ui.profile(), Some(Profile::Personal));
    if ui.page() != Page::Application {
        if ui.page() == Page::Library {
            assert!(ui.drawer().unwrap().all_apps);
        }
        return;
    }
    if mark == '-' {
        assert_eq!((pass, step), (1, 18));
        assert!(ui.portal.picture().is_err());
        return;
    }
    let context = format!("boot {pass}, step {step}, {mark}");
    let home = format!("Old harbour {first}");
    let replacement = format!("Café {first}");
    let saved = format!("{replacement} at dawn");
    let denied = pass == 2 && (11..=16).contains(&step);
    let child = matches!((pass,step),(1,13|14|16..=19|519..=521)|(2,4|5|23..=26));
    let busy = child && matches!(mark, 'Q' | 'l');
    assert_eq!(ui.access().bits(), if denied { 1 } else { 3 }, "{context}");
    let wide = ui.workspace.seat.active().width == 640;
    let w = ui.window().unwrap();
    let v = ui.portal.picture().unwrap();
    let n = v.controls.nodes();
    let t = v.stats.timeline.unwrap();
    let text = n[2].text.as_str();
    let want = match (pass, step) {
        (1, 3) | (2, 11) => String::new(),
        (1, 4) => "Old ".into(),
        (1, 5) => "Old harbour ".into(),
        (1, 6..=13 | 15 | 16) => home,
        (1, 14) => format!("{home}cancel"),
        (1, 17..=22 | 26..=29) => format!("{home} café"),
        (1, 30..=61) => "harbour ".repeat((step - 29) as usize),
        (1, 62..=256) => "harbour ".repeat(32),
        (1, 257..=512) => {
            let mut line = "harbour ".repeat(32);
            line.insert_str(194, first);
            line
        }
        (1, 513) => "Café ".into(),
        (1, 514..=516 | 518..=520) => replacement,
        (1, 521..=524) | (2, 3 | 4 | 6 | 22..=24) => saved,
        (2, 5) => format!("{saved}cancel"),
        (2, 12..=16) => second.to_owned(),
        (2, 25) => format!("{saved} / "),
        (2, 26..=29 | 32) => format!("{saved} / {second}"),
        _ => panic!("unexpected {context}"),
    };
    assert_eq!(text, want, "{context}");
    assert_eq!(n[2].role, Role::Edit);
    assert_eq!(
        n[1].text.as_str(),
        match (wide, child) {
            (false, false) => "A note from home",
            (false, true) => "Your postcard",
            (true, false) => "Postcard studio",
            (true, true) => "Preview postcard",
        },
        "{context}"
    );
    assert_eq!(n.iter().any(|v| v.role == Role::Busy), busy, "{context}");
    assert_eq!(t.pending, child.then_some(37), "{context}");
    assert_eq!(
        t.delivered,
        match (pass, step) {
            (1, 15) | (2, 6) => Some((37, 0)),
            (1, 20 | 522) | (2, 27) => Some((37, -1)),
            _ => None,
        },
        "{context}"
    );
    assert_eq!(
        w.unsaved,
        matches!((pass,step),(1,4..=20|30..=514|521|522)|(2,5|12..=16|25..=27)),
        "{context}"
    );
    if matches!(
        (pass, step),
        (1, 21 | 22 | 515 | 516 | 523 | 524) | (2, 28 | 29)
    ) {
        assert_eq!(n[5].text.as_str(), "Saved on this device", "{context}");
    }
    if pass == 1 {
        let wanted = match step {
            10 | 11 | 29 | 512 => Some((0, want.len())),
            62..=256 => Some(((step - 62) as usize, (step - 62) as usize)),
            257 => Some((202, 202)),
            258..=511 => Some((264, (522 - step) as usize)),
            _ => None,
        };
        if let Some((a, b)) = wanted {
            let sel = w.selection.unwrap();
            assert_eq!(sel.field, n[2].id);
            assert_eq!((sel.span.anchor, sel.span.caret), (a, b), "{context}");
        }
    }
}
