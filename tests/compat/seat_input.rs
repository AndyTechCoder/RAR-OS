//! Feed normalized reports through the same lease, input and composition
//! paths as a guest, with an independent full scanout after every action.
use super::*;
use crate::{
    appview::checklist::{Control, area},
    launch::AppSeat,
    services::{desktop::CAPTURE_TICKS, report::*},
};

fn make(code: u8) -> u64 {
    Report::Key { code, down: true }.pack().unwrap()
}
fn motion(dx: i16, dy: i16, left: bool) -> u64 {
    Report::Pointer { dx, dy, left }.pack().unwrap()
}

impl Display<'_, '_, '_> {
    fn attach(&mut self) -> AppSeat {
        assert!(AppSeat::bind(&mut self.client, self.clock).is_err());
        self.step(Event::Change(Device::Dock(EXTERNAL, KEYBOARD | POINTER)));
        AppSeat::bind(&mut self.client, self.clock).unwrap()
    }
    fn physical(&mut self, seat: &mut AppSeat, raw: u64) -> bool {
        self.clock += 1;
        let before = (self.client.sequence(), self.client.portal.exchanges());
        let result = seat.submit(&mut self.client, raw, self.clock).unwrap();
        if result == None {
            assert_eq!(
                (self.client.sequence(), self.client.portal.exchanges()),
                before
            );
            false
        } else {
            assert_eq!(result, Some(Change::View));
            assert_eq!(self.client.sequence(), before.0 + 1);
            self.paint();
            true
        }
    }
    fn hardware_key(&mut self, seat: &mut AppSeat, code: u8, down: bool) -> bool {
        self.physical(seat, Report::Key { code, down }.pack().unwrap())
    }
    fn type_code(&mut self, seat: &mut AppSeat, code: u8) -> bool {
        let used = self.hardware_key(seat, code, true);
        assert!(!self.hardware_key(seat, code, false));
        used
    }
    fn move_to(&mut self, seat: &mut AppSeat, r: Rect, left: bool) {
        let display = self.client.workspace.seat.active();
        assert_eq!(display.scale, 100);
        let (mut x, mut y) = self
            .client
            .workspace
            .cursor
            .map_or((320, 240), |p| (i32::from(p.x), i32::from(p.y)));
        let dest = r.center();
        while (x, y) != dest {
            let dx = (dest.0 - x).clamp(-200, 200);
            let dy = (dest.1 - y).clamp(-200, 200);
            assert!(self.physical(seat, motion(dx as i16, dy as i16, left)));
            x += dx;
            y += dy;
        }
    }
    fn button_press(&mut self, seat: &mut AppSeat, left: bool) -> bool {
        self.physical(seat, motion(0, 0, left))
    }
}

#[test]
fn checklist_capture_cannot_migrate_or_operate_an_upgrade() {
    for cpu in CPUS {
        interact(cpu, move |d| {
            d.pick(Target::Browse);
            d.begin(Item::Packing, false);
            let mut seat = d.attach();
            let w = d.client.window().unwrap();
            let first = area(w, Control::Check(0));
            let second = area(w, Control::Check(1));
            let count = d.client.portal.exchanges();
            let rev = d.client.portal.picture().unwrap().stats.revision;
            for r in [w.access(), w.close, w.back, w.library, w.pause, w.badge()] {
                d.move_to(&mut seat, r, false);
                assert!(!d.button_press(&mut seat, true));
                assert!(!d.button_press(&mut seat, false));
                assert!(!d.type_code(&mut seat, ESC));
                assert_eq!(d.client.page(), Page::Application);
            }
            d.move_to(&mut seat, first, false);
            d.button_press(&mut seat, true);
            d.move_to(&mut seat, second, true);
            d.move_to(&mut seat, first, true);
            assert!(!d.button_press(&mut seat, false));
            d.button_press(&mut seat, true);
            d.clock += CAPTURE_TICKS - 2;
            d.physical(&mut seat, motion(2, 3, true));
            assert!(!d.button_press(&mut seat, false));
            d.button_press(&mut seat, true);
            d.type_code(&mut seat, TAB);
            assert!(!d.button_press(&mut seat, false));
            assert_eq!(seat.cancellations(), 3);
            assert_eq!(d.client.portal.exchanges(), count);
            assert_eq!(d.client.portal.picture().unwrap().stats.revision, rev);
            d.button_press(&mut seat, true);
            assert!(d.button_press(&mut seat, false));
            assert!(!d.button_press(&mut seat, false));
            assert_eq!(d.client.portal.picture().unwrap().stats.revision, rev + 1);
            let rename = area(w, Control::Rename(1));
            d.move_to(&mut seat, rename, false);
            d.button_press(&mut seat, true);
            d.button_press(&mut seat, false);
            assert_eq!(d.client.draft(), "Charger");
            d.hardware_key(&mut seat, SHIFT, true);
            d.type_code(&mut seat, b'b');
            d.hardware_key(&mut seat, SHIFT, false);
            for c in b"oat" {
                d.type_code(&mut seat, *c);
            }
            d.hardware_key(&mut seat, SHIFT_R, true);
            d.type_code(&mut seat, LEFT);
            assert_eq!(d.client.draft(), "Boat");
            let selection = d.client.window().unwrap().selection.unwrap();
            assert_eq!(selection.span.range(), 3..4);
            d.move_to(&mut seat, w.send(), false);
            d.button_press(&mut seat, true);
            seat.retire(&mut d.client);
            assert_eq!(seat.cancellations(), 4);
            assert!(AppSeat::bind(&mut d.client, d.clock).is_err());
            d.step(Event::Change(Device::Undock(2, TOUCH)));
            assert_eq!(
                seat.submit(&mut d.client, motion(0, 0, false), d.clock),
                Err(Error::Stale)
            );
            assert_eq!(d.client.window().unwrap().selection, Some(selection));
            assert_eq!(d.client.portal.picture().unwrap().stats.revision, rev + 1);
            d.step(Event::Text(TOUCH, "rd"));
            assert_eq!(d.client.draft(), "Board");
            d.tap(d.client.window().unwrap().send());
            let p = d.client.portal.picture().unwrap();
            assert_eq!(p.stats.revision, rev + 2);
            assert_eq!(p.packing().unwrap().rows[1].label.as_str(), "Board");
            d.close();
        });
    }
}

#[test]
fn android_editor_fences_chords_at_focus_and_commits_once() {
    for cpu in CPUS {
        for direct in [false, true] {
            interact(cpu, move |d| {
                d.begin(Item::Card, direct);
                d.step(Event::Text(TOUCH, "Café "));
                let mut seat = d.attach();
                d.hardware_key(&mut seat, SHIFT, true);
                d.hardware_key(&mut seat, b'a', true);
                let calls = d.client.portal.exchanges();
                for _ in 0..64 {
                    assert!(!d.hardware_key(&mut seat, b'a', true));
                }
                assert_eq!(d.label(2), "Café A");
                assert_eq!(d.client.portal.exchanges(), calls);
                d.hardware_key(&mut seat, b'a', false);
                // Reverse traversal changes focus. The still-depressed Shift
                // must not carry a subsequent Enter to the new control.
                assert!(d.type_code(&mut seat, TAB));
                assert!(!d.type_code(&mut seat, ENTER));
                d.hardware_key(&mut seat, SHIFT, false);
                d.type_code(&mut seat, TAB);
                d.hardware_key(&mut seat, CTRL, true);
                d.type_code(&mut seat, b'a');
                d.type_code(&mut seat, b'c');
                d.hardware_key(&mut seat, CTRL, false);
                d.type_code(&mut seat, b'x');
                d.hardware_key(&mut seat, CTRL_R, true);
                d.type_code(&mut seat, b'v');
                d.hardware_key(&mut seat, CTRL_R, false);
                assert_eq!(d.label(2), "xCafé A");
                d.type_code(&mut seat, TAB);
                let rev = d.client.portal.picture().unwrap().stats.revision;
                assert!(d.hardware_key(&mut seat, ENTER, true));
                assert!(!d.hardware_key(&mut seat, ENTER, true));
                assert_eq!(d.label(1), "Saved card");
                assert_eq!(d.client.portal.picture().unwrap().stats.revision, rev + 1);
                seat.retire(&mut d.client);
                d.step(Event::Change(Device::Undock(2, TOUCH)));
                d.close();
                d.begin(Item::Card, !direct);
                assert_eq!(d.label(2), "xCafé A");
                d.close();
            });
        }
    }
}

#[test]
fn console_delete_does_not_send_eof_and_a_completed_process_cannot_accept_input() {
    interact(Cpu::X64, |d| {
        d.pick(Target::Browse);
        d.begin(Item::Packing, true);
        let mut seat = d.attach();
        let calls = d.client.portal.exchanges();
        for key in [DELETE, ESC] {
            assert!(!d.type_code(&mut seat, key));
        }
        for key in b"togxgle" {
            d.type_code(&mut seat, *key);
        }
        for _ in 0..4 {
            d.type_code(&mut seat, LEFT);
        }
        d.type_code(&mut seat, DELETE);
        assert_eq!(d.client.draft(), "toggle");
        d.hardware_key(&mut seat, CTRL, true);
        d.type_code(&mut seat, b'a');
        d.hardware_key(&mut seat, CTRL, false);
        d.type_code(&mut seat, DELETE);
        assert!(d.client.draft().is_empty());
        assert!(!d.type_code(&mut seat, DELETE));
        for key in b"toggle 2" {
            assert!(d.type_code(&mut seat, *key));
        }
        assert_eq!(d.client.portal.exchanges(), calls);
        let rev = d.client.portal.picture().unwrap().stats.revision;
        d.type_code(&mut seat, ENTER);
        let p = d.client.portal.picture().unwrap();
        assert_eq!(p.stats.revision, rev + 1);
        assert!(
            core::str::from_utf8(p.stdout())
                .unwrap()
                .contains("2 [x] Charger")
        );
        for key in b"quit" {
            d.type_code(&mut seat, *key);
        }
        let send = d.client.window().unwrap().send();
        d.move_to(&mut seat, send, false);
        d.button_press(&mut seat, true);
        assert!(d.button_press(&mut seat, false));
        assert_eq!(
            d.client.portal.picture().unwrap().state(),
            Some(State::Exit(0))
        );
        assert!(!d.type_code(&mut seat, ENTER));
        seat.retire(&mut d.client);
        d.step(Event::Change(Device::Undock(2, TOUCH)));
        d.close();
    });
}

#[test]
fn malformed_report_and_display_loss_cannot_reach_a_later_session() {
    for broken in [true, false] {
        interact(Cpu::Arm64, move |d| {
            d.begin(Item::Card, false);
            let mut seat = d.attach();
            let n = d.client.portal.exchanges();
            if broken {
                assert_eq!(
                    seat.submit(&mut d.client, make(b'x') | (1 << 20), d.clock),
                    Err(Error::Format)
                );
                assert_eq!(d.client.portal.exchanges(), n);
            }
            d.step(Event::Change(Device::Undock(2, TOUCH)));
            assert_eq!(
                seat.submit(&mut d.client, make(ENTER), d.clock),
                Err(Error::Stale)
            );
            d.close();
            d.pick(Target::Package(Item::Card));
            d.step(Event::Change(Device::Dock(EXTERNAL, KEYBOARD | POINTER)));
            assert!(AppSeat::bind(&mut d.client, d.clock).is_err());
            let sheet = d.client.page();
            let n = d.client.portal.exchanges();
            for raw in [
                make(TAB),
                make(ENTER),
                motion(0, 0, true),
                motion(0, 0, false),
            ] {
                assert_eq!(seat.submit(&mut d.client, raw, d.clock), Err(Error::Stale));
                assert_eq!(d.client.page(), sheet);
                assert_eq!(d.client.portal.exchanges(), n);
            }
            d.pick(Target::Cancel);
        });
    }
}

#[test]
fn pending_input_cannot_survive_revoke_expiry_or_a_new_owner() {
    for reason in 0..3 {
        interact(Cpu::Arm64, move |d| {
            d.begin(Item::Card, false);
            let mut seat = d.attach();
            d.type_code(&mut seat, b'z');
            let cmd = d.client.portal.command(Action::Finish);
            match reason {
                0 => d
                    .client
                    .portal
                    .catalog()
                    .revoke(cmd.invocation, Rights::DOCUMENT)
                    .unwrap(),
                1 => d.clock += 60001,
                _ => d.client.portal.catalog().account(2).unwrap(),
            }
            assert_eq!(
                seat.submit(&mut d.client, make(ENTER), d.clock),
                Err(Error::Stale)
            );
            // The presentation owner polls even when a retired device
            // cannot operate on the replacement workspace.
            d.client.tick(d.clock).unwrap();
            d.paint();
            assert_eq!(d.client.page(), Page::Library);
            assert_eq!(d.client.portal.deliver(cmd), Err(Error::Stale));
            assert!(d.client.portal.picture().is_err());
            let n = d.client.portal.exchanges();
            assert_eq!(
                seat.submit(&mut d.client, make(ENTER), d.clock),
                Err(Error::Stale)
            );
            assert_eq!(d.client.portal.exchanges(), n);
        });
    }
}

#[test]
fn an_unpainted_or_stale_surface_cannot_consume_a_second_report() {
    interact(Cpu::X64, |d| {
        d.pick(Target::Browse);
        d.begin(Item::Packing, false);
        let mut seat = d.attach();
        let n = d.client.portal.exchanges();
        assert_eq!(
            seat.submit(&mut d.client, make(TAB), d.clock),
            Ok(Some(Change::View))
        );
        assert_eq!(
            seat.submit(&mut d.client, make(ENTER), d.clock),
            Err(Error::Stale)
        );
        d.paint();
        assert_eq!(
            seat.submit(&mut d.client, make(ENTER), d.clock),
            Err(Error::Stale)
        );
        assert_eq!(d.client.portal.exchanges(), n);
        d.step(Event::Change(Device::Undock(2, TOUCH)));
        d.close();
    });
}

#[test]
fn the_device_profile_is_closed_to_mobile_requests() {
    for direct in [false, true] {
        interact(Cpu::Arm64, move |d| {
            d.pick(Target::Browse);
            d.begin(Item::Lookout, direct);
            d.step(Event::Change(Device::Dock(EXTERNAL, KEYBOARD | POINTER)));
            assert!(AppSeat::bind(&mut d.client, d.clock).is_err());
            d.button();
            assert_eq!(d.client.page(), Page::Location);
            assert!(AppSeat::bind(&mut d.client, d.clock).is_err());
            d.step(Event::Key(2));
            d.close();
        });
    }
}

#[test]
fn lost_worker_hides_pending_draft_and_cancels_capture_without_sending() {
    for case in 0..3 {
        interaction(Cpu::X64, true, move |d| {
            d.pick(Target::Browse);
            d.begin(Item::Packing, true);
            d.step(Event::Change(Device::Dock(EXTERNAL, KEYBOARD | POINTER)));
            let mut seat = if case == 0 {
                None
            } else {
                let mut seat = AppSeat::bind(&mut d.client, d.clock).unwrap();
                for c in b"toggle 1" {
                    d.type_code(&mut seat, *c);
                }
                let send = d.client.window().unwrap().send();
                d.move_to(&mut seat, send, false);
                d.button_press(&mut seat, true);
                assert_eq!(d.client.draft(), "toggle 1");
                Some(seat)
            };
            let calls = d.client.portal.exchanges();
            let before = d.pixels.clone();
            super::super::PEER_LIVE.set(false);
            assert_eq!(d.client.portal.picture().err(), Some(Error::Closed));
            if case == 0 {
                assert_eq!(d.client.refresh(&mut d.buffer).err(), Some(Error::Closed));
            }
            // A failed paint disarms input. The presentation owner always
            // polls its authorization even after a device has retired.
            match seat.as_mut() {
                None => assert!(AppSeat::bind(&mut d.client, d.clock).is_err()),
                Some(s) => {
                    let result = if case == 1 {
                        s.tick(&mut d.client, d.clock)
                    } else {
                        s.submit(&mut d.client, motion(0, 0, false), d.clock)
                            .map(|_| ())
                    };
                    assert_eq!(result, Err(Error::Stale));
                    assert_eq!(s.cancellations(), 1);
                }
            }
            d.client.tick(d.clock).unwrap();
            d.paint();
            assert!(before != d.pixels);
            assert!(d.client.draft().is_empty());
            assert_eq!(d.client.page(), Page::Library);
            assert_eq!(d.client.portal.exchanges(), calls);
            assert!(d.client.portal.failed());
        });
    }
}
