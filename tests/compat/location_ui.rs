//! Full-frame and retained presentation are compared after every action.
//! Each event is replayed with its old generation before and after painting.
use super::*;
use crate::{
    contract::bridge::Bridge,
    drawer::Profile,
    services::ui::{Preferences, Theme},
};

impl Display<'_, '_, '_> {
    fn lookout(&mut self, direct: bool) {
        if !self.client.drawer().unwrap().all_apps {
            self.pick(Target::Browse);
        }
        self.pick(Target::Package(Item::Lookout));
        let Page::Sheet(s) = self.client.page() else {
            panic!("missing review")
        };
        assert_eq!(s.rights, Rights::VIEW);
        assert!(
            !self
                .client
                .drawer()
                .unwrap()
                .controls()
                .iter()
                .any(|c| matches!(c.target, Target::Toggle(_)))
        );
        if direct {
            self.pick(Target::Route);
        }
        self.pick(Target::Confirm);
        assert_eq!(self.client.page(), Page::Application);
        assert_eq!(self.label(2), "No fix requested");
        assert_eq!(
            self.client.portal.selected().unwrap().route.original(),
            direct
        );
    }
    fn undecided(&mut self, selected: u8, focus: u8) {
        assert_eq!(self.client.page(), Page::Location);
        assert_eq!(self.client.location_status(), Ok([selected, focus]));
        assert!(self.client.portal.picture().is_err());
        assert_eq!(self.client.portal.phase(), Phase::Paused);
        self.no_location();
    }
    fn no_location(&mut self) {
        let gate = self.client.portal.catalog();
        let id = gate.invocation().unwrap();
        assert_eq!(gate.consented(id), Ok(Rights::VIEW));
        for right in [
            Rights::COARSE,
            Rights::PRECISE,
            Rights::NOTIFY,
            Rights::DOCUMENT,
        ] {
            assert_eq!(gate.check(id, right), Err(Error::Denied));
        }
    }
}

#[test]
fn location_input_requires_a_new_confirmation_and_never_goes_to_the_underlying_app() {
    for cpu in CPUS {
        for direct in [true, false] {
            interact(cpu, move |d| {
                let doc = d.client.workspace.note.text().to_owned();
                d.lookout(direct);
                d.button();
                d.undecided(0, 0);
                let pending = d.client.portal.exchanges();
                d.step(Event::Touch(230, 395));
                d.undecided(0, 0);
                d.step(Event::Touch(90, 209));
                d.undecided(1, 0);
                d.step(Event::Touch(90, 209));
                d.undecided(1, 0);
                d.step(Event::Touch(90, 302));
                d.undecided(2, 0);
                d.step(Event::Touch(90, 213));
                assert_eq!(pending, d.client.portal.exchanges());
                d.step(Event::Touch(220, 396));
                assert_eq!(d.label(2), "Area · 16000 m");
                d.no_location();
                d.button();
                d.step(Event::Touch(274, 75));
                assert_eq!(d.label(2), "Request cancelled");
                d.button();
                d.step(Event::Touch(92, 390));
                assert_eq!(d.label(2), "Location declined");
                d.button();
                d.step(Event::Touch(128, 302));
                d.undecided(2, 0);
                d.step(Event::Change(Device::Dock(EXTERNAL, KEYBOARD | POINTER)));
                d.undecided(0, 0);
                d.step(Event::Click(362, 306));
                d.undecided(2, 0);
                d.step(Event::Scale(125));
                d.undecided(0, 0);
                d.step(Event::Key(1));
                d.undecided(0, 0);
                d.step(Event::Key(3));
                d.step(Event::Key(3));
                d.undecided(0, 2);
                d.step(Event::Key(1));
                d.step(Event::Key(1));
                d.undecided(2, 2);
                d.step(Event::Key(3));
                d.step(Event::Key(3));
                d.undecided(2, 4);
                d.step(Event::Key(1));
                assert_eq!(d.label(2), "Precise · 42 m");
                d.no_location();
                d.button();
                d.step(Event::Key(2));
                assert_eq!(d.label(2), "Request cancelled");
                d.step(Event::Change(Device::Undock(EXTERNAL.id, TOUCH)));
                d.close();
                assert_eq!(d.client.workspace.note.text(), doc);
            });
        }
    }
}

#[test]
fn live_permission_review_rejects_stale_taps_after_loss_or_expiry() {
    for case in 0..6 {
        interact(Cpu::Arm64, move |d| {
            d.lookout(false);
            d.button();
            d.step(Event::Touch(120, 300));
            d.undecided(2, 0);
            let epoch = d.client.sequence();
            let id = d.client.portal.catalog().invocation().unwrap();
            match case {
                0 => d.clock += 3000,
                1 => d.client.portal.catalog().account(2).unwrap(),
                2 => d.client.portal.catalog().account(0).unwrap(),
                3 => d
                    .client
                    .portal
                    .catalog()
                    .revoke(id, Rights::COARSE)
                    .unwrap(),
                4 => super::super::PEER_LIVE.set(false),
                _ => d.clock += 60000,
            }
            let stale = Frame {
                epoch,
                event: Event::Touch(220, 392),
            };
            assert_eq!(d.client.event(stale, d.clock), Err(Error::Stale));
            super::super::PEER_LIVE.set(true);
            d.paint();
            assert_eq!(d.client.event(stale, d.clock), Err(Error::Stale));
            if case == 0 {
                assert_eq!(d.label(2), "Request cancelled");
                d.no_location();
                d.close();
            } else {
                assert_eq!(d.client.page(), Page::Library);
            }
        });
    }
}

#[test]
fn location_in_all_themes_and_sizes_clears_the_choice_on_every_display_change() {
    for theme in [Theme::Paper, Theme::Ink, Theme::Contrast] {
        for large in [false, true] {
            interact(Cpu::X64, move |d| {
                d.client.workspace.preferences = Preferences {
                    theme,
                    large_text: large,
                    ..d.client.workspace.preferences
                };
                d.pick(Target::Profiles);
                d.pick(Target::Choose(Profile::Work));
                d.lookout(large);
                d.button();
                for wide in [false, true] {
                    if wide {
                        d.step(Event::Change(Device::Dock(EXTERNAL, KEYBOARD | POINTER)));
                        d.undecided(0, 0);
                    }
                    for scale in [110, 125, 100] {
                        d.step(Event::Scale(scale));
                        d.undecided(0, 0);
                        let r = d.client.screen();
                        d.tap(Rect::new(r.w / 2 - 1, r.h / 2 - 18, 2, 2));
                        d.undecided(1, 0);
                    }
                }
                d.step(Event::Key(4));
                d.undecided(1, 5);
                d.step(Event::Key(1));
                assert_eq!(d.label(2), "Request cancelled");
                d.close();
            });
        }
    }
}

#[test]
fn disconnect_retires_consent_before_paint_without_an_exchange() {
    for cpu in CPUS {
        interact(cpu, |d| {
            d.lookout(false);
            d.button();
            d.step(Event::Touch(120, 300));
            d.undecided(2, 0);
            let id = d.client.portal.catalog().invocation().unwrap();
            let calls = d.client.portal.exchanges();
            let frame = Frame {
                epoch: d.client.sequence(),
                event: Event::Touch(220, 392),
            };
            d.client.disconnected();
            d.paint();
            assert_eq!(d.client.page(), Page::Problem(Error::Interrupted));
            assert!(d.client.location_status().is_err());
            assert_eq!(d.client.active(), None);
            assert!(d.client.portal.catalog().consented(id).is_err());
            assert_eq!(d.client.event(frame, d.clock), Err(Error::Budget));
            d.paint();
            assert_eq!(d.client.portal.exchanges(), calls);
            // Explicit process teardown happens outside the presentation.
            d.client.portal.discard().unwrap();
        });
    }
}
