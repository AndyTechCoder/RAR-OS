//! Offline rendering of real app state. Synthetic permissions are isolated
//! to this host-only view inspection program. Guest proof uses the M7 broker.
#[allow(unused_attributes)]
#[path = "../../services/compat/lib.rs"]
pub mod contract;
pub use contract::{Error, Result, Rights, bridge, storage};
#[path = "../../services/adaptive/appview.rs"]
pub mod appview;
#[path = "../../services/adaptive/drawer.rs"]
pub mod drawer;
#[path = "host.rs"]
pub mod host;
#[path = "../../apps/compat/installed.rs"]
pub mod installed;
#[allow(dead_code, unused_attributes)]
#[path = "../../services/adaptive/lib.rs"]
pub mod services;
#[path = "../../services/adaptive/surface.rs"]
pub mod surface;
use appview::Content;
use contract::{
    Cpu, Text, android,
    bridge::{Preference, Route},
    linux,
    protocol::{Item, Start, State},
    signature::Publisher,
    view::Input,
};
use services::{
    font::Cache,
    ui::{Preferences, Theme},
};
use std::{cell::Cell, io::Write};
use surface::{Layout, Window};

fn paint(w: Window, content: Content<'_>) {
    let mut pixels = vec![0; (w.screen.w * w.screen.h) as usize];
    assert!(appview::draw(
        w,
        content,
        &mut pixels,
        &mut Cache::new(),
        w.screen
    ));
    let mut output = std::io::BufWriter::new(std::io::stdout().lock());
    write!(output, "P6\n{} {}\n255\n", w.screen.w, w.screen.h).unwrap();
    for p in pixels {
        output.write_all(&p.to_be_bytes()[1..]).unwrap();
    }
    output.flush().unwrap();
}
fn window(width: u16, theme: Theme, item: Item, route: Route) -> Window {
    Window::new(
        width,
        480,
        Preferences {
            theme,
            ..Preferences::STANDARD
        },
        item,
        route,
    )
    .unwrap()
}
fn main() {
    let grids = std::env::args().nth(2).as_deref() == Some("--grid");
    let trips = std::env::args().nth(2).as_deref() == Some("--trips");
    let cards = std::env::args().nth(2).as_deref() == Some("--cards");
    let rights = Cell::new(Rights::ALL);
    let pin = installed::pin().unwrap();
    let mut buf = [0; 16384];
    let mut side = [0; 1024];
    let mut space = vec![0; 163840];
    let mut cache = android::Plan::EMPTY;
    let mut dex = [0; 16384];
    let mut library = [0; 16384];
    for (item, preference) in [
        (Item::Trail, Preference::Automatic),
        (Item::Trail, Preference::Direct),
        (Item::Pages, Preference::Automatic),
        (Item::Card, Preference::Automatic),
        (Item::Journal, Preference::Automatic),
        (Item::Coast, Preference::Automatic),
        (Item::Waypoints, Preference::Automatic),
        (Item::WayUpdate, Preference::Direct),
        (Item::WayProgress, Preference::Automatic),
        (Item::Postcard, Preference::Automatic),
        (Item::Postcard, Preference::Direct),
        (Item::PostPreview, Preference::Automatic),
    ] {
        if cards != matches!(item, Item::Postcard | Item::PostPreview) {
            continue;
        }
        if trips != matches!(item, Item::Waypoints | Item::WayUpdate | Item::WayProgress) {
            continue;
        }
        if grids {
            break;
        }
        let start = Start {
            cpu: Cpu::Arm64,
            preference,
            item,
        };
        let data = installed::fetch(start, &mut buf, &mut side).unwrap();
        let mut host = host::Host::new(&rights);
        if let Some(sig) = data.signature {
            let mut leaf = [0; 1024];
            let key = Publisher::open(installed::leaf(&mut leaf).unwrap(), &pin).unwrap();
            let program = linux::Program::admit(data.original, sig, &key).unwrap();
            let mut p = program
                .start(preference, &mut host, &mut space, None, linux::Limits::MAX)
                .unwrap();
            for (i, (width, theme)) in [(320, Theme::Paper), (640, Theme::Ink)]
                .into_iter()
                .enumerate()
            {
                if i == 1 {
                    p.input(if item == Item::Journal {
                        b"Clear skies\n"
                    } else {
                        b"n"
                    })
                    .unwrap();
                }
                while p.pump(131072).unwrap() == linux::Status::Running {}
                let tty = p.terminal();
                let body = if let Some(bytes) = tty.screen() {
                    Content::Bitmap(bytes)
                } else {
                    Content::Console {
                        state: State::Input,
                        stdout: tty.stdout(),
                        stderr: tty.stderr(),
                        draft: "Daybreak",
                    }
                };
                paint(window(width, theme, item, p.route()), body);
            }
        } else {
            let app =
                android::Program::admit(data.original, &pin, start.cpu, &mut dex, &mut library)
                    .unwrap();
            let mut a = app
                .start(
                    preference,
                    &mut host,
                    &mut space,
                    &mut cache,
                    android::Limits::MAX,
                )
                .unwrap();
            if trips || cards {
                for top in [true, false] {
                    let s = a.view();
                    if top {
                        a.deliver(
                            s.event(Input::Replace(s.focus, Text::new("Old harbour").unwrap())),
                        )
                        .unwrap();
                    } else {
                        let button = s
                            .nodes()
                            .iter()
                            .find(|n| n.role == contract::view::Role::Button)
                            .unwrap();
                        a.deliver(s.event(Input::Activate(button.id))).unwrap();
                    }
                    for (width, height, theme) in [
                        (320, 480, Theme::Paper),
                        (640, 480, Theme::Ink),
                        (256, 384, Theme::Contrast),
                        (512, 384, Theme::Paper),
                        (581, 436, Theme::Ink),
                    ] {
                        a.resize_to(contract::view::Orientation::from_size(width, height))
                            .unwrap();
                        let mut w = Window::new(
                            width,
                            height,
                            Preferences {
                                theme,
                                large_text: matches!(width, 256 | 512 | 581),
                                ..Preferences::STANDARD
                            },
                            item,
                            a.route(),
                        )
                        .unwrap();
                        w.upgrade = false;
                        let layout = Layout::new(w, a.view(), 0, true).unwrap();
                        assert_eq!(
                            layout.max_scroll, 0,
                            "{width}x{height}, {item:?}, top {top}"
                        );
                        paint(w, Content::Controls(&layout));
                    }
                }
                continue;
            }
            if item == Item::Card {
                a.deliver(a.view().event(Input::Replace(
                    a.view().focus,
                    Text::new("Meet at the café").unwrap(),
                )))
                .unwrap();
            } else {
                for _ in 0..if item == Item::Pages { 7 } else { 1 } {
                    a.deliver(a.view().event(Input::Activate(a.view().focus)))
                        .unwrap();
                }
            }
            for (width, theme) in [(320, Theme::Paper), (640, Theme::Ink)] {
                let w = window(width, theme, item, a.route());
                let layout = Layout::new(w, a.view(), 0, true).unwrap();
                paint(w, Content::Controls(&layout));
            }
        }
    }
    if trips {
        return;
    }
    for (width, height, theme) in [
        (320, 480, Theme::Paper),
        (640, 480, Theme::Ink),
        (256, 384, Theme::Contrast),
    ] {
        let start = Start {
            cpu: Cpu::Arm64,
            item: Item::Trail,
            preference: Preference::Automatic,
        };
        let request = Rights::VIEW
            .with(Rights::DOCUMENT)
            .with(Rights::COARSE)
            .with(Rights::NOTIFY);
        use drawer::{Access, Panel, Profile};
        for (review, panel) in [
            (None, None),
            (
                Some(drawer::Review::new(start, Route::Adapted, request, None).unwrap()),
                None,
            ),
            (None, Some(Panel::Profiles)),
            (
                None,
                Some(Panel::Access(Access {
                    item: start.item,
                    version: 1,
                    cpu: start.cpu,
                    route: Route::Adapted,
                    rights: request,
                })),
            ),
        ] {
            if (grids || cards) && (panel.is_some() || review.is_some()) {
                continue;
            }
            let mut pixels = vec![0; usize::from(width) * usize::from(height)];
            let prefs = Preferences {
                theme,
                large_text: width == 256,
                ..Preferences::STANDARD
            };
            let ui = drawer::Drawer::new(width, height, prefs, review)
                .unwrap()
                .catalog(grids || cards)
                .unwrap()
                .bind(Some(Profile::Personal), panel)
                .unwrap();
            let mut cache = Cache::new();
            let mut c =
                services::paint::Canvas::new(&mut pixels, width, height, &mut cache).unwrap();
            ui.draw(&mut c, None);
            let mut output = std::io::BufWriter::new(std::io::stdout().lock());
            write!(output, "P6\n{width} {height}\n255\n").unwrap();
            for p in pixels {
                output.write_all(&p.to_be_bytes()[1..]).unwrap();
            }
            output.flush().unwrap();
        }
    }
}
