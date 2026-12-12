//! Exercise the same installed APK, two processes, encrypted store
//! boundary, chooser, native editor and display paths as the lab shell.
use super::*;
use crate::services::{
    tree::{Error as FileError, ROOT, Tree},
    workspace::Failure,
};
const CARD: &str = "Ridge · cafe\u{301} · 🌠";

impl Display<'_, '_, '_> {
    fn prepare_send(&mut self, direct: bool) {
        self.begin(Item::Card, !direct);
        self.step(Event::Text(TOUCH, CARD));
        assert!(!self.client.window().unwrap().upgrade);
        self.button();
        assert_eq!(self.label(2), CARD);
        self.approve_upgrade(Item::CardSend, direct);
        assert_eq!(self.label(2), CARD);
        assert_eq!(
            self.client.portal.selected().unwrap().route,
            if direct {
                Route::Direct
            } else {
                Route::Adapted
            }
        );
        self.button();
        assert_eq!(self.label(4), "Share card");
    }
    fn offer(&mut self, stage: u8) {
        assert_eq!(self.client.page(), Page::Send);
        assert_eq!(self.client.portal.phase(), Phase::Stopped);
        assert!(self.client.portal.picture().is_err());
        let (marker, _, _, value) = self.client.offer_status().unwrap();
        assert_eq!(marker, stage);
        assert_eq!(value, CARD.as_bytes());
    }
    fn send_request(&mut self) {
        self.button();
        self.offer(b'[');
        assert_eq!(self.step(Event::Touch(160, 346)), Change::View);
        // A genuine second tap with a new stamp cannot consent.
        assert_eq!(self.step(Event::Touch(160, 346)), Change::View);
        self.offer(b']');
    }
    fn save_copy(&mut self) -> Change {
        let requested = self.step(Event::Touch(226, 398));
        assert_eq!(requested, Change::Save);
        requested
    }
}

#[test]
fn separate_note_needs_two_decisions_and_survives_a_fresh_mount() {
    for cpu in CPUS {
        for direct in [false, true] {
            interact(cpu, move |d| {
                let native = d.client.workspace.continuity();
                let original = d.client.workspace.docs().snapshot().to_vec();
                d.prepare_send(direct);
                d.send_request();
                d.step(Event::Touch(80, 400));
                assert_eq!(d.label(2), CARD);
                assert_eq!(d.client.workspace.docs().snapshot(), original);
                d.button();
                d.offer(b'[');
                let before = d.client.portal.exchanges();
                d.step(Event::Change(Device::Dock(EXTERNAL, KEYBOARD | POINTER)));
                d.step(Event::Click(320, 346));
                d.offer(b']');
                let old = d.client.sequence();
                d.step(Event::Scale(125));
                assert_eq!(
                    d.client.event(
                        Frame {
                            epoch: old,
                            event: Event::Click(411, 400)
                        },
                        d.clock
                    ),
                    Err(Error::Stale)
                );
                assert_eq!(d.step(Event::Key(1)), Change::View);
                d.offer(b']');
                d.step(Event::Key(3));
                d.step(Event::Key(3));
                let save = d.step(Event::Key(1));
                assert_eq!(save, Change::Save);
                assert_eq!(d.client.workspace.docs().snapshot(), original);
                assert_eq!(d.client.portal.exchanges(), before);
                let mut persisted = vec![];
                d.client
                    .checkpoint(save, |docs| {
                        persisted = docs.snapshot().to_vec();
                        Ok(())
                    })
                    .unwrap();
                d.client.checkpoint(save, |_| panic!()).unwrap();
                d.paint();
                d.offer(b'+');
                assert_eq!(d.client.workspace.continuity(), native);
                let used = persisted.len();
                let recovered = Tree::open(&mut persisted, used).unwrap();
                let id = recovered.find(ROOT, "Shared card").unwrap();
                assert_eq!(recovered.get(id).unwrap().data, CARD.as_bytes());
                assert_eq!(d.client.portal.exchanges(), before);
                d.step(Event::Key(2));
                assert_eq!(d.client.portal.phase(), Phase::Foreground);
                assert_eq!(d.label(2), CARD);
                d.step(Event::Key(2));
                assert_eq!(d.label(2), CARD);
                d.close();
                d.pick(Target::Package(Item::Card));
                assert!(
                    matches!(d.client.page(),Page::Sheet(r) if r.start.item==Item::CardSend&&!r.update)
                );
                d.pick(Target::Confirm);
                assert_eq!(d.label(2), CARD);
                d.close();
            });
        }
    }
}

#[test]
fn separate_note_rechecks_the_lease_when_saving() {
    for race in 0..5 {
        interact(Cpu::X64, move |d| {
            d.prepare_send(false);
            d.send_request();
            let original = d.client.workspace.docs().snapshot().to_vec();
            let id = d.client.portal.command(Action::Stop).invocation;
            let epoch = d.client.sequence();
            if race == 3 {
                let save = d.save_copy();
                d.client
                    .portal
                    .catalog()
                    .revoke(id, Rights::DOCUMENT)
                    .unwrap();
                assert_eq!(d.client.checkpoint(save, |_| panic!()), Err(Failure::Busy));
            } else {
                match race {
                    0 => d.client.portal.catalog().revoke(id, Rights::VIEW).unwrap(),
                    1 => d.client.portal.catalog().account(0).unwrap(),
                    4 => super::super::PEER_LIVE.set(false),
                    _ => d.clock += 60001,
                }
                assert_eq!(
                    d.client.event(
                        Frame {
                            epoch,
                            event: Event::Touch(226, 398)
                        },
                        d.clock
                    ),
                    Err(Error::Stale)
                );
                assert_eq!(d.client.page(), Page::Library);
            }
            assert_eq!(d.client.workspace.docs().snapshot(), original);
            assert!(!d.client.workspace.dirty());
            assert!(d.client.offer_status().is_err());
        });
    }
}

#[test]
fn separate_note_refuses_a_dirty_editor_and_quarantines_a_failed_commit() {
    interact(Cpu::Arm64, |d| {
        d.prepare_send(true);
        d.send_request();
        let original = d.client.workspace.docs().snapshot().to_vec();
        d.client
            .workspace
            .note
            .insert("Private edit ", 100)
            .unwrap();
        let save = d.save_copy();
        d.client.checkpoint(save, |_| panic!()).unwrap();
        d.paint();
        assert_eq!(d.client.offer_status().unwrap().0, b'~');
        assert_eq!(d.client.workspace.docs().snapshot(), original);
        assert!(d.client.workspace.note.text().contains("Private edit"));
        d.step(Event::Touch(150, 400));
        assert_eq!(d.label(2), CARD);
        d.close();
    });
    for failure in [FileError::Uncertain, FileError::Full, FileError::Conflict] {
        interact(Cpu::X64, move |d| {
            d.prepare_send(false);
            d.send_request();
            let save = d.save_copy();
            assert_eq!(
                d.client.checkpoint(save, |_| Err(failure)),
                Err(Failure::Offline)
            );
            assert_eq!(d.client.page(), Page::Native);
            d.paint();
            assert_eq!(d.client.workspace.save_error, Some(Failure::Offline));
            let docs = d.client.workspace.docs();
            assert_eq!(
                docs.get(docs.find(ROOT, "Shared card").unwrap())
                    .unwrap()
                    .data,
                CARD.as_bytes()
            );
            assert_eq!(d.client.autosave(2000, |_| panic!()), Ok(false));
            assert_eq!(
                d.client.checkpoint(save, |_| panic!()),
                Err(Failure::Offline)
            );
            assert_eq!(
                d.client.checkpoint(Change::Finish, |_| panic!()),
                Err(Failure::Offline)
            );
        });
    }
}

#[test]
fn separate_note_pages_the_full_value_and_refuses_the_wrong_length_locally() {
    use crate::services::ui::Theme;
    for (n, theme) in [(0, Theme::Paper), (256, Theme::Ink), (257, Theme::Contrast)] {
        interact(Cpu::X64, move |d| {
            d.client.workspace.preferences.theme = theme;
            d.client.workspace.preferences.large_text = true;
            d.paint();
            d.begin(Item::Card, false);
            d.approve_upgrade(Item::CardSend, false);
            d.step(Event::Change(Device::Dock(EXTERNAL, KEYBOARD | POINTER)));
            let text = "W".repeat(n);
            if n != 0 {
                d.step(Event::Text(KEYBOARD, &text));
            }
            assert_eq!(d.label(2), text);
            d.step(Event::Key(3));
            d.step(Event::Key(1));
            assert_eq!(d.label(4), "Share card");
            d.step(Event::Key(1));
            assert_eq!(d.client.page(), Page::Send);
            d.step(Event::Scale(125));
            d.step(Event::Change(Device::Undock(EXTERNAL.id, TOUCH)));
            d.step(Event::Scale(125));
            if n == 256 {
                for _ in 0..3 {
                    d.step(Event::Touch(264, 284));
                }
                let (stage, offset, _, value) = d.client.offer_status().unwrap();
                assert_eq!(stage, b'[');
                assert!(offset > 0);
                assert_eq!(value, text.as_bytes());
                d.step(Event::Touch(64, 284));
                assert!(d.client.offer_status().unwrap().1 < offset);
                d.step(Event::Touch(160, 350));
                assert_eq!(d.client.offer_status().unwrap().0, b']');
                d.step(Event::Touch(62, 418));
            } else {
                assert_eq!(d.client.offer_status().unwrap().0, b'=');
                d.step(Event::Touch(160, 418));
            }
            assert_eq!(d.client.page(), Page::Application);
            assert_eq!(d.label(2), text);
            assert!(d.client.workspace.docs().find(ROOT, "Shared card").is_err());
            d.close();
        });
    }
}
