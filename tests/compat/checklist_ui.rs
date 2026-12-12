//! Native geometry and input against the full authenticated optional service.
//! Display::step replays stale input both before and after the next paint and
//! compares damage and physical scanout against a fresh composition.
use super::*;
use crate::{
    appview::checklist::{self, Control, Focus},
    services::{
        keyboard::{Keys, Return},
        ui::Action::{Erase, Key, Keyboard, Submit},
    },
};

impl Display<'_, '_, '_> {
    fn pack_tap(&mut self, control: Control) {
        let w = self.client.window().unwrap();
        let r = checklist::area(w, control);
        let (x, y) = r.center();
        assert_eq!(self.client.checklist_focus().hit(w, x, y), Some(control));
        self.tap(r);
    }
    fn pack_read(&mut self, items: [&str; 3], checked: u8, direct: bool) -> u64 {
        assert_eq!(self.client.page(), Page::Application);
        let w = self.client.window().unwrap();
        assert_eq!(
            w.route,
            if direct {
                Route::Direct
            } else {
                Route::Adapted
            }
        );
        let pic = self.client.portal.picture().unwrap();
        assert_eq!(pic.state(), Some(State::Input));
        assert!(pic.stderr().is_empty());
        assert_eq!(pic.packing().is_none(), direct);
        let mut expected = String::from("Packing\n");
        for (i, label) in items.into_iter().enumerate() {
            let on = (1 << i) & checked != 0;
            if let Some(rows) = pic.packing() {
                let row = rows.rows[i];
                assert_eq!(row.label.as_str(), label);
                assert_eq!(row.checked, on);
            }
            expected.push_str(&format!(
                "{} [{}] {label}{}\n",
                i + 1,
                if on { 'x' } else { ' ' },
                " ".repeat(32 - label.len())
            ));
        }
        expected.push_str("toggle N  name N TEXT  show  quit\n> ");
        assert_eq!(pic.stdout(), expected.as_bytes());
        pic.stats.revision
    }
}
const BASE: [&str; 3] = ["Passport", "Charger", "Water"];

#[test]
fn one_checkbox_and_rename_publish_once_each_across_resize_update_and_route_changes() {
    for cpu in CPUS {
        interact(cpu, move |d| {
            d.pick(Target::Browse);
            d.begin(Item::Packing, false);
            let rev = d.pack_read(BASE, 0, false);
            let calls = d.client.portal.exchanges();
            // Ordinary text and a terminal-like draft must be inert.
            d.step(Event::Text(TOUCH, "toggle 3"));
            assert!(d.client.draft().is_empty());
            assert_eq!(d.client.portal.exchanges(), calls);
            d.pack_tap(Control::Check(0));
            assert_eq!(d.pack_read(BASE, 1, false), rev + 1);
            d.step(Event::Scale(125));
            let calls = d.client.portal.exchanges();
            d.pack_tap(Control::Rename(1));
            assert_eq!(d.client.keyboard(), Some((Keys::Letters, Return::Save)));
            assert_eq!(d.client.draft(), "Charger");
            assert_eq!(
                d.client.window().unwrap().selection.unwrap().span.range(),
                0..7
            );
            d.type_key(Key('x'));
            d.type_key(Erase);
            assert_eq!(d.client.draft(), "");
            assert!(!d.client.window().unwrap().upgrade);
            assert!(d.client.window().unwrap().unsaved);
            d.type_key(Submit);
            d.type_key(Key('a'));
            d.type_key(Keyboard);
            d.pack_tap(Control::Cancel);
            assert!(d.client.draft().is_empty());
            assert_eq!(d.client.portal.exchanges(), calls);
            assert_eq!(d.pack_read(BASE, 1, false), rev + 1);
            d.pack_tap(Control::Rename(1));
            d.step(Event::Text(TOUCH, "Café"));
            assert_eq!(d.client.draft(), "Café");
            d.tap(d.client.window().unwrap().back);
            assert_eq!(d.client.keyboard(), None);
            assert_eq!(d.client.portal.exchanges(), calls);
            d.step(Event::Change(Device::Dock(EXTERNAL, KEYBOARD | POINTER)));
            d.step(Event::Key(21));
            let span = d.client.window().unwrap().selection.unwrap().span;
            assert_eq!(span.range(), 3..5);
            d.step(Event::Scale(110));
            d.step(Event::Key(8));
            assert_eq!(d.client.page(), Page::Application);
            d.step(Event::Key(19));
            d.step(Event::Key(1));
            d.step(Event::Change(Device::Undock(2, TOUCH)));
            assert_eq!(d.client.window().unwrap().selection.unwrap().span, span);
            assert_eq!(d.client.draft(), "Café");
            d.tap(d.client.window().unwrap().library);
            assert_eq!(d.client.page(), Page::Discard);
            d.pick(Target::Cancel);
            d.pack_tap(Control::Field);
            assert_eq!(d.client.window().unwrap().selection.unwrap().span, span);
            d.type_key(Submit);
            assert_eq!(d.client.keyboard(), None);
            let renamed = ["Passport", "Café", "Water"];
            assert_eq!(d.pack_read(renamed, 1, false), rev + 2);
            d.tap(d.client.window().unwrap().badge());
            assert!(
                matches!(d.client.page(),Page::Sheet(r) if r.update && r.start.item==Item::PackingUpdate)
            );
            d.pick(Target::Cancel);
            d.tap(d.client.window().unwrap().badge());
            d.pick(Target::Confirm);
            assert_eq!(d.pack_read(renamed, 1, false), rev + 3);
            assert_eq!(d.client.active().unwrap().item, Item::PackingUpdate);
            assert_eq!(d.client.checklist_focus(), Focus::default());
            assert!(!d.client.window().unwrap().upgrade);
            d.close();
            d.pick(Target::Package(Item::Packing));
            d.pick(Target::Route);
            d.pick(Target::Confirm);
            assert_eq!(d.client.active().unwrap().item, Item::PackingUpdate);
            assert_eq!(d.pack_read(renamed, 1, true), rev + 3);
            d.open_entry();
            d.step(Event::Text(TOUCH, "toggle 3"));
            d.type_key(Submit);
            assert_eq!(d.pack_read(renamed, 5, true), rev + 4);
            d.close();
            d.pick(Target::Package(Item::Packing));
            d.pick(Target::Confirm);
            assert_eq!(d.client.active().unwrap().item, Item::PackingUpdate);
            assert_eq!(d.pack_read(renamed, 5, false), rev + 4);
            d.close();
        })
    }
}

#[test]
fn keyboard_navigation_never_infers_a_command_from_text_or_from_an_empty_editor() {
    for cpu in CPUS {
        interact(cpu, move |d| {
            d.step(Event::Change(Device::Dock(EXTERNAL, KEYBOARD | POINTER)));
            d.step(Event::Key(21));
            d.begin(Item::Packing, false);
            let rev = d.pack_read(BASE, 0, false);
            let n = d.client.portal.exchanges();
            for (key, target) in [
                (3, Control::Check(0)),
                (13, Control::Check(1)),
                (11, Control::Rename(1)),
                (12, Control::Rename(0)),
                (4, Control::Check(0)),
                (12, Control::Check(2)),
            ] {
                d.step(Event::Key(key));
                assert_eq!(d.client.checklist_focus().control, Some(target));
            }
            d.step(Event::Key(18));
            assert_eq!(d.client.portal.exchanges(), n);
            d.step(Event::Key(1));
            assert_eq!(d.pack_read(BASE, 4, false), rev + 1);
            d.step(Event::Key(3));
            let n = d.client.portal.exchanges();
            d.step(Event::Key(1));
            d.step(Event::Key(18));
            assert!(d.client.draft().is_empty());
            d.step(Event::Key(1));
            d.step(Event::Text(KEYBOARD, "  "));
            d.pack_tap(Control::Save);
            d.step(Event::Key(27));
            d.step(Event::Text(KEYBOARD, "123456789012345678901234567890é"));
            let full = d.client.draft().to_owned();
            assert_eq!(full.len(), 32);
            d.step(Event::Text(KEYBOARD, "x"));
            assert_eq!(d.client.draft(), full);
            d.step(Event::Key(27));
            d.step(Event::Text(KEYBOARD, "toggle 2"));
            d.step(Event::Key(3));
            assert_eq!(d.client.checklist_focus().control, Some(Control::Save));
            d.step(Event::Text(KEYBOARD, "x"));
            assert_eq!(d.client.draft(), "toggle 2");
            assert_eq!(d.client.portal.exchanges(), n);
            d.step(Event::Key(1));
            let literal = ["Passport", "Charger", "toggle 2"];
            assert_eq!(d.pack_read(literal, 4, false), rev + 2);
            d.pack_tap(Control::Rename(0));
            d.step(Event::Text(KEYBOARD, "no"));
            d.step(Event::Key(4));
            d.step(Event::Key(1));
            assert!(d.client.draft().is_empty());
            assert_eq!(d.pack_read(literal, 4, false), rev + 2);
            d.close();
        });
    }
}

#[test]
fn denied_or_revoked_document_never_inherits_checklist_controls_or_text() {
    for direct in [false, true] {
        interact(Cpu::X64, move |d| {
            d.pick(Target::Browse);
            d.begin(Item::Packing, direct);
            if direct {
                d.open_entry();
            } else {
                d.pack_tap(Control::Rename(0));
            }
            d.step(Event::Text(TOUCH, "secret"));
            let id = d.client.portal.command(Action::Finish).invocation;
            d.client
                .portal
                .catalog()
                .revoke(id, Rights::DOCUMENT)
                .unwrap();
            assert!(d.client.refresh(&mut d.buffer).is_err());
            assert!(d.client.tick(d.clock).unwrap());
            d.paint();
            assert_eq!(d.client.page(), Page::Library);
            assert!(d.client.draft().is_empty());
            assert_eq!(d.client.checklist_focus(), Focus::default());
            d.pick(Target::Package(Item::Packing));
            d.pick(Target::Toggle(Rights::DOCUMENT));
            if direct {
                d.pick(Target::Route);
            }
            d.pick(Target::Confirm);
            let pic = d.client.portal.picture().unwrap();
            assert!(pic.packing().is_none());
            assert_eq!(pic.state(), Some(State::Exit(3)));
            assert!(pic.stdout().is_empty());
            let n = d.client.portal.exchanges();
            d.tap(checklist::area(
                d.client.window().unwrap(),
                Control::Rename(0),
            ));
            assert_eq!(d.client.portal.exchanges(), n);
            assert_eq!(d.client.keyboard(), None);
            d.close();
            d.begin(Item::Packing, !direct);
            d.pack_read(BASE, 0, !direct);
            d.close();
        });
    }
}

#[test]
fn compact_direct_response_scrolls_without_input_and_follows_the_next_prompt() {
    use crate::services::display::{Phase as Motion, Point};
    for cpu in CPUS {
        interact(cpu, move |d| {
            d.client.workspace.preferences.large_text = true;
            d.step(Event::Scale(125));
            d.step(Event::Change(Device::Inputs(TOUCH | KEYBOARD)));
            d.pick(Target::Browse);
            d.begin(Item::Packing, true);
            let rev = d.pack_read(BASE, 0, true);
            let calls = d.client.portal.exchanges();
            let w = d.client.window().unwrap();
            assert_eq!((w.screen.w, w.screen.h), (256, 384));
            let pic = d.client.portal.picture().unwrap();
            let max = crate::appview::console_limit(w, State::Input, pic.stdout(), pic.stderr());
            assert!(max > 0);
            assert_eq!(d.client.scroll_offset(), 0);
            let end = d.pixels.clone();
            // Keyboard and drag reach the same upper clamp. Display::paint
            // also checks every retained presentation, including no-ops.
            for _ in 0..5 {
                d.step(Event::Key(16));
            }
            assert_eq!(d.client.scroll_offset(), max);
            let first = d.pixels.clone();
            assert!(first != end);
            for _ in 0..5 {
                d.step(Event::Key(17));
            }
            assert_eq!(d.client.scroll_offset(), 0);
            assert!(d.pixels == end);
            let device = d.client.workspace.seat.active();
            let contact = |phase, y| Event::Contact {
                device: TOUCH,
                slot: 0,
                phase,
                position: Point {
                    x: 120,
                    y: device.to_pixels(y),
                },
            };
            for (phase, y) in [(Motion::Down, 110), (Motion::Move, 123), (Motion::Up, 335)] {
                assert_eq!(d.step(contact(phase, y)), Change::View);
                if phase == Motion::Move {
                    assert_eq!(d.damage.regions(), &[w.viewport]);
                    assert!(d.client.scroll_offset() > 0);
                }
            }
            assert!(d.pixels == first);
            assert_eq!(d.client.scroll_offset(), max);
            assert_eq!(d.client.portal.exchanges(), calls);
            assert_eq!(d.pack_read(BASE, 0, true), rev);
            d.step(Event::Text(KEYBOARD, "show"));
            assert_eq!(d.client.draft(), "show");
            assert_eq!(d.client.portal.exchanges(), calls);
            // Each display change sends the normal Resize command and
            // receives its presentation. Check it separately from scroll.
            d.step(Event::Change(Device::Dock(EXTERNAL, KEYBOARD | POINTER)));
            assert_eq!(d.client.scroll_offset(), 0);
            assert_eq!(d.client.portal.exchanges(), calls + 3);
            d.step(Event::Change(Device::Undock(2, TOUCH | KEYBOARD)));
            let calls = calls + 6;
            assert_eq!(d.client.portal.exchanges(), calls);
            d.open_entry();
            d.step(Event::Key(16));
            assert!(d.client.scroll_offset() > 0);
            assert_eq!(d.client.draft(), "show");
            assert_eq!(d.client.portal.exchanges(), calls);
            d.type_key(Submit);
            assert_eq!(d.client.scroll_offset(), 0);
            assert!(d.client.draft().is_empty());
            assert!(d.client.portal.exchanges() > calls);
            assert_eq!(d.pack_read(BASE, 0, true), rev);
            d.close();
        })
    }
}
