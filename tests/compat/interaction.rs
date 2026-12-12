//! Native frames through the same picker, portal, byte channel, broker,
//! actual models, native compositor and hit tests used at the board.
use super::{CPUS, Endpoint, Link, Memory, lab};
use crate::{
    contract::{
        Cpu, Error, Rights,
        bridge::Route,
        protocol::{Action, Item, State},
        view::{Input, Phase, Role},
    },
    drawer::Target,
    launch::{Change, Front, Page},
    services::{
        connector::{Event, Frame},
        display::{Change as Device, KEYBOARD, POINTER, TOUCH},
        font::Cache,
        ui::{App, Rect},
        workspace::{EXTERNAL, Workspace},
    },
    surface::Layout,
};

struct Display<'a, 'b, 'c> {
    client: Front<'a, 'b, Memory, Link<'c, Endpoint>>,
    pixels: Vec<u32>,
    cache: Cache,
    clock: u64,
}
fn interact(cpu: Cpu, work: impl FnOnce(&mut Display<'_, '_, '_>) + Send + 'static) {
    lab(move |p| {
        let mut storage = vec![0; 32768];
        let mut input = vec![0; 16384];
        let mut system = Workspace::sample(1, &mut storage, &mut input).unwrap();
        let mut display = Display {
            client: Front::new(&mut system, p, cpu),
            pixels: vec![0; 640 * 480 + 1],
            cache: Cache::new(),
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
        let len = (screen.w * screen.h) as usize;
        self.pixels.fill(u32::MAX);
        self.client
            .paint(&mut self.pixels, &mut self.cache)
            .unwrap();
        assert!(!self.pixels[..len].contains(&u32::MAX));
        assert_eq!(self.pixels[len], u32::MAX);
    }
    fn step(&mut self, event: Event<'_>) -> Change {
        let epoch = self.client.sequence().into();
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
                d.client
                    .checkpoint(change, |_| panic!("offline retry")),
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
