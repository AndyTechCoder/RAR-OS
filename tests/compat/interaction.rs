//! Native frames through the same picker, portal, byte channel, broker,
//! actual models, native compositor and hit tests used at the board.
use super::{CPUS, Endpoint, Link, Memory};
use crate::{
    contract::{
        Cpu, Error, Rights,
        bridge::Route,
        protocol::{Action, Item, State},
        view::{Input, Phase, Role},
    },
    drawer::Target,
    launch::{Change, Damage, Front, Page, Retained},
    services::{
        connector::{Event, Frame},
        display::{Change as Device, KEYBOARD, POINTER, TOUCH},
        font::Cache,
        scanout,
        ui::{App, Rect},
        workspace::{EXTERNAL, Workspace},
    },
    surface::Layout,
};

struct Display<'a, 'b, 'c> {
    client: Front<'a, 'b, Memory, Link<'c, Endpoint>>,
    pixels: Vec<u32>,
    cache: Cache,
    buffer: Retained<'a>,
    scan: Vec<u32>,
    damage: Damage,
    clock: u64,
}
fn interact(cpu: Cpu, work: impl FnOnce(&mut Display<'_, '_, '_>) + Send + 'static) {
    interaction(cpu, false, work)
}
fn interaction(
    cpu: Cpu,
    lose_worker: bool,
    work: impl FnOnce(&mut Display<'_, '_, '_>) + Send + 'static,
) {
    super::lab_link(Memory::default(), lose_worker, move |p| {
        let mut storage = vec![0; 32768];
        let mut input = vec![0; 16384];
        let mut system = Workspace::sample(1, &mut storage, &mut input).unwrap();
        let mut backing = vec![u32::MAX; 640 * 480 + 1];
        let mut font = Cache::new();
        let mut display = Display {
            client: Front::new(&mut system, p, cpu),
            pixels: vec![0; 640 * 480 + 1],
            cache: Cache::new(),
            buffer: Retained::new(&mut backing, &mut font),
            scan: vec![u32::MAX; 640 * 480 + 1],
            damage: Damage::default(),
            clock: 10,
        };
        display.paint();
        work(&mut display);
        assert_eq!(display.client.active(), None);
        assert_eq!(display.client.portal.catalog().invocation(), None);
    });
}
impl Display<'_, '_, '_> {
    fn paint(&mut self) {
        let screen = self.client.screen();
        self.damage = self.client.refresh(&mut self.buffer).unwrap();
        let device = self.client.workspace.seat.active();
        let physical = usize::from(device.width) * usize::from(device.height);
        let len = physical;
        let scan = |frame: &[u32], out: &mut [u32], rect: Rect| {
            let rect = scanout::Grid::new(device).unwrap().map(rect);
            for y in rect.y..rect.bottom() {
                let at = y as usize * usize::from(device.width) + rect.x as usize;
                out[at..at + rect.w as usize].copy_from_slice(&frame[at..at + rect.w as usize]);
            }
        };
        for &rect in self.damage.regions() {
            assert_eq!(rect.clip(screen), rect);
            scan(self.buffer.pixels(), &mut self.scan, rect);
        }
        self.pixels.fill(u32::MAX);
        self.client
            .paint(&mut self.pixels, &mut self.cache)
            .unwrap();
        assert!(!self.pixels[..len].contains(&u32::MAX));
        assert_eq!(self.pixels[len], u32::MAX);
        let mut reference = vec![u32::MAX; physical];
        scan(&self.pixels, &mut reference, screen);
        for (name, expected, actual) in [
            ("composition", &self.pixels[..len], self.buffer.pixels()),
            ("scanout", &reference[..], &self.scan[..]),
        ] {
            if let Some(i) = expected.iter().zip(actual).position(|(a, b)| a != b) {
                panic!(
                    "{name} step {} {:?} pixel {i} differed inside {:?}: {:x} != {:x}",
                    self.client.sequence(),
                    self.client.page(),
                    self.damage.regions(),
                    expected[i],
                    actual[i]
                );
            }
            assert_eq!(*actual.last().unwrap(), u32::MAX);
        }
    }
    fn step(&mut self, event: Event<'_>) -> Change {
        let epoch = self.client.sequence();
        self.clock += 1;
        let change = self
            .client
            .event(Frame { epoch, event }, self.clock)
            .unwrap();
        let n = self.client.portal.exchanges();
        assert_eq!(
            self.client.event(Frame { epoch, event }, self.clock),
            Err(Error::Stale)
        );
        assert_eq!(self.client.portal.exchanges(), n);
        self.paint();
        assert_eq!(
            self.client.event(Frame { epoch, event }, self.clock),
            Err(Error::Stale)
        );
        assert_eq!(self.client.portal.exchanges(), n);
        change
    }
    fn tap(&mut self, r: Rect) {
        let (x, y) = r.center();
        let seat = self.client.workspace.seat;
        let (x, y) = (
            seat.active().to_pixels(x as u16),
            seat.active().to_pixels(y as u16),
        );
        let e = if seat.inputs() & TOUCH != 0 {
            Event::Touch(x, y)
        } else {
            Event::Click(x, y)
        };
        assert_eq!(self.step(e), Change::View);
    }
    fn pick(&mut self, target: Target) {
        let r = self
            .client
            .drawer()
            .unwrap()
            .controls()
            .iter()
            .find(|c| c.target == target)
            .unwrap()
            .area;
        self.tap(r);
    }
    fn begin(&mut self, item: Item, direct: bool) {
        self.pick(Target::Package(item));
        if direct {
            self.pick(Target::Route);
        }
        self.pick(Target::Confirm);
        assert_eq!(self.client.page(), Page::Application);
        assert_eq!(self.client.active().unwrap().item, item);
    }
    fn button(&mut self) {
        let w = self.client.window().unwrap();
        let s = &self.client.portal.picture().unwrap().controls;
        let id = s
            .nodes()
            .iter()
            .find(|n| n.role == Role::Button)
            .unwrap()
            .id;
        let cell = Layout::new(w, s, 0, true).unwrap().find(id).unwrap();
        self.tap(cell.area);
    }
    fn close(&mut self) {
        self.tap(self.client.window().unwrap().library);
        assert_eq!(self.client.page(), Page::Library);
    }
    fn discard(&mut self) {
        self.tap(self.client.window().unwrap().library);
        assert_eq!(self.client.page(), Page::Discard);
        self.pick(Target::Discard);
        assert_eq!(self.client.page(), Page::Library);
    }
    fn label(&mut self, index: usize) -> String {
        self.client.portal.picture().unwrap().controls.nodes()[index]
            .text
            .as_str()
            .into()
    }
}
#[test]
fn native_selection_launch_sheet_update_notification_and_display_replay() {
    for cpu in CPUS {
        interact(cpu, |d| {
            d.pick(Target::Native(App::Notes));
            assert_eq!(d.client.page(), Page::Native);
            d.step(Event::Text(TOUCH, "Sailing"));
            let note = d.client.workspace.note.text().to_owned();
            assert!(note.contains("Sailing"));
            d.tap(Rect::new(256, 416, 64, 64));
            assert_eq!(d.client.portal.exchanges(), 0);
            d.pick(Target::Package(Item::Trail));
            d.pick(Target::Cancel);
            assert_eq!(d.client.portal.exchanges(), 0);
            d.pick(Target::Package(Item::Trail));
            d.pick(Target::Toggle(Rights::NOTIFY));
            d.pick(Target::Toggle(Rights::COARSE));
            d.pick(Target::Confirm);
            assert_eq!(d.client.window().unwrap().route, Route::Adapted);
            assert_eq!(d.label(4), "Approximate location available");
            d.button();
            assert_eq!(d.client.notice(), Some(("Walking log", "Distance saved")));
            d.button(); // dismissing an alert never activates the button behind it
            assert_eq!(d.client.notice(), None);
            assert_eq!(d.label(2), "1");
            let old = d.client.portal.command(Action::Finish);
            assert_eq!(
                d.step(Event::Change(Device::Dock(EXTERNAL, KEYBOARD | POINTER))),
                Change::Mode
            );
            assert_eq!(d.client.portal.deliver(old), Err(Error::Stale));
            assert_eq!(d.step(Event::Touch(160, 328)), Change::Ignored);
            d.tap(d.client.window().unwrap().pause);
            assert_eq!(d.client.portal.phase(), Phase::Paused);
            assert!(d.client.portal.picture().is_err());
            d.step(Event::Key(1));
            d.tap(d.client.window().unwrap().badge());
            d.pick(Target::Toggle(Rights::NOTIFY));
            d.pick(Target::Route);
            d.pick(Target::Confirm);
            assert_eq!(d.client.window().unwrap().route, Route::Direct);
            assert_eq!(d.client.active().unwrap().item, Item::Update);
            assert!(!d.client.access().allows(Rights::NOTIFY));
            assert_eq!(d.label(2), "1");
            d.button();
            assert!(d.client.notice().is_none());
            assert_eq!(d.label(2), "3");
            d.close();
            d.pick(Target::Package(Item::Trail));
            d.pick(Target::Confirm);
            assert_eq!(d.client.active().unwrap().item, Item::Update);
            assert_eq!(d.label(2), "3");
            assert_eq!(d.label(4), "Location off");
            d.close();
            d.pick(Target::Native(App::Notes));
            assert_eq!(d.client.workspace.note.text(), note);
            assert!(d.client.workspace.dirty());
        })
    }
}
#[test]
fn keyboard_focus_scaled_card_navigation_and_session_expiry() {
    interact(Cpu::Arm64, |d| {
        d.begin(Item::Card, false);
        d.step(Event::Text(TOUCH, "Tea "));
        d.step(Event::Change(Device::Dock(EXTERNAL, KEYBOARD | POINTER)));
        d.step(Event::Scale(125));
        d.step(Event::Text(KEYBOARD, "a\u{301}"));
        d.step(Event::Key(5));
        d.step(Event::Text(KEYBOARD, "café"));
        assert_eq!(d.label(2), "Tea café");
        d.step(Event::Key(3));
        d.step(Event::Key(1));
        assert_eq!(d.label(1), "Saved card");
        d.step(Event::Key(2));
        assert_eq!(d.label(2), "Tea café");
        d.step(Event::Change(Device::Undock(EXTERNAL.id, TOUCH)));
        d.close();
        d.begin(Item::Card, true);
        assert_eq!(d.label(2), "Tea café");
        let old = d.client.sequence();
        d.clock += 60001;
        assert!(d.client.tick(d.clock).unwrap());
        assert_eq!(d.client.sequence(), old + 1);
        assert_eq!(d.client.page(), Page::Library);
        assert!(d.client.portal.picture().is_err());
        d.paint();
    });
}
#[test]
fn terminal_text_graphics_and_explicit_private_storage_denial() {
    for cpu in CPUS {
        interact(cpu, |d| {
            d.pick(Target::Package(Item::Journal));
            d.pick(Target::Toggle(Rights::DOCUMENT));
            d.pick(Target::Confirm);
            assert_eq!(
                d.client.portal.picture().unwrap().state(),
                Some(State::Exit(23))
            );
            d.close();
            d.begin(Item::Journal, false);
            d.step(Event::Text(TOUCH, "High tea"));
            assert_eq!(d.client.draft(), "High tea");
            d.tap(d.client.window().unwrap().send());
            assert!(d.client.draft().is_empty());
            assert!(
                d.client
                    .portal
                    .picture()
                    .unwrap()
                    .stdout()
                    .ends_with(b"High tea\nSaved\n> ")
            );
            d.close();
            d.begin(Item::Journal, true);
            assert_eq!(
                d.client.portal.picture().unwrap().stdout(),
                b"Field journal\nHigh tea\n> "
            );
            d.close();
            d.begin(Item::Coast, false);
            assert!(matches!(
                d.client.window().unwrap().route,
                Route::Fallback(_)
            ));
            let before = d
                .client
                .portal
                .picture()
                .unwrap()
                .image()
                .unwrap()
                .to_owned();
            d.tap(d.client.window().unwrap().picture());
            assert_ne!(d.client.portal.picture().unwrap().image().unwrap(), before);
            d.close();
            d.begin(Item::Pages, false);
            assert!(matches!(
                d.client.window().unwrap().route,
                Route::Fallback(_)
            ));
            d.button();
            assert_eq!(d.label(2), "5");
            assert_eq!(
                d.client.portal.act(Action::Event(Input::Activate(500000))),
                Err(Error::Denied)
            );
            d.close();
        });
    }
}

#[test]
fn expiry_during_input_invalidates_the_presented_frame() {
    interact(Cpu::X64, |d| {
        d.begin(Item::Trail, false);
        let old = d.client.sequence();
        let before = d.pixels.clone();
        let e = Frame {
            epoch: u64::from(old),
            event: Event::Touch(140, 335),
        };
        d.clock += 60000;
        assert_eq!(d.client.event(e, d.clock), Err(Error::Stale));
        assert_eq!(d.client.sequence(), old + 1);
        assert_eq!(d.client.page(), Page::Library);
        d.paint();
        assert!(d.pixels != before);
        d.pick(Target::Native(App::Files));
        assert_eq!(d.client.page(), Page::Native);
    });
}

#[test]
fn native_draft_survives_an_unconfirmed_write_behind_an_app_or_at_close() {
    use crate::services::{tree::Error as FileError, workspace::Failure};
    for background in [true, false] {
        interact(Cpu::Arm64, move |d| {
            d.pick(Target::Native(App::Notes));
            d.step(Event::Text(TOUCH, "Safe"));
            let draft = d.client.workspace.note.text().to_owned();
            d.tap(Rect::new(256, 416, 64, 64));
            d.begin(Item::Trail, false);
            let seq = d.client.sequence();
            if background {
                d.clock += 500;
                let result = d.client.autosave(d.clock, |_| {
                    d.clock += 2001; // exceeds both the old input and disk deadlines
                    Err(FileError::Uncertain)
                });
                assert_eq!(result, Ok(true));
            } else {
                let e = Frame {
                    epoch: seq.into(),
                    event: Event::Stop,
                };
                let change = d.client.event(e, d.clock + 1).unwrap();
                assert_eq!(change, Change::Finish);
                assert_eq!(
                    d.client.checkpoint(change, |_| Err(FileError::Uncertain)),
                    Err(Failure::Offline)
                );
            }
            assert!(d.client.workspace.dirty());
            assert_eq!(d.client.workspace.save_error, Some(Failure::Offline));
            assert_eq!(d.client.page(), Page::Native);
            assert_eq!(d.client.sequence(), seq + 1);
            assert_eq!(d.client.workspace.note.text(), draft);
            d.paint();
            let stale = Frame {
                epoch: seq.into(),
                event: Event::Touch(140, 335),
            };
            assert_eq!(d.client.event(stale, d.clock + 2), Err(Error::Stale));
            assert_eq!(
                d.client
                    .autosave(d.clock + 600, |_| panic!("implicit retry")),
                Ok(false)
            );
            d.clock += 601;
            let close = Frame {
                epoch: d.client.sequence().into(),
                event: Event::Stop,
            };
            let change = d.client.event(close, d.clock).unwrap();
            assert_eq!(change, Change::Finish);
            assert_eq!(
                d.client.checkpoint(change, |_| panic!("offline retry")),
                Err(Failure::Offline)
            );
            assert_eq!(d.client.workspace.note.text(), draft);
            // As on the board, present the unsaved state before a new key.
            d.paint();
            d.step(Event::Text(TOUCH, "again"));
            assert!(d.client.workspace.note.text().contains("again"));
            assert!(d.client.workspace.note.dirty());
        });
    }
}

#[test]
fn cursor_damage_never_reopens_an_expired_picture_and_scaling_rebuilds_both_edges() {
    interact(Cpu::X64, |d| {
        d.begin(Item::Card, false);
        d.step(Event::Text(TOUCH, "Fire"));
        assert!(d.damage.pixels() < d.client.screen().w * d.client.screen().h / 2);
        d.step(Event::Change(Device::Dock(EXTERNAL, KEYBOARD | POINTER)));
        assert_eq!(d.damage.pixels(), 640 * 480);
        for scale in [110, 125, 100] {
            d.step(Event::Scale(scale));
            let s = d.client.screen();
            assert_eq!(d.damage.pixels(), s.w * s.h);
            for (x, y) in [
                (0, 0),
                (639, 479),
                (327, 284),
                (9, 472),
                (637, 2),
                (36, 42),
                (537, 342),
            ] {
                d.step(Event::Pointer(x, y));
                assert!(d.damage.pixels() <= 2 * 24 * 28);
            }
            d.step(Event::Pointer(537, 342));
            assert!(d.damage.regions().is_empty());
            d.step(Event::Text(KEYBOARD, "!"));
            assert!(d.damage.pixels() < s.w * s.h);
        }
        let old = d.client.portal.command(Action::Finish);
        d.client
            .portal
            .catalog()
            .revoke(old.invocation, Rights::VIEW)
            .unwrap();
        assert!(d.client.refresh(&mut d.buffer).is_err());
        d.client.problem(Error::Revoked);
        d.paint();
        assert_eq!(d.damage.pixels(), 640 * 480);
        assert_eq!(d.client.page(), Page::Problem(Error::Revoked));
    });
}

#[test]
fn console_draft_is_local_and_first_edit_also_updates_the_badge() {
    interact(Cpu::Arm64, |d| {
        d.begin(Item::Journal, true);
        let before = d.client.portal.exchanges();
        for text in ["É", "cho", " ", "✓"] {
            d.step(Event::Text(TOUCH, text));
            let window = d.client.window().unwrap();
            let entry = window.field();
            if text == "É" {
                assert_eq!(d.damage.regions(), &[window.badge(), entry]);
            } else {
                assert_eq!(d.damage.regions(), &[entry]);
            }
        }
        assert_eq!(d.client.portal.exchanges(), before);
        d.discard();
        assert!(d.client.draft().is_empty());
    });
}

#[test]
fn asynchronous_save_failure_replaces_the_previous_cursor_damage() {
    use crate::services::tree::Error as FileError;
    interact(Cpu::X64, |d| {
        d.begin(Item::Trail, false);
        d.close();
        d.pick(Target::Native(App::Notes));
        d.step(Event::Text(TOUCH, "Tide"));
        d.step(Event::Change(Device::Dock(EXTERNAL, KEYBOARD | POINTER)));
        d.step(Event::Pointer(8, 12));
        assert!(d.damage.pixels() < 2000);
        d.clock += 500;
        assert_eq!(
            d.client.autosave(d.clock, |_| Err(FileError::Uncertain)),
            Ok(true)
        );
        d.paint();
        assert_eq!(d.damage.pixels(), 640 * 480);
        assert!(d.client.workspace.dirty() && d.client.workspace.save_error.is_some());
    });
}

impl Display<'_, '_, '_> {
    fn open_entry(&mut self) {
        use crate::services::keyboard::Return;
        let window = self.client.window().unwrap();
        let (field, primary) = if self.client.portal.picture().unwrap().state().is_none() {
            let surface = &self.client.portal.picture().unwrap().controls;
            let id = surface
                .nodes()
                .iter()
                .find(|n| n.role == Role::Edit)
                .unwrap()
                .id;
            let layout = Layout::new(window, surface, 0, true).unwrap();
            (
                layout.find(id).unwrap().area.clip(window.viewport),
                Return::Done,
            )
        } else {
            (window.field(), Return::Send)
        };
        assert!(!field.empty());
        self.tap(field);
        assert_eq!(self.client.keyboard(), Some((Default::default(), primary)));
        let open = self.client.window().unwrap();
        let keys = crate::services::keyboard::bounds(window.screen);
        assert_eq!(open.nav.bottom(), keys.y);
        assert!(open.content.bottom() <= open.nav.y);
        assert!(open.cover.empty());
        if primary == Return::Done {
            let surface = &self.client.portal.picture().unwrap().controls;
            let area = Layout::new(open, surface, 0, true)
                .unwrap()
                .find(surface.focus)
                .unwrap()
                .area;
            assert_eq!(area.clip(open.viewport), area);
        } else {
            assert_eq!(open.field().clip(open.viewport), open.field());
        }
    }
    fn type_key(&mut self, key: crate::services::ui::Action) {
        let (page, primary) = self.client.keyboard().expect("keyboard dismissed");
        let mut bounds = None;
        let keys = crate::services::keyboard::bounds(self.client.screen());
        page.visit(keys, primary, |n| {
            if n.action == key {
                assert!(bounds.is_none());
                bounds = Some(n.bounds);
            }
        });
        self.tap(bounds.expect("key not on current page"));
    }
}

#[test]
fn activity_touch_entry_is_scoped_to_an_enabled_recipient_and_never_implies_save() {
    use crate::services::ui::Action::{Erase, Key, Layer, Shift, Submit};
    for cpu in CPUS {
        for direct in [false, true] {
            interact(cpu, move |d| {
                let note = d.client.workspace.note.text().to_owned();
                d.begin(Item::Card, direct);
                d.step(Event::Scale(125));
                d.open_entry();
                for action in [Shift, Key('C'), Key('a'), Key('f'), Layer, Shift, Key('é')] {
                    d.type_key(action);
                }
                assert_eq!(d.label(2), "Café");
                d.step(Event::Text(TOUCH, "e\u{301}"));
                d.type_key(Erase);
                assert_eq!(d.label(2), "Café");
                let n = d.client.portal.exchanges();
                d.type_key(Submit);
                assert_eq!(d.client.portal.exchanges(), n);
                assert_eq!(d.client.keyboard(), None);
                assert_eq!(d.label(1), "One thing to remember");
                d.open_entry();
                d.type_key(Layer);
                d.tap(d.client.window().unwrap().back);
                assert_eq!(d.client.keyboard(), None);
                assert_eq!(d.label(2), "Café");
                d.open_entry();
                d.type_key(Shift);
                d.step(Event::Change(Device::Dock(EXTERNAL, KEYBOARD | POINTER)));
                assert_eq!(d.client.keyboard(), None);
                assert_eq!(d.label(2), "Café");
                d.step(Event::Text(KEYBOARD, " 2"));
                d.step(Event::Change(Device::Undock(2, TOUCH)));
                assert_eq!(d.label(2), "Café 2");
                d.open_entry();
                d.tap(d.client.window().unwrap().pause);
                assert_eq!(d.client.keyboard(), None);
                assert_ne!(d.client.portal.phase(), Phase::Foreground);
                d.tap(d.client.window().unwrap().pause);
                assert_eq!(d.label(2), "Café 2");
                d.discard();
                d.begin(Item::Card, !direct);
                assert!(d.label(2).is_empty());
                d.open_entry();
                d.type_key(Key('x'));
                d.type_key(Submit);
                d.button();
                assert_eq!(d.label(1), "Saved card");
                d.close();
                d.begin(Item::Card, direct);
                assert_eq!(d.label(2), "x");
                d.open_entry();
                d.type_key(Key('y'));
                d.clock += 60001;
                assert!(d.client.tick(d.clock).unwrap());
                assert_eq!(d.client.keyboard(), None);
                assert_eq!(d.client.page(), Page::Library);
                d.paint();
                d.begin(Item::Card, !direct);
                assert_eq!(d.label(2), "x");
                d.close();
                assert_eq!(d.client.workspace.note.text(), note);
            });
        }
    }
}

#[test]
fn terminal_taps_remain_local_until_one_line_is_sent_and_retirement_drops_a_draft() {
    use crate::services::ui::Action::{Erase, Key, Keyboard, Layer, Shift, Submit};
    for cpu in CPUS {
        for direct in [false, true] {
            interact(cpu, move |d| {
                d.begin(Item::Journal, direct);
                d.step(Event::Scale(125));
                let before = d.client.portal.exchanges();
                d.open_entry();
                for action in [
                    Shift,
                    Key('H'),
                    Key('i'),
                    Layer,
                    Key('!'),
                    Key('!'),
                    Erase,
                    Keyboard,
                ] {
                    d.type_key(action);
                }
                assert_eq!(d.client.keyboard(), None);
                assert_eq!(d.client.portal.exchanges(), before);
                assert_eq!(d.client.draft(), "Hi!");
                d.open_entry();
                d.step(Event::Change(Device::Dock(EXTERNAL, KEYBOARD | POINTER)));
                d.step(Event::Text(KEYBOARD, " 1"));
                assert_eq!(d.client.keyboard(), None);
                assert_eq!(d.client.draft(), "Hi! 1");
                d.step(Event::Change(Device::Undock(2, TOUCH)));
                d.open_entry();
                d.type_key(Submit);
                assert_eq!(d.client.keyboard(), None);
                assert!(d.client.draft().is_empty());
                assert_eq!(
                    d.client.portal.picture().unwrap().stdout(),
                    b"Field journal\n> Hi! 1\nSaved\n> "
                );
                d.open_entry();
                d.type_key(Key('z'));
                d.discard();
                assert_eq!(d.client.keyboard(), None);
                assert!(d.client.draft().is_empty());
                d.begin(Item::Journal, !direct);
                assert_eq!(
                    d.client.portal.picture().unwrap().stdout(),
                    b"Field journal\nHi! 1\n> "
                );
                d.close();
                d.pick(Target::Package(Item::Journal));
                d.pick(Target::Toggle(Rights::DOCUMENT));
                d.pick(Target::Confirm);
                assert_eq!(
                    d.client.portal.picture().unwrap().state(),
                    Some(State::Exit(23))
                );
                d.tap(d.client.window().unwrap().field());
                assert_eq!(d.client.keyboard(), None);
                d.tap(d.client.window().unwrap().pause);
                assert_eq!(d.client.page(), Page::Library);
            });
        }
    }
}

#[test]
fn trusted_profile_selection_keeps_storage_and_version_floors_separate() {
    use crate::drawer::{Panel, Profile};
    for cpu in CPUS {
        interact(cpu, move |d| {
            let note = d.client.workspace.note.text().to_owned();
            let initial = d.client.portal.session();
            assert_eq!(d.client.profile(), Some(Profile::Personal));
            d.pick(Target::Profiles);
            assert_eq!(d.client.drawer().unwrap().panel, Some(Panel::Profiles));
            d.pick(Target::Choose(Profile::Personal));
            assert_eq!(initial, d.client.portal.session());
            d.begin(Item::Trail, false);
            d.button();
            d.tap(d.client.window().unwrap().badge());
            d.pick(Target::Confirm);
            assert_eq!(d.client.active().unwrap().item, Item::Update);
            d.button();
            assert_eq!(d.label(2), "3");
            d.close();
            let before = d.client.portal.exchanges();
            d.pick(Target::Profiles);
            d.pick(Target::Choose(Profile::Work));
            assert_eq!(d.client.profile(), Some(Profile::Work));
            assert_ne!(d.client.portal.session(), initial);
            assert_eq!(before, d.client.portal.exchanges());
            d.pick(Target::Package(Item::Trail));
            d.pick(Target::Toggle(Rights::COARSE));
            d.pick(Target::Route);
            d.pick(Target::Confirm);
            assert_eq!(d.client.active().unwrap().item, Item::Trail);
            assert_eq!(d.label(2), "0");
            assert_ne!(d.label(4), "Approximate location available");
            d.button();
            assert_eq!(d.label(2), "1");
            d.close();
            d.step(Event::Change(Device::Dock(EXTERNAL, KEYBOARD | POINTER)));
            d.step(Event::Key(20));
            d.step(Event::Key(3));
            d.step(Event::Key(1));
            assert_eq!(d.client.profile(), Some(Profile::Personal));
            assert_ne!(initial, d.client.portal.session());
            d.pick(Target::Package(Item::Trail));
            d.pick(Target::Confirm);
            assert_eq!(d.client.active().unwrap().item, Item::Update);
            assert!(!d.client.access().allows(Rights::COARSE));
            assert_eq!(d.label(2), "3");
            d.close();
            d.pick(Target::Profiles);
            d.pick(Target::Choose(Profile::Work));
            d.begin(Item::Trail, false);
            assert_eq!(d.label(2), "1");
            d.close();
            d.pick(Target::Native(App::Notes));
            assert_eq!(d.client.workspace.note.text(), note);
        });
    }
}

#[test]
fn consent_does_not_cross_an_external_switch_or_reunlock() {
    use crate::drawer::Profile;
    for profile in [Profile::Personal, Profile::Work] {
        interact(Cpu::Arm64, move |d| {
            d.pick(Target::Package(Item::Card));
            let drawer = d.client.drawer().unwrap();
            let (x, y) = drawer
                .controls()
                .iter()
                .find(|v| v.target == Target::Confirm)
                .unwrap()
                .area
                .center();
            let event = Frame {
                epoch: d.client.sequence().into(),
                event: Event::Touch(x as u16, y as u16),
            };
            let before = d.client.portal.exchanges();
            d.client.portal.catalog().account(profile.slot()).unwrap();
            assert!(d.client.refresh(&mut d.buffer).is_err());
            assert_eq!(d.client.event(event, d.clock), Err(Error::Stale));
            d.paint();
            assert_eq!(d.client.portal.exchanges(), before);
            assert_eq!(d.client.profile(), Some(profile));
            assert_eq!(d.client.page(), Page::Library);
            d.begin(Item::Card, false);
            d.close();
        });
    }
}

#[test]
fn access_is_trusted_and_can_discard_unsent_work_without_app_input() {
    use crate::drawer::{Access, Panel};
    for cpu in CPUS {
        for direct in [false, true] {
            interact(cpu, move |d| {
                d.begin(Item::Journal, direct);
                d.step(Event::Scale(125));
                d.open_entry();
                d.step(Event::Text(TOUCH, "Unsent"));
                let calls = d.client.portal.exchanges();
                d.tap(d.client.window().unwrap().access());
                assert_eq!(d.client.keyboard(), None);
                assert_eq!(
                    d.client.drawer().unwrap().panel,
                    Some(Panel::Access(Access {
                        item: Item::Journal,
                        cpu,
                        version: 1,
                        route: if direct {
                            Route::Direct
                        } else {
                            Route::Adapted
                        },
                        rights: Rights::VIEW.with(Rights::DOCUMENT),
                    }))
                );
                assert_eq!(d.step(Event::Text(TOUCH, "Other")), Change::Ignored);
                d.pick(Target::Cancel);
                assert_eq!(d.client.portal.exchanges(), calls);
                assert_eq!(d.client.draft(), "Unsent");
                d.tap(d.client.window().unwrap().access());
                d.step(Event::Change(Device::Dock(EXTERNAL, KEYBOARD | POINTER)));
                assert_eq!(d.client.page(), Page::Access);
                d.step(Event::Key(2));
                assert_eq!(d.client.draft(), "Unsent");
                d.step(Event::Key(19));
                assert_eq!(d.client.portal.phase(), Phase::Paused);
                let stale = d
                    .client
                    .portal
                    .command(Action::Resume(crate::contract::view::Orientation::Portrait));
                d.step(Event::Key(20));
                d.step(Event::Key(4));
                d.step(Event::Key(1));
                assert_eq!(d.client.page(), Page::Library);
                assert!(d.client.draft().is_empty());
                assert_eq!(d.client.access(), Rights::NONE);
                assert_eq!(d.client.portal.deliver(stale), Err(Error::Stale));
                d.begin(Item::Journal, !direct);
                assert_eq!(
                    d.client.portal.picture().unwrap().stdout(),
                    b"Field journal\n> "
                );
                d.close();
            });
        }
    }
}

#[test]
fn expiry_or_loss_of_one_grant_drops_a_panel_and_an_unsaved_activity() {
    for reason in [0, 1, 2] {
        interact(Cpu::X64, move |d| {
            d.begin(Item::Card, false);
            d.step(Event::Text(TOUCH, "Private"));
            d.tap(d.client.window().unwrap().access());
            let command = d.client.portal.command(Action::Finish);
            assert_eq!(d.client.page(), Page::Access);
            match reason {
                0 => d.clock += 60001,
                1 => {
                    d.client
                        .portal
                        .catalog()
                        .revoke(command.invocation, Rights::DOCUMENT)
                        .unwrap();
                    // A private snapshot cannot be taken back from a live worker.
                    // Its invocation is already stale before the next shell tick.
                    assert!(d.client.portal.catalog().invocation().is_none());
                    assert_eq!(d.client.refresh(&mut d.buffer).err(), Some(Error::Stale));
                }
                _ => d.client.portal.catalog().account(2).unwrap(),
            }
            assert!(d.client.tick(d.clock).unwrap());
            d.paint();
            assert_eq!(d.client.page(), Page::Library);
            assert_eq!(d.client.portal.deliver(command), Err(Error::Stale));
            assert!(d.client.portal.picture().is_err());
            d.begin(Item::Card, true);
            assert_eq!(d.label(2), "");
            d.close();
        });
    }
}

#[test]
fn external_session_change_repaints_shared_native_and_problem_pages() {
    for slot in [0, 2] {
        for pending in [false, true] {
            interact(Cpu::Arm64, move |d| {
                d.pick(Target::Native(App::Notes));
                if pending {
                    d.step(Event::Text(TOUCH, "Keep draft"));
                } else {
                    d.client.workspace.save(|_| Ok(())).unwrap();
                    d.paint();
                }
                let input = Event::Text(TOUCH, "x");
                let epoch = d.client.sequence().into();
                let old = d.client.workspace.continuity();
                d.client.portal.catalog().account(slot).unwrap();
                assert!(d.client.tick(d.clock).unwrap());
                assert!(!d.client.tick(d.clock).unwrap());
                assert_eq!(d.client.page(), Page::Native);
                assert_eq!(d.client.workspace.continuity(), old);
                d.paint();
                assert_eq!(d.damage.pixels(), 320 * 480);
                assert_eq!(
                    d.client.event(
                        Frame {
                            epoch,
                            event: input
                        },
                        d.clock
                    ),
                    Err(Error::Stale)
                );
                d.step(input);
                assert!(d.client.workspace.note.text().starts_with(if pending {
                    "Keep draftx"
                } else {
                    "x"
                }));
                d.client.problem(Error::Denied);
                d.paint();
                let before = d.client.sequence();
                d.client.portal.catalog().account(slot).unwrap();
                let input = Event::Touch(160, 100);
                assert_eq!(
                    d.client.event(
                        Frame {
                            epoch: before.into(),
                            event: input
                        },
                        d.clock
                    ),
                    Err(Error::Stale)
                );
                assert_eq!(d.client.sequence(), before + 1);
                assert_eq!(d.client.page(), Page::Problem(Error::Denied));
                d.paint();
                d.step(input);
                assert_eq!(d.client.page(), Page::Library);
                // The stale tap never reached the worker. A fresh
                // selection still opens under the new session.
                assert_eq!(d.client.portal.exchanges(), 0);
                d.begin(Item::Card, false);
                d.close();
            });
        }
    }
}

#[test]
fn queued_notices_never_paint_over_a_decision_even_after_resize() {
    use crate::contract::bridge::Bridge;
    for update in [true, false] {
        interact(Cpu::Arm64, move |d| {
            d.pick(Target::Package(Item::Trail));
            d.pick(Target::Toggle(Rights::NOTIFY));
            d.pick(Target::Confirm);
            let window = d.client.window().unwrap();
            d.tap(if update {
                window.badge()
            } else {
                window.access()
            });
            let page = d.client.page();
            assert!(matches!(page, Page::Sheet(_) | Page::Access));
            let id = d.client.portal.command(Action::Finish).invocation;
            d.client
                .portal
                .catalog()
                .notify(id, 71, "Reminder", "Tomorrow")
                .unwrap();
            d.step(Event::Change(Device::Dock(EXTERNAL, KEYBOARD | POINTER)));
            d.step(Event::Scale(125));
            assert_eq!(d.client.page(), page);
            assert!(d.client.notice().is_none());
            d.pick(Target::Cancel);
            assert_eq!(d.client.page(), Page::Application);
            assert_eq!(d.client.notice(), Some(("Reminder", "Tomorrow")));
            d.step(Event::Change(Device::Undock(EXTERNAL.id, TOUCH)));
            assert_eq!(d.client.notice(), Some(("Reminder", "Tomorrow")));
            let calls = d.client.portal.exchanges();
            d.tap(d.client.window().unwrap().close);
            assert_eq!(calls, d.client.portal.exchanges());
            assert!(d.client.notice().is_none());
            assert_eq!(d.label(2), "0");
            d.close();
        });
    }
}

#[test]
fn held_native_presses_do_not_survive_account_changes_or_operate_grant_sheets() {
    use crate::services::display::{Phase as Motion, Point};
    for cpu in CPUS {
        interact(cpu, move |d| {
            d.pick(Target::Package(Item::Card));
            let drawer = d.client.drawer().unwrap();
            let (x, y) = drawer
                .controls()
                .iter()
                .find(|v| v.target == Target::Confirm)
                .unwrap()
                .area
                .center();
            let event = |phase, x, y| Event::Contact {
                device: TOUCH,
                slot: 0,
                phase,
                position: Point { x, y },
            };
            let exchanges = d.client.portal.exchanges();
            let page = d.client.page();
            for phase in [Motion::Down, Motion::Move, Motion::Up] {
                assert_eq!(d.step(event(phase, x as u16, y as u16)), Change::Ignored);
                assert_eq!(d.client.page(), page);
                assert_eq!(d.client.portal.exchanges(), exchanges);
                assert_eq!(d.client.active(), None);
            }
            d.pick(Target::Confirm);
            assert_eq!(d.client.page(), Page::Application);
            assert!(d.client.portal.exchanges() > exchanges);
            d.close();
            d.pick(Target::Native(App::Notes));
            let (x, y) = (93, 447);
            d.step(event(Motion::Down, x, y));
            d.client.portal.catalog().account(2).unwrap();
            assert!(d.client.tick(d.clock).unwrap());
            d.paint();
            d.step(event(Motion::Up, x, y));
            assert_eq!(d.client.workspace.app(), App::Notes);
            d.step(Event::Touch(x, y));
            assert_eq!(d.client.workspace.app(), App::Files);
        });
    }
}

#[test]
fn native_selection_recomposes_header_and_paste_does_not_follow_an_app_or_profile() {
    use crate::services::ui::Action as Note;
    interact(Cpu::Arm64, |d| {
        d.begin(Item::Card, false);
        d.close();
        d.pick(Target::Native(App::Notes));
        d.step(Event::Change(Device::Dock(EXTERNAL, KEYBOARD | POINTER)));
        for key in [27, 29, 10, 21, 30, 6, 7] {
            d.step(Event::Key(key));
        }
        assert!(d.client.workspace.has_copy());
        d.client.portal.catalog().account(2).unwrap();
        assert!(d.client.tick(d.clock).unwrap());
        d.paint();
        assert!(!d.client.workspace.has_copy());
        assert!(
            d.client
                .workspace
                .perform(Note::PasteText, d.clock)
                .is_err()
        );
        d.step(Event::Key(27));
        d.step(Event::Key(29));
        assert!(d.client.workspace.has_copy());
        let mut dock = None;
        crate::services::layout::Scene::new(d.client.workspace).visit(|c| {
            if c.node.action == Note::Applications {
                dock = Some(c.node.bounds);
            }
        });
        d.tap(dock.unwrap());
        assert_eq!(d.client.page(), Page::Library);
        assert!(!d.client.workspace.has_copy());
    });
}

#[test]
fn all_apps_opens_an_unmodified_compiled_program_and_reviews_its_update() {
    use crate::services::ui::Action::{Key, Submit};
    for cpu in CPUS {
        for direct in [false, true] {
            interact(cpu, move |d| {
                d.pick(Target::Browse);
                assert!(d.client.drawer().unwrap().all_apps);
                d.begin(Item::Sum, direct);
                assert_eq!(d.client.access(), Rights::VIEW);
                assert!(d.client.window().unwrap().upgrade);
                d.open_entry();
                d.type_key(Key('h'));
                assert!(!d.client.window().unwrap().upgrade);
                d.step(Event::Change(Device::Dock(EXTERNAL, KEYBOARD | POINTER)));
                d.step(Event::Key(8));
                assert_eq!(d.client.page(), Page::Application);
                assert_eq!(d.client.draft(), "h");
                let exchanges = d.client.portal.exchanges();
                d.step(Event::Key(18));
                assert_eq!(d.client.draft(), "h");
                assert_eq!(d.client.portal.exchanges(), exchanges);
                assert_eq!(
                    d.client.portal.picture().unwrap().state(),
                    Some(State::Input)
                );
                d.step(Event::Text(KEYBOARD, "ello"));
                d.step(Event::Key(1));
                let picture = d.client.portal.picture().unwrap();
                assert_eq!(picture.state(), Some(State::Exit(0)));
                assert_eq!(picture.stdout(), b"Text to check\n4F9F2CAB  005 bytes\n");
                assert!(picture.stderr().is_empty());
                assert!(!d.client.window().unwrap().upgrade);
                d.close();
                assert!(d.client.drawer().unwrap().all_apps);
                d.begin(Item::Sum, direct);
                d.tap(d.client.window().unwrap().badge());
                assert!(
                    matches!(d.client.page(),Page::Sheet(r) if r.update && r.rights==Rights::VIEW)
                );
                d.pick(Target::Cancel);
                assert_eq!(d.client.active().unwrap().item, Item::Sum);
                d.step(Event::Key(8));
                if !direct {
                    d.pick(Target::Route);
                }
                d.pick(Target::Confirm);
                assert_eq!(d.client.active().unwrap().item, Item::SumUpdate);
                assert_eq!(d.client.access(), Rights::VIEW);
                d.step(Event::Change(Device::Undock(2, TOUCH)));
                d.step(Event::Scale(125));
                d.open_entry();
                for ch in "hello".chars() {
                    d.type_key(Key(ch));
                }
                d.type_key(Submit);
                let expected = b"hello".iter().fold(0x12345678u32, |h, n| {
                    (h ^ u32::from(*n)).wrapping_mul(16_777_619)
                });
                let picture = d.client.portal.picture().unwrap();
                assert_eq!(picture.state(), Some(State::Exit(0)));
                assert_eq!(
                    picture.stdout(),
                    format!("Text to check\n{expected:08X}  005 bytes\n").as_bytes()
                );
                d.close();
                d.pick(Target::Package(Item::Sum));
                assert!(
                    matches!(d.client.page(),Page::Sheet(r) if !r.update&&r.start.item==Item::SumUpdate)
                );
                d.pick(Target::Cancel);
                assert_eq!(d.step(Event::Key(2)), Change::Ignored);
                assert!(d.client.drawer().unwrap().all_apps);
                d.step(Event::Change(Device::Dock(EXTERNAL, KEYBOARD | POINTER)));
                d.step(Event::Key(2));
                assert!(!d.client.drawer().unwrap().all_apps);
                d.step(Event::Key(21));
                assert!(d.client.drawer().unwrap().all_apps);
                d.pick(Target::Browse);
                d.pick(Target::Native(App::Notes));
                assert_eq!(d.client.page(), Page::Native);
            });
        }
    }
}

#[test]
fn shorter_display_reveals_keyboard_selection_and_switching_profile_resets_the_grid() {
    use crate::drawer::Profile;
    for cpu in CPUS {
        interact(cpu, move |d| {
            d.step(Event::Change(Device::Dock(EXTERNAL, KEYBOARD | POINTER)));
            let index = d
                .client
                .drawer()
                .unwrap()
                .controls()
                .iter()
                .position(|c| c.target == Target::Package(Item::Family))
                .unwrap();
            for _ in 0..=index {
                d.step(Event::Key(3));
            }
            assert!(!d.client.drawer().unwrap().all_apps);
            d.step(Event::Change(Device::Undock(2, TOUCH | KEYBOARD)));
            d.step(Event::Scale(125));
            assert!(d.client.drawer().unwrap().all_apps);
            d.step(Event::Key(1));
            assert!(matches!(d.client.page(),Page::Sheet(r) if r.start.item==Item::Family));
            d.pick(Target::Toggle(Rights::PROCESS));
            d.pick(Target::Confirm);
            assert_eq!(d.client.active().unwrap().item, Item::Family);
            assert_eq!(
                d.client.portal.picture().unwrap().state(),
                Some(State::Exit(0))
            );
            d.close();
            d.pick(Target::Profiles);
            d.pick(Target::Choose(Profile::Personal));
            assert!(d.client.drawer().unwrap().all_apps);
            d.pick(Target::Profiles);
            d.pick(Target::Choose(Profile::Work));
            assert!(!d.client.drawer().unwrap().all_apps);
        });
    }
}

impl Display<'_, '_, '_> {
    fn commit_trip(&mut self) {
        let w = self.client.window().unwrap();
        let s = &self.client.portal.picture().unwrap().controls;
        let id = s
            .nodes()
            .iter()
            .filter(|n| n.role == Role::Button)
            .nth(1)
            .unwrap()
            .id;
        let action = Layout::new(w, s, 0, true)
            .unwrap()
            .find(id)
            .unwrap()
            .area
            .clip(w.viewport);
        assert!(!action.empty());
        self.tap(action);
    }
    fn approve_upgrade(&mut self, next: Item, direct: bool) {
        let before = self.client.access();
        assert!(self.client.window().unwrap().upgrade);
        self.tap(self.client.window().unwrap().badge());
        assert!(
            matches!(self.client.page(), Page::Sheet(r) if r.start.item==next && r.update && r.rights==before)
        );
        if direct {
            self.pick(Target::Route);
        }
        self.pick(Target::Confirm);
        assert_eq!(self.client.page(), Page::Application);
        assert_eq!(self.client.active().unwrap().item, next);
        assert_eq!(self.client.access(), before);
    }
}
#[test]
fn waypoint_result_and_commit_survive_a_screen_change_and_two_releases() {
    use crate::contract::bridge::Unsupported;
    use crate::services::ui::Action::{Key, Submit};
    for cpu in CPUS {
        for direct in [false, true] {
            interact(cpu, move |d| {
                d.pick(Target::Browse);
                d.begin(Item::Waypoints, direct);
                assert!(d.client.window().unwrap().upgrade);
                d.open_entry();
                d.type_key(Key('a'));
                d.type_key(Submit);
                assert!(!d.client.window().unwrap().upgrade);
                let shell = d.client.portal.picture().unwrap();
                assert_eq!(shell.stats.timeline.unwrap().returns, 0);
                d.button();
                assert_eq!(d.label(1), "Edit destination");
                d.open_entry();
                d.type_key(Key('b'));
                assert_eq!(d.label(2), "ab");
                d.tap(d.client.window().unwrap().back);
                assert_eq!(d.label(2), "ab");
                assert!(d.client.keyboard().is_none());
                d.tap(d.client.window().unwrap().back);
                assert_eq!(d.label(1), "Next stop");
                assert_eq!(d.label(2), "a");
                assert_eq!(d.label(5), "Kept your draft");
                let history = d.client.portal.picture().unwrap().stats.timeline.unwrap();
                assert_eq!(history.delivered, Some((37, 0)));
                d.button();
                let previous = d.client.portal.command(Action::Event(Input::Back));
                d.step(Event::Change(Device::Dock(EXTERNAL, KEYBOARD | POINTER)));
                d.step(Event::Text(KEYBOARD, "2"));
                d.step(Event::Key(19));
                d.step(Event::Key(1));
                d.step(Event::Key(8));
                assert_eq!(d.client.page(), Page::Application);
                assert!(!d.client.window().unwrap().upgrade);
                assert_eq!(d.label(2), "a2");
                assert_eq!(d.client.portal.deliver(previous), Err(Error::Stale));
                assert_eq!(
                    d.client
                        .portal
                        .picture()
                        .unwrap()
                        .stats
                        .timeline
                        .unwrap()
                        .pending,
                    Some(37)
                );
                d.button();
                assert_eq!(d.label(5), "Stop updated");
                assert_eq!(d.label(2), "a2");
                assert!(!d.client.window().unwrap().upgrade);
                let start = crate::contract::protocol::Start {
                    item: Item::WayUpdate,
                    ..d.client.active().unwrap()
                };
                let seen = d.client.portal.exchanges();
                assert_eq!(
                    d.client.portal.update(start, Rights::VIEW),
                    Err(Error::State)
                );
                d.step(Event::Key(8));
                assert_eq!(d.client.portal.exchanges(), seen);
                d.commit_trip();
                assert_eq!(d.label(5), "Trip saved");
                d.approve_upgrade(Item::WayUpdate, !direct);
                assert_eq!(d.label(2), "a2");
                d.button();
                d.step(Event::Text(KEYBOARD, "3"));
                d.button();
                assert_eq!(d.label(5), "Stop confirmed");
                d.commit_trip();
                d.approve_upgrade(Item::WayProgress, false);
                assert_eq!(
                    d.client.portal.selected().unwrap().route,
                    Route::Fallback(Unsupported::ProgressIndicator)
                );
                assert!(!d.client.window().unwrap().upgrade);
                assert_eq!(d.label(2), "a23");
                d.step(Event::Change(Device::Undock(2, TOUCH)));
                d.step(Event::Scale(125));
                d.button();
                let picture = d.client.portal.picture().unwrap();
                assert!(
                    picture
                        .controls
                        .nodes()
                        .iter()
                        .any(|n| n.role == Role::Progress && n.value == 75)
                );
                d.tap(d.client.window().unwrap().back);
                assert_eq!(d.label(2), "a23");
                d.close();
                d.pick(Target::Package(Item::Waypoints));
                assert!(
                    matches!(d.client.page(),Page::Sheet(r) if r.start.item==Item::WayProgress&&!r.update)
                );
                d.pick(Target::Route);
                d.pick(Target::Confirm);
                assert_eq!(d.client.portal.selected().unwrap().route, Route::Direct);
                assert_eq!(d.label(2), "a23");
                d.close();
            });
        }
    }
}
#[test]
fn a_return_or_a_denied_save_cannot_advertise_a_safe_update() {
    for cpu in CPUS {
        interact(cpu, move |d| {
            d.pick(Target::Browse);
            d.pick(Target::Package(Item::Waypoints));
            d.pick(Target::Toggle(Rights::DOCUMENT));
            d.pick(Target::Confirm);
            assert_eq!(d.client.access(), Rights::VIEW);
            d.button();
            assert!(!d.client.window().unwrap().upgrade);
            d.step(Event::Text(TOUCH, "temporary"));
            d.button();
            assert_eq!(d.label(2), "temporary");
            d.commit_trip();
            assert_eq!(d.label(5), "Storage is off");
            assert!(!d.client.window().unwrap().upgrade);
            assert!(d.client.window().unwrap().unsaved);
            d.tap(d.client.window().unwrap().library);
            assert_eq!(d.client.page(), Page::Discard);
            d.pick(Target::Discard);
            d.begin(Item::Waypoints, true);
            assert_eq!(d.label(2), "");
            d.close();
        });
    }
}

#[test]
fn saved_then_changed_cannot_disappear_from_the_last_release_without_explicit_choice() {
    use crate::services::ui::Action::{Key, Submit};
    for cpu in CPUS {
        for direct in [false, true] {
            interact(cpu, move |d| {
                d.pick(Target::Browse);
                d.begin(Item::Waypoints, direct);
                d.approve_upgrade(Item::WayUpdate, direct);
                d.approve_upgrade(Item::WayProgress, direct);
                d.step(Event::Text(TOUCH, "Port"));
                d.commit_trip();
                assert_eq!(d.label(5), "Trip saved");
                assert!(!d.client.window().unwrap().unsaved);
                d.open_entry();
                d.type_key(Key('o'));
                d.type_key(Submit);
                assert_eq!(d.label(2), "Porto");
                assert!(d.client.window().unwrap().unsaved);
                d.tap(d.client.window().unwrap().back);
                assert_eq!(d.client.page(), Page::Discard);
                d.pick(Target::Cancel);
                assert_eq!(d.label(2), "Porto");
                d.step(Event::Change(Device::Dock(EXTERNAL, POINTER | KEYBOARD)));
                d.step(Event::Scale(125));
                d.step(Event::Key(19));
                d.step(Event::Key(2));
                assert_eq!(d.client.page(), Page::Discard);
                d.step(Event::Key(2));
                d.step(Event::Key(1));
                assert_eq!(d.label(2), "Porto");
                d.tap(d.client.window().unwrap().close);
                d.pick(Target::Discard);
                d.pick(Target::Package(Item::Waypoints));
                assert!(
                    matches!(d.client.page(),Page::Sheet(r) if !r.update && r.start.item==Item::WayProgress)
                );
                if !direct {
                    d.pick(Target::Route);
                }
                d.pick(Target::Confirm);
                assert_eq!(d.label(2), "Port");
                assert_eq!(d.client.active().unwrap().item, Item::WayProgress);
                d.step(Event::Text(KEYBOARD, "o"));
                d.tap(d.client.window().unwrap().library);
                assert_eq!(d.client.page(), Page::Discard);
                // Ending authority never waits for a destructive UI decision.
                let id = d.client.portal.command(Action::Finish).invocation;
                d.client.portal.catalog().revoke(id, Rights::VIEW).unwrap();
                assert!(d.client.tick(d.clock + 1).unwrap());
                d.paint();
                assert_eq!(d.client.page(), Page::Library);
                assert!(d.client.active().is_none());
            });
        }
    }
}
#[test]
fn both_editors_fit_all_logical_sizes_and_text_scales() {
    use crate::services::ui::{Preferences, Theme};
    use crate::surface::Window;
    for direct in [false, true] {
        for editions in [
            &[Item::Waypoints, Item::WayUpdate, Item::WayProgress][..],
            &[Item::Postcard, Item::PostPreview][..],
        ] {
            interact(Cpu::Arm64, move |d| {
                d.pick(Target::Browse);
                d.begin(editions[0], direct);
                for &item in editions {
                    if item != editions[0] {
                        d.approve_upgrade(item, direct);
                    }
                    for child in [false, true] {
                        if child {
                            d.button();
                        }
                        let route = d.client.portal.selected().unwrap().route;
                        for (width, height) in [
                            (256, 384),
                            (290, 436),
                            (320, 480),
                            (512, 384),
                            (581, 436),
                            (640, 480),
                        ] {
                            if width == 512 {
                                d.step(Event::Change(Device::Dock(EXTERNAL, KEYBOARD | POINTER)));
                            }
                            let surface = &d.client.portal.picture().unwrap().controls;
                            if editions[0] == Item::Postcard {
                                let title = match (child, width > height) {
                                    (false, false) => "A note from home",
                                    (false, true) => "Postcard studio",
                                    (true, false) => "Your postcard",
                                    (true, true) => "Preview postcard",
                                };
                                assert_eq!(surface.nodes()[1].text.as_str(), title);
                            }
                            for large_text in [false, true] {
                                for theme in [Theme::Paper, Theme::Contrast] {
                                    let prefs = Preferences {
                                        theme,
                                        large_text,
                                        ..Preferences::STANDARD
                                    };
                                    let w = Window::new(width, height, prefs, item, route).unwrap();
                                    let view = Layout::new(w, surface, 0, true).unwrap();
                                    assert_eq!(
                                        view.max_scroll, 0,
                                        "{width}x{height}, {item:?}, {route:?}, child {child}, large {large_text}"
                                    );
                                    for cell in view.cells() {
                                        let n = view.node(*cell);
                                        assert_eq!(cell.area.clip(w.viewport), cell.area, "{n:?}");
                                        if n.interactive() {
                                            assert!(cell.area.h >= 44);
                                        }
                                    }
                                }
                            }
                        }
                        d.step(Event::Change(Device::Undock(EXTERNAL.id, TOUCH)));
                    }
                    d.tap(d.client.window().unwrap().back);
                }
                d.close();
            });
        }
    }
}

#[test]
fn a_long_session_rejects_truncated_generations_and_hashes_past_the_serial_preview() {
    use crate::{monitor::Monitor, services::connector::parse};
    interact(Cpu::Arm64, |d| {
        let mut log = Monitor::new();
        d.begin(Item::Card, false);
        let old = parse(b"I\x01\x04oops").unwrap();
        while d.client.sequence() <= 513 {
            let generation = d.client.sequence();
            let observed = log.result().1;
            let (mark, _) = log.observe(&mut d.client).unwrap();
            assert_eq!(mark, 'C');
            assert_ne!(observed, log.result().1);
            if generation == 257 || generation == 513 {
                let count = d.client.portal.exchanges();
                assert_eq!(d.client.event(old, d.clock), Err(Error::Stale));
                assert_eq!(count, d.client.portal.exchanges());
                let mut bytes = [b'I' | 0x80, 0, 0, 0, 0, 8, 0, 0, 0, 0, 0, 0, 0, 0];
                bytes[1..5].copy_from_slice(&(generation as u32).to_le_bytes());
                bytes[6..].copy_from_slice(b"12345678");
                let frame = parse(&bytes).unwrap();
                assert_eq!(frame.epoch, generation);
                d.step(frame.event);
            } else {
                assert_eq!(d.step(Event::Pointer(0, 0)), Change::Ignored);
            }
        }
        assert_eq!(log.result().0, format!("{}+", "C".repeat(256)));
        assert_eq!(d.label(2), "1234567812345678");
        d.button();
        d.close();
        d.begin(Item::Card, true);
        assert_eq!(d.label(2), "1234567812345678");
        d.close();
        assert_eq!(d.step(Event::Stop), Change::Finish);
    });
}

#[test]
fn card_and_terminal_closure_require_discard_and_do_not_implicitly_submit() {
    for cpu in CPUS {
        for direct in [false, true] {
            interact(cpu, move |d| {
                for item in [Item::Card, Item::Journal, Item::Sum] {
                    if item == Item::Sum {
                        d.pick(Target::Browse);
                    }
                    d.begin(item, direct);
                    let revision = d.client.portal.picture().unwrap().stats.revision;
                    assert!(!d.client.window().unwrap().unsaved);
                    d.step(Event::Text(TOUCH, "Tea"));
                    assert!(d.client.window().unwrap().unsaved);
                    let inv = d.client.portal.command(Action::Finish).invocation;
                    for hit in 0..4 {
                        let before = d.client.portal.exchanges();
                        let w = d.client.window().unwrap();
                        match hit {
                            0 => d.tap(w.back),
                            1 => d.tap(w.close),
                            2 => d.tap(w.library),
                            _ => assert_eq!(d.step(Event::Stop), Change::View),
                        }
                        assert_eq!(d.client.page(), Page::Discard);
                        assert_eq!(d.client.portal.command(Action::Finish).invocation, inv);
                        assert_eq!(d.client.portal.exchanges(), before);
                        d.pick(Target::Cancel);
                        assert!(d.client.window().unwrap().unsaved);
                        assert_eq!(d.client.portal.picture().unwrap().stats.revision, revision);
                        if item == Item::Card {
                            assert_eq!(d.label(2), "Tea");
                        } else {
                            assert_eq!(d.client.draft(), "Tea");
                        }
                    }
                    d.tap(d.client.window().unwrap().pause);
                    d.tap(d.client.window().unwrap().close);
                    assert_eq!(d.client.page(), Page::Discard);
                    d.pick(Target::Cancel);
                    assert_eq!(d.client.portal.phase(), Phase::Paused);
                    d.tap(d.client.window().unwrap().pause);
                    assert!(d.client.window().unwrap().unsaved);
                    d.discard();
                    d.begin(item, !direct);
                    assert_eq!(d.client.portal.picture().unwrap().stats.revision, revision);
                    assert!(!d.client.window().unwrap().unsaved);
                    if item == Item::Card {
                        assert!(d.label(2).is_empty());
                    }
                    assert!(d.client.draft().is_empty());
                    d.close();
                }
            });
        }
    }
}

#[test]
fn card_permission_denial_and_reverting_to_the_last_saved_value() {
    for direct in [false, true] {
        interact(Cpu::X64, move |d| {
            d.begin(Item::Card, direct);
            d.step(Event::Text(TOUCH, "Lake"));
            d.button();
            d.tap(d.client.window().unwrap().back);
            d.step(Event::Change(Device::Dock(EXTERNAL, KEYBOARD | POINTER)));
            d.step(Event::Text(KEYBOARD, "s"));
            assert!(d.client.window().unwrap().unsaved);
            d.step(Event::Key(5));
            assert!(!d.client.window().unwrap().unsaved);
            d.close();
            d.pick(Target::Package(Item::Card));
            d.pick(Target::Toggle(Rights::DOCUMENT));
            if !direct {
                d.pick(Target::Route);
            }
            d.pick(Target::Confirm);
            assert!(d.label(2).is_empty());
            d.step(Event::Text(KEYBOARD, "Bay"));
            let revision = d.client.portal.picture().unwrap().stats.revision;
            d.button();
            assert_eq!(d.label(4), "Storage is off");
            assert_eq!(d.label(2), "Bay");
            assert!(d.client.window().unwrap().unsaved);
            assert_eq!(d.client.portal.picture().unwrap().stats.revision, revision);
            d.discard();
            d.begin(Item::Card, direct);
            assert_eq!(d.label(2), "Lake");
            d.close();
        });
    }
}

#[test]
fn native_shortcuts_edit_inline_by_cluster_and_never_copy_into_another_invocation() {
    use crate::surface::Span;
    for cpu in CPUS {
        for direct in [false, true] {
            interact(cpu, move |d| {
                d.step(Event::Change(Device::Dock(EXTERNAL, KEYBOARD | POINTER)));
                for item in [Item::Card, Item::Journal] {
                    let card = item == Item::Card;
                    let value = |d: &mut Display<'_, '_, '_>| -> String {
                        if card {
                            d.label(2)
                        } else {
                            d.client.draft().to_owned()
                        }
                    };
                    d.begin(item, direct);
                    d.step(Event::Key(30));
                    assert_eq!(value(d), "");
                    d.step(Event::Text(KEYBOARD, "A\u{301}B"));
                    let calls = d.client.portal.exchanges();
                    d.step(Event::Key(10));
                    d.step(Event::Key(21));
                    assert_eq!(
                        d.client.window().unwrap().selection.unwrap().span,
                        Span {
                            anchor: 3,
                            caret: 0
                        }
                    );
                    d.step(Event::Key(29));
                    assert_eq!(d.client.portal.exchanges(), calls);
                    d.step(Event::Scale(125));
                    d.step(Event::Key(19));
                    d.step(Event::Key(1));
                    d.step(Event::Text(KEYBOARD, "C"));
                    assert_eq!(value(d), "CB");
                    d.step(Event::Key(30));
                    assert_eq!(value(d), "CA\u{301}B");
                    d.step(Event::Key(14));
                    d.step(Event::Key(22));
                    d.step(Event::Key(28));
                    assert_eq!(value(d), "A\u{301}B");
                    d.step(Event::Key(15));
                    d.step(Event::Key(30));
                    assert_eq!(value(d), "A\u{301}BC");
                    d.step(Event::Key(14));
                    d.step(Event::Key(18));
                    assert_eq!(value(d), if card { "BC" } else { "A\u{301}BC" });
                    d.step(Event::Key(27));
                    d.step(Event::Key(29));
                    d.step(Event::Key(5));
                    assert_eq!(value(d), "");
                    assert!(!d.client.window().unwrap().unsaved);
                    d.close();
                    assert!(!d.client.workspace.has_copy());
                    d.step(Event::Scale(100));
                }
                d.begin(Item::Card, direct);
                d.step(Event::Key(30));
                assert_eq!(d.label(2), "");
                d.close();
            });
        }
    }
}

#[test]
fn a_failed_replacement_preserves_selection_and_the_entire_previous_buffer() {
    interact(Cpu::Arm64, |d| {
        d.step(Event::Change(Device::Dock(EXTERNAL, KEYBOARD | POINTER)));
        for item in [Item::Card, Item::Journal] {
            let is_card = item == Item::Card;
            let size = if is_card { 384 } else { 511 };
            let input = "X".repeat(size);
            d.begin(item, false);
            // Check the exact editing limit independently of packet segmentation.
            d.step(Event::Text(KEYBOARD, &input));
            d.step(Event::Key(21));
            let original = d.client.window().unwrap().selection;
            let calls = d.client.portal.exchanges();
            d.step(Event::Text(KEYBOARD, "é"));
            assert_eq!(d.client.portal.exchanges(), calls);
            assert_eq!(d.client.window().unwrap().selection, original);
            if is_card {
                assert_eq!(d.label(2), input);
            } else {
                assert_eq!(d.client.draft(), input);
            }
            d.step(Event::Key(21));
            d.step(Event::Text(KEYBOARD, "é"));
            let expected = format!("{}é", "X".repeat(size - 2));
            if is_card {
                assert_eq!(d.label(2), expected);
            } else {
                assert_eq!(d.client.draft(), expected);
            }
            d.discard();
        }
    });
}

#[test]
fn draft_selection_drags_are_local_across_device_and_scale_changes() {
    use crate::services::display::{Phase as Motion, Point};
    use crate::surface::Span;
    for direct in [false, true] {
        interact(Cpu::X64, move |d| {
            for item in [Item::Card, Item::Journal] {
                d.begin(item, direct);
                let card = item == Item::Card;
                let expected = |d: &mut Display<'_, '_, '_>| -> String {
                    if card {
                        d.label(2)
                    } else {
                        d.client.draft().to_owned()
                    }
                };
                d.step(Event::Text(TOUCH, "A\u{301}BCD"));
                d.open_entry();
                for (device, scale) in [(TOUCH, 100), (POINTER, 110), (TOUCH, 125)] {
                    let had = d.client.workspace.seat.inputs();
                    if had & device == 0 {
                        d.step(Event::Change(if device == TOUCH {
                            Device::Undock(EXTERNAL.id, TOUCH)
                        } else {
                            Device::Dock(EXTERNAL, POINTER | KEYBOARD)
                        }));
                    }
                    d.step(Event::Scale(scale));
                    let w = d.client.window().unwrap();
                    let line = if card {
                        let s = &d.client.portal.picture().unwrap().controls;
                        let layout = Layout::new(w, s, 0, true).unwrap();
                        let cell = layout.find(s.focus).unwrap();
                        cell.line(w.selection, layout.node(cell))
                    } else {
                        w.line(d.client.draft())
                    };
                    let seat = d.client.workspace.seat.active();
                    let position = |at: i32| Point {
                        x: seat.to_pixels((line.origin + at) as u16),
                        y: seat.to_pixels(line.rect.center().1 as u16),
                    };
                    let contact = |phase, x| Event::Contact {
                        device,
                        phase,
                        slot: 0,
                        position: position(x),
                    };
                    let original = d.client.portal.exchanges();
                    let end = line.face.measure("A\u{301}BC");
                    let begin = line.face.measure("A\u{301}");
                    d.step(contact(Motion::Down, end));
                    d.step(contact(Motion::Move, begin));
                    d.step(contact(Motion::Cancel, begin));
                    assert_eq!(
                        d.client.window().unwrap().selection.unwrap().span,
                        Span {
                            anchor: 5,
                            caret: 3
                        }
                    );
                    assert_eq!(d.client.portal.exchanges(), original);
                    assert_eq!(expected(d), "A\u{301}BCD");
                    assert_eq!(d.step(contact(Motion::Up, 0)), Change::Ignored);
                    if device == POINTER {
                        let pt = position(begin);
                        d.step(Event::Click(pt.x, pt.y));
                        assert_eq!(
                            d.client.window().unwrap().selection.unwrap().span,
                            Span::at(3)
                        );
                    }
                }
                d.step(Event::Text(TOUCH, "ß"));
                assert_eq!(expected(d), "A\u{301}ßD");
                d.discard();
                d.step(Event::Scale(100));
            }
        });
    }
}

#[test]
fn terminal_packet_budget_never_opens_an_unanswerable_prompt_or_submits() {
    use crate::services::connector::GENERATION_MAX;
    for dirty in [false, true] {
        interact(Cpu::Arm64, move |d| {
            d.begin(Item::Journal, false);
            if dirty {
                d.step(Event::Text(TOUCH, "No submit"));
            }
            let calls = d.client.portal.exchanges();
            d.client.advance_sequence_for_test(GENERATION_MAX);
            d.paint();
            let frame = Frame {
                event: Event::Stop,
                epoch: GENERATION_MAX,
            };
            if !dirty {
                assert_eq!(d.client.event(frame, d.clock), Ok(Change::Finish));
                assert_eq!(d.client.sequence(), GENERATION_MAX + 1);
            } else {
                assert_eq!(d.client.event(frame, d.clock), Err(Error::Budget));
                assert_eq!(d.client.page(), Page::Application);
                d.client.disconnected();
                d.paint();
                assert_eq!(d.client.page(), Page::Problem(Error::Interrupted));
                assert_eq!(d.client.draft(), "No submit");
                assert_eq!(d.client.portal.exchanges(), calls);
                assert_eq!(d.client.event(frame, d.clock), Err(Error::Budget));
                assert!(d.client.tick(d.clock + 60001).unwrap());
                assert!(d.client.draft().is_empty());
            }
        })
    }
}

#[test]
fn final_generation_cannot_require_another_decision() {
    use crate::services::connector::GENERATION_MAX;
    for close in [false, true] {
        interact(Cpu::Arm64, move |d| {
            d.begin(Item::Journal, false);
            d.step(Event::Text(TOUCH, "Not sent"));
            let calls = d.client.portal.exchanges();
            let epoch = GENERATION_MAX - 1;
            d.client.advance_sequence_for_test(epoch);
            d.paint();
            let (x, y) = d.client.window().unwrap().library.center();
            let event = if close {
                Event::Touch(x as u16, y as u16)
            } else {
                Event::Stop
            };
            assert_eq!(
                d.client.event(Frame { epoch, event }, d.clock),
                Err(Error::Budget)
            );
            assert!(d.client.exhausted());
            d.client.disconnected();
            d.paint();
            assert_eq!(d.client.page(), Page::Problem(Error::Interrupted));
            assert_eq!(d.client.draft(), "Not sent");
            assert_eq!(d.client.portal.exchanges(), calls);
            assert!(d.client.tick(d.clock + 60001).unwrap());
            assert!(d.client.draft().is_empty());
        });
    }
    interact(Cpu::X64, |d| {
        d.begin(Item::Journal, false);
        d.client.advance_sequence_for_test(GENERATION_MAX);
        d.paint();
        assert!(!d.client.exhausted());
        assert!(d.client.tick(d.clock + 60001).unwrap());
        assert!(d.client.exhausted());
        for epoch in [1, GENERATION_MAX - 1, GENERATION_MAX] {
            let packet = Frame {
                epoch,
                event: Event::Stop,
            };
            assert_eq!(d.client.event(packet, d.clock + 60001), Err(Error::Budget));
        }
        d.client.disconnected();
        d.paint();
        assert_eq!(d.client.page(), Page::Problem(Error::Interrupted));
    });
}

#[test]
fn a_terminal_undock_reconciles_the_physical_stride_before_reporting_failure() {
    use crate::services::connector::GENERATION_MAX;
    interact(Cpu::X64, |d| {
        d.begin(Item::Journal, false);
        d.step(Event::Text(TOUCH, "Never disclose"));
        d.step(Event::Change(Device::Dock(EXTERNAL, KEYBOARD | POINTER)));
        let epoch = GENERATION_MAX - 1;
        d.client.advance_sequence_for_test(epoch);
        d.paint();
        let mut width = d.client.workspace.seat.active().width;
        let frame = Frame {
            epoch,
            event: Event::Change(Device::Undock(EXTERNAL.id, TOUCH)),
        };
        let screen = &mut d.scan[..640 * 480];
        let outcome = d
            .client
            .scan_event(frame, d.clock, &mut d.buffer, |blank, next| {
                assert_eq!(width, 640);
                assert!(blank.iter().all(|&p| p == 0));
                screen.copy_from_slice(blank);
                width = next;
            });
        assert_eq!(outcome, Err(Error::Budget));
        assert_eq!(width, 320);
        assert_eq!(width, d.client.workspace.seat.active().width);
        d.client.disconnected();
        d.paint();
        assert_eq!(d.damage.pixels(), 320 * 480);
        assert_eq!(d.client.page(), Page::Problem(Error::Interrupted));
        assert_eq!(d.client.draft(), "Never disclose");
        assert!(d.scan[320 * 480..640 * 480].iter().all(|&p| p == 0));
        assert!(d.client.tick(d.clock + 60001).unwrap());
    });
}

#[test]
fn terminal_generation_never_opens_an_unanswerable_sheet() {
    use crate::services::connector::GENERATION_MAX;
    interact(Cpu::Arm64, |d| {
        d.begin(Item::Journal, false);
        d.close();
        let before = d.client.portal.exchanges();
        let epoch = GENERATION_MAX - 1;
        d.client.advance_sequence_for_test(epoch);
        d.paint();
        let drawer = d.client.drawer().unwrap();
        let (x, y) = drawer
            .controls()
            .iter()
            .find(|c| c.target == Target::Package(Item::Trail))
            .unwrap()
            .area
            .center();
        let frame = Frame {
            epoch,
            event: Event::Touch(x as u16, y as u16),
        };
        assert_eq!(d.client.event(frame, d.clock), Err(Error::Budget));
        assert!(d.client.exhausted());
        assert_eq!(d.client.portal.exchanges(), before);
        d.client.disconnected();
        d.paint();
        assert_eq!(d.client.page(), Page::Problem(Error::Interrupted));
    });
}

#[test]
fn a_pointer_uses_the_displayed_prefix_and_rechecks_the_visible_scroll_origin() {
    use crate::services::display::{Phase as Motion, Point};
    use crate::surface::Span;
    interact(Cpu::X64, |d| {
        d.step(Event::Change(Device::Dock(EXTERNAL, KEYBOARD | POINTER)));
        d.begin(Item::Card, false);
        let s = "1234567890 ".repeat(30);
        d.step(Event::Text(KEYBOARD, &s));
        d.step(Event::Key(3));
        let w = d.client.window().unwrap();
        let v = &d.client.portal.picture().unwrap().controls;
        let layout = Layout::new(w, v, 0, true).unwrap();
        let cell = layout.find(v.nodes()[2].id).unwrap();
        let x = (cell.area.x + 12) as u16;
        let y = cell.area.center().1 as u16;
        d.step(Event::Click(x, y));
        assert_eq!(
            d.client.window().unwrap().selection.unwrap().span,
            Span::at(0)
        );
        d.step(Event::Key(15));
        let motion = |phase, slot, x| Event::Contact {
            device: if slot == 0 { POINTER } else { TOUCH },
            slot,
            phase,
            position: Point { x, y },
        };
        let hit = |d: &mut Display<'_, '_, '_>, x: u16| {
            let w = d.client.window().unwrap();
            let v = &d.client.portal.picture().unwrap().controls;
            let layout = Layout::new(w, v, 0, true).unwrap();
            let cell = layout.find(v.nodes()[2].id).unwrap();
            cell.line(w.selection, &v.nodes()[2]).hit(&s, i32::from(x))
        };
        let start = hit(d, x);
        assert!(start > 0);
        d.step(motion(Motion::Down, 0, x));
        let after = hit(d, x);
        assert!(after < start);
        d.step(motion(Motion::Move, 0, x));
        assert_eq!(
            d.client.window().unwrap().selection.unwrap().span,
            Span {
                anchor: start,
                caret: after
            }
        );
        let end = hit(d, x + 30);
        d.step(motion(Motion::Up, 0, x + 30));
        assert_eq!(
            d.client.window().unwrap().selection.unwrap().span,
            Span {
                anchor: start,
                caret: end
            }
        );
        d.step(motion(Motion::Down, 0, x));
        let held = d.client.window().unwrap().selection;
        assert_eq!(d.step(motion(Motion::Down, 1, 2)), Change::Ignored);
        assert_eq!(d.step(motion(Motion::Up, 0, x + 80)), Change::Ignored);
        assert_eq!(held, d.client.window().unwrap().selection);
        assert_eq!(d.label(2), s);
        d.discard();
    });
}

#[test]
fn postcard_reflows_and_preserves_its_private_draft_through_upgrade_and_cancellation() {
    use crate::contract::bridge::Unsupported;
    for cpu in CPUS {
        for direct in [false, true] {
            interact(cpu, move |d| {
                d.pick(Target::Browse);
                d.begin(Item::Postcard, direct);
                let route = if direct {
                    Route::Direct
                } else {
                    Route::Adapted
                };
                assert_eq!(d.client.portal.selected().unwrap().route, route);
                assert_eq!(d.label(1), "A note from home");
                assert_eq!(d.label(2), "");
                assert_eq!(d.label(5), "Private · café");
                let previous = d.client.portal.command(Action::Event(Input::Back));
                d.step(Event::Text(TOUCH, "Day · 1"));
                assert!(!d.client.window().unwrap().upgrade);
                d.step(Event::Change(Device::Dock(EXTERNAL, KEYBOARD | POINTER)));
                assert_eq!(d.client.portal.deliver(previous), Err(Error::Stale));
                assert_eq!(d.label(1), "Postcard studio");
                assert_eq!(d.label(2), "Day · 1");
                assert_eq!(d.label(5), "Only on this device");
                let picture = d.client.portal.picture().unwrap();
                assert_eq!(picture.stats.timeline.unwrap().callbacks, 0);
                assert_eq!(
                    picture.controls.nodes()[2].hint.as_str(),
                    "Write your message here"
                );
                d.button();
                assert_eq!(d.label(1), "Preview postcard");
                d.step(Event::Text(KEYBOARD, " at sea"));
                d.tap(d.client.window().unwrap().pause);
                assert!(d.client.portal.picture().is_err());
                d.step(Event::Change(Device::Undock(EXTERNAL.id, TOUCH)));
                d.step(Event::Scale(125));
                assert!(d.client.portal.picture().is_err());
                d.tap(d.client.window().unwrap().pause);
                assert_eq!(d.label(1), "Your postcard");
                assert_eq!(d.label(2), "Day · 1 at sea");
                assert_eq!(
                    d.client
                        .portal
                        .picture()
                        .unwrap()
                        .stats
                        .timeline
                        .unwrap()
                        .pending,
                    Some(37)
                );
                d.button();
                assert_eq!(d.label(1), "A note from home");
                assert_eq!(d.label(2), "Day · 1 at sea");
                assert_eq!(d.label(5), "Changes kept");
                assert!(d.client.window().unwrap().unsaved);
                d.commit_trip();
                assert_eq!(d.label(5), "Draft saved");
                d.step(Event::Change(Device::Dock(EXTERNAL, KEYBOARD | POINTER)));
                assert_eq!(d.label(1), "Postcard studio");
                // An explicit setText resource assignment survives reflow.
                assert_eq!(d.label(5), "Draft saved");
                d.approve_upgrade(Item::PostPreview, false);
                assert_eq!(
                    d.client.portal.selected().unwrap().route,
                    Route::Fallback(Unsupported::ProgressIndicator)
                );
                assert_eq!(d.label(1), "Postcard studio");
                assert_eq!(d.label(2), "Day · 1 at sea");
                d.button();
                assert_eq!(d.label(1), "Preview postcard");
                let n = d.client.portal.picture().unwrap().controls.nodes()[3];
                assert_eq!((n.role, n.maximum, n.value), (Role::Busy, 0, 0));
                d.step(Event::Text(KEYBOARD, " cancel"));
                d.tap(d.client.window().unwrap().back);
                assert_eq!(d.label(2), "Day · 1 at sea");
                assert!(!d.client.window().unwrap().unsaved);
                assert_eq!(
                    d.client
                        .portal
                        .picture()
                        .unwrap()
                        .stats
                        .timeline
                        .unwrap()
                        .delivered,
                    Some((37, 0))
                );
                d.close();
                d.pick(Target::Package(Item::Postcard));
                assert!(
                    matches!(d.client.page(),Page::Sheet(r) if !r.update && r.start.item==Item::PostPreview)
                );
                d.pick(Target::Route);
                d.pick(Target::Confirm);
                assert_eq!(d.client.portal.selected().unwrap().route, Route::Direct);
                assert_eq!(d.label(2), "Day · 1 at sea");
                d.close();
            });
        }
    }
}

#[test]
fn postcard_denied_storage_and_other_apps_never_receive_a_commit() {
    for cpu in CPUS {
        interact(cpu, |d| {
            d.pick(Target::Browse);
            d.pick(Target::Package(Item::Postcard));
            d.pick(Target::Toggle(Rights::DOCUMENT));
            d.pick(Target::Confirm);
            d.step(Event::Text(TOUCH, "Private"));
            d.commit_trip();
            assert_eq!(d.label(5), "Storage is off");
            assert!(d.client.window().unwrap().unsaved);
            assert!(!d.client.window().unwrap().upgrade);
            d.discard();
            d.begin(Item::Postcard, true);
            assert_eq!(d.label(2), "");
            d.step(Event::Text(TOUCH, "Only us"));
            d.commit_trip();
            d.close();
            d.begin(Item::Waypoints, false);
            assert_eq!(d.label(2), "");
            d.step(Event::Text(TOUCH, "Station"));
            d.commit_trip();
            d.close();
            d.begin(Item::Postcard, false);
            assert_eq!(d.label(2), "Only us");
            d.close();
        });
    }
}

#[test]
fn local_selection_only_redraws_the_visible_field_until_content_or_focus_changes() {
    for direct in [false, true] {
        interact(Cpu::Arm64, move |d| {
            d.pick(Target::Browse);
            d.begin(Item::Postcard, direct);
            d.step(Event::Change(Device::Dock(EXTERNAL, KEYBOARD | POINTER)));
            for _ in 0..10 {
                d.step(Event::Text(KEYBOARD, "e\u{301}ire·"));
            }
            for scale in [110, 125, 100] {
                d.step(Event::Scale(scale));
                let w = d.client.window().unwrap();
                let s = &d.client.portal.picture().unwrap().controls;
                let field = Layout::new(w, s, 0, false)
                    .unwrap()
                    .find(s.focus)
                    .unwrap()
                    .area
                    .inset(12, 1);
                let sent = d.client.portal.exchanges();
                // Exercise both ends, both active edges, the scroll origin,
                // and collapsing a range that contains combining characters.
                for key in [
                    14, 21, 22, 22, 22, 21, 11, 25, 26, 10, 15, 11, 10, 21, 21, 21, 21, 10, 25, 27,
                    10, 10,
                ] {
                    d.step(Event::Key(key));
                    for &r in d.damage.regions() {
                        assert_eq!(r.clip(field), r, "{key}, {scale}, {field:?}");
                    }
                    assert!(d.damage.pixels() <= field.w * field.h);
                    if key == 22 {
                        assert!(d.damage.pixels() < 1024);
                    }
                }
                assert_eq!(d.client.portal.exchanges(), sent);
                assert!(d.damage.regions().is_empty());
                d.step(Event::Key(3));
                assert_eq!(d.damage.regions(), &[w.viewport]);
                d.step(Event::Key(4));
            }
            d.discard();
        });
    }
}

#[cfg(rar_pad)]
#[test]
fn retired_calculator_keeps_the_mixed_workspace_and_monitor_alive() {
    use crate::{monitor::Monitor, services::calc::Exchange};
    let missing: Exchange = |_| None;
    let stale: Exchange = |word| match word >> 8 {
        1 => Some([256, 0, 0, 0]),
        2 => Some([256 + 192, 49, 0, 0]),
        _ => panic!("retried retired channel"),
    };
    for (probe, second) in [(missing, false), (stale, true)] {
        for cpu in CPUS {
            interact(cpu, move |d| {
                let mut monitor = Monitor::new();
                d.client.workspace.pad.attach(probe).unwrap();
                let note = d.client.workspace.note.text().to_owned();
                d.pick(Target::Native(App::Calculator));
                assert_eq!(monitor.observe(&mut d.client).unwrap().0, 'N');
                if second {
                    assert_eq!(d.client.workspace.pad.display(), "0");
                    d.step(Event::Touch(50, 207));
                    assert_eq!(monitor.observe(&mut d.client).unwrap().0, 'N');
                }
                let w = &d.client.workspace;
                assert_eq!(w.pad.status(), "Unavailable");
                assert_eq!(w.pad.result(), None);
                assert_eq!(w.pad.display(), "");
                assert_eq!(w.pad.requests(), None);
                d.step(Event::Touch(26, 448));
                assert_eq!(d.client.workspace.app(), App::Notes);
                assert_eq!(d.client.workspace.note.text(), note);
                assert_eq!(monitor.observe(&mut d.client).unwrap().0, 'N');
                d.step(Event::Text(TOUCH, "OK"));
                assert!(d.client.workspace.dirty());
                d.client.checkpoint(Change::Save, |_| Ok(())).unwrap();
                assert!(!d.client.workspace.dirty());
                assert_eq!(d.client.portal.exchanges(), 0);
                d.step(Event::Touch(293, 448));
                d.begin(Item::Trail, second);
                d.close();
                d.pick(Target::Native(App::Notes));
                assert!(d.client.workspace.note.text().contains("OK"));
            });
        }
    }
}

#[path = "handoff.rs"]
mod handoff;

#[path = "location_ui.rs"]
mod location_ui;

#[path = "checklist_ui.rs"]
mod checklist_ui;

#[cfg(rar_seat)]
#[path = "seat_input.rs"]
mod seat_input;
