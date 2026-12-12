//! Reproduce the lab input through the host byte channel. No device or
//! target instructions. The command fixture has fixed, public placeholders.
use super::{CPUS, lab};
use crate::{
    contract::{
        Cpu, Error, digest,
        protocol::{Item, State},
    },
    launch::{Change, Front, Page, Retained},
    monitor::Monitor,
    services::{
        connector,
        font::Cache,
        keyboard::{self, Keys, Return},
        tree::Tree,
        ui::Action,
        workspace::Workspace,
    },
};

#[derive(Default)]
struct Draws {
    full: usize,
    partial: usize,
    skipped: usize,
    pixels: usize,
    total: usize,
}
impl Draws {
    fn check<S: crate::catalog::Store, C: crate::contract::protocol::Channel>(
        &mut self,
        ui: &mut Front<'_, '_, S, C>,
        retained: &mut Retained<'_>,
        frame: &mut [u32],
        font: &mut Cache,
    ) {
        let screen = ui.screen();
        let len = (screen.w * screen.h) as usize;
        let change = ui.refresh(retained).unwrap();
        let mut area = 0;
        for &r in change.regions() {
            assert_eq!(r.clip(screen), r);
            area += (r.w * r.h) as usize;
        }
        assert!(area <= len);
        match area {
            0 => self.skipped += 1,
            n if n == len => self.full += 1,
            _ => self.partial += 1,
        }
        self.total += len;
        self.pixels += area;
        frame.fill(u32::MAX);
        ui.paint(frame, font).unwrap();
        let d = ui.workspace.seat.active();
        let physical = usize::from(d.width) * usize::from(d.height);
        assert!(!frame[..physical].contains(&u32::MAX));
        if let Some(at) = retained.pixels()[..physical]
            .iter()
            .zip(frame.iter())
            .position(|(a, b)| a != b)
        {
            panic!(
                "mismatch at sequence {}, pixel {at}, {:?}, {:?}",
                ui.sequence(),
                ui.page(),
                change.regions()
            );
        }
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Trace {
    Library,
    Routes,
    Postcards,
    Sends,
    Look,
    Packing,
    #[cfg(rar_seat)]
    Keys,
    #[cfg(rar_seat)]
    Type,
}

fn sample(cpu: Cpu, token: &str, second: &str, trace: Trace) {
    let a = token.to_owned();
    let b = second.to_owned();
    for value in [&a, &b] {
        assert!(value.len() == 8 && value.bytes().all(|v| v.is_ascii_hexdigit()));
    }
    lab(move |p| {
        let mut home = Vec::new();
        let mut lines = match trace {
            #[cfg(rar_seat)]
            Trace::Keys => include_str!("keys.txt"),
            #[cfg(rar_seat)]
            Trace::Type => include_str!("type.txt"),
            Trace::Routes => include_str!("routes.hex"),
            Trace::Look => include_str!("look.hex"),
            Trace::Packing => include_str!("packtrace.hex"),
            Trace::Sends => include_str!("sends.hex"),
            Trace::Postcards => include_str!("postcards.hex"),
            Trace::Library => include_str!("session.hex"),
        }
        .lines();
        for (pass, nonce) in [(1, a.as_str()), (2, b.as_str())] {
            let expected = lines.next().unwrap();
            if pass == 2 {
                p.catalog().account(0).unwrap();
            }
            let accuracy = 8 + u32::from_str_radix(nonce, 16).unwrap() % 290;
            if trace == Trace::Look {
                p.catalog()
                    .fix((pass == 1).then_some(crate::connected::mobile::Position {
                        lat_e7: 512700001,
                        lon_e7: -1050001,
                        accuracy_m: accuracy,
                        measured: 10,
                    }))
                    .unwrap();
            }
            let mut store = vec![0; 65536];
            let mut edit = vec![0; 32768];
            let mut workspace = if pass == 1 {
                Workspace::sample(1, &mut store, &mut edit).unwrap()
            } else {
                store[..home.len()].copy_from_slice(&home);
                let t = Tree::open(&mut store, home.len()).unwrap();
                let id = t.resolve(0, "Journal/Coast path").unwrap();
                let mut w = Workspace::new(2, t, &mut edit, id, false).unwrap();
                w.gallery = id;
                assert_eq!(w.note.text().contains(&a), trace == Trace::Library);
                w
            };
            let mut ui = Front::new(&mut workspace, p, cpu);
            let mut frame = vec![0; 640 * 480];
            let mut font = Cache::new();
            let mut second_frame = vec![u32::MAX; 640 * 480];
            let mut cache = Cache::new();
            let mut retained = Retained::new(&mut second_frame, &mut cache);
            let mut draws = Draws::default();
            let mut obs = Monitor::new();
            let mut clock = if pass == 1 {
                10
            } else if trace == Trace::Postcards {
                900
            } else {
                200
            };
            draws.check(&mut ui, &mut retained, &mut frame, &mut font);
            obs.observe(&mut ui).unwrap();
            let mut stale = 0;
            #[cfg(rar_seat)]
            let mut reader = devices::Reader::default();
            loop {
                let (input, info) = lines.next().unwrap().split_once(' ').unwrap();
                let (label, byte_index) = if trace != Trace::Library {
                    (info, "-")
                } else {
                    info.split_once(' ').unwrap()
                };
                if label != "-" {
                    let d = ui.workspace.seat.active();
                    let mut pixels = format!("P6\n{} {}\n255\n", d.width, d.height).into_bytes();
                    let len = usize::from(d.width) * usize::from(d.height);
                    for pixel in &frame[..len] {
                        pixels.extend_from_slice(&pixel.to_be_bytes()[1..]);
                    }
                    println!("RASTER {pass} {label} {}", hex(digest(&[&pixels])));
                }
                clock += 1;
                #[cfg(rar_seat)]
                let device = if input.starts_with([':', '~']) {
                    match reader.raw(&mut ui, input, clock, nonce, pass) {
                        Some(c) => Some(c),
                        None => continue,
                    }
                } else {
                    if matches!(trace, Trace::Keys | Trace::Type) && input.starts_with("55") {
                        reader.retire(&mut ui, trace, pass);
                    }
                    None
                };
                #[cfg(not(rar_seat))]
                let device: Option<Change> = None;
                let action = if let Some(c) = device {
                    c
                } else {
                    let mut packet = Vec::new();
                    for i in (0..input.len()).step_by(2) {
                        packet.push(u8::from_str_radix(&input[i..i + 2], 16).unwrap());
                    }
                    if byte_index != "-" {
                        let i = byte_index.parse::<usize>().unwrap();
                        let device = ui.workspace.seat.active();
                        assert_eq!(packet.len(), 6);
                        assert_eq!(packet[0], b'T');
                        let (keys, primary) = if ui.page() == Page::Native {
                            assert!(ui.workspace.keyboard);
                            (ui.workspace.keys, Return::Enter)
                        } else {
                            ui.keyboard().expect("entry is visible")
                        };
                        assert_eq!(keys, Keys::Letters);
                        // Resolve a character through the current semantic keys.
                        // The controller computes physical positions separately.
                        let position = |ch: u8| {
                            let mut coords = None;
                            keys.visit(keyboard::bounds(ui.screen()), primary, |n| {
                                if n.enabled && n.action == Action::Key(char::from(ch)) {
                                    let (x, y) = n.bounds.center();
                                    let mut data = [0; 4];
                                    data[..2]
                                        .copy_from_slice(&device.to_pixels(x as u16).to_le_bytes());
                                    data[2..]
                                        .copy_from_slice(&device.to_pixels(y as u16).to_le_bytes());
                                    assert!(coords.replace(data).is_none());
                                }
                            });
                            coords.unwrap()
                        };
                        let fixture = if pass == 1 { b"feedc0de" } else { b"decafbad" };
                        assert_eq!(packet[2..], position(fixture[i]));
                        packet[2..].copy_from_slice(&position(nonce.as_bytes()[i]));
                    } else if packet.ends_with(b"feedc0de") || packet.ends_with(b"decafbad") {
                        let at = packet.len() - 8;
                        packet[at..].copy_from_slice(nonce.as_bytes());
                    }
                    let frame_event = connector::parse(&packet).unwrap();
                    match ui.event(frame_event, clock) {
                        Err(Error::Stale) => {
                            stale += 1;
                            continue;
                        }
                        result => result.unwrap(),
                    }
                };
                ui.checkpoint(action, |_| Ok(())).unwrap();
                if action == Change::Finish {
                    break;
                }
                draws.check(&mut ui, &mut retained, &mut frame, &mut font);
                let step = ui.sequence() - 1;
                let (mark, stats) = obs
                    .observe(&mut ui)
                    .unwrap_or_else(|e| panic!("pass {pass}, step {step}: {e:?}"));
                assert_eq!(
                    expected.as_bytes().get(step as usize),
                    Some(&(mark as u8)),
                    "pass {pass}, step {step}, {input}, {:?}",
                    ui.page()
                );
                #[cfg(rar_seat)]
                if matches!(trace, Trace::Keys | Trace::Type) {
                    devices::check(&mut ui, trace, pass, step, mark, [&a, &b]);
                    continue;
                }
                if trace == Trace::Packing {
                    packing::check(&mut ui, pass, step, mark, &a, &b);
                    continue;
                }
                if trace == Trace::Look {
                    look::check(&mut ui, pass, step, mark, accuracy);
                    continue;
                }
                if trace == Trace::Sends {
                    sends::check(&mut ui, pass, step, mark, &a, &b);
                    continue;
                }
                if trace == Trace::Postcards {
                    postcards::check(&mut ui, pass, step, mark, &a, &b);
                    continue;
                }
                if trace == Trace::Routes {
                    routes::check(&mut ui, pass, step, mark, &a, &b);
                    continue;
                }
                if pass == 1 && step == 10 {
                    assert!(ui.workspace.keyboard && ui.workspace.note.text().starts_with(&a));
                }
                let open = match pass {
                    1 => (35..=51).contains(&step) || (58..=67).contains(&step),
                    _ => (13..=15).contains(&step) || (24..=32).contains(&step),
                };
                assert_eq!(ui.keyboard().is_some(), open, "pass {pass}, step {step}");
                if pass == 1 && step == 41 {
                    assert_eq!(ui.keyboard(), Some((Keys::Accents, Return::Done)));
                }
                if pass == 1 && matches!(step, 67 | 68) {
                    assert_eq!(ui.draft(), "Sunrise ");
                }
                if pass == 2 && step == 32 {
                    assert_eq!(ui.draft(), b);
                    assert_eq!(ui.workspace.seat.active().scale, 125);
                }
                use crate::drawer::{Panel, Profile};
                let work = match pass {
                    1 => (82..=90).contains(&step),
                    _ => (59..=68).contains(&step),
                };
                assert_eq!(
                    ui.profile(),
                    Some(if work {
                        Profile::Work
                    } else {
                        Profile::Personal
                    })
                );
                if ui.page() == Page::Access {
                    let Some(Panel::Access(access)) = ui.drawer().unwrap().panel else {
                        panic!()
                    };
                    assert!(work);
                    assert_eq!(access.cpu, cpu);
                    assert_eq!(access.version, 1);
                    assert_eq!(access.item, Item::Trail);
                    assert_eq!(access.rights.bits(), 3);
                    assert_eq!(access.route.original(), pass == 2);
                }
                if ui.page() == Page::Application {
                    let active = ui.active().unwrap().item;
                    if let Ok(v) = ui.portal.picture() {
                        if v.state().is_none() {
                            let n = v.controls.nodes();
                            let value = n[2].text.as_str();
                            match active {
                                Item::Trail if work => {
                                    assert_eq!(
                                        value,
                                        if pass == 1 && step == 84 { "0" } else { "1" }
                                    );
                                    assert_eq!(n[4].text.as_str(), "Location off");
                                }
                                Item::Trail => {
                                    assert_eq!(value, if step < 18 { "0" } else { "1" });
                                    assert_eq!(
                                        n[4].text.as_str(),
                                        "Approximate location available"
                                    );
                                }
                                Item::Update => {
                                    assert_eq!(
                                        value,
                                        if pass == 1 && step < 26 {
                                            "1"
                                        } else if pass == 2 && step > 5 {
                                            "5"
                                        } else {
                                            "3"
                                        }
                                    );
                                    assert_eq!(
                                        n[4].text.as_str(),
                                        if pass == 1 {
                                            "Approximate location available"
                                        } else {
                                            "Location off"
                                        }
                                    );
                                }
                                Item::Card if pass == 2 || step >= 51 => {
                                    let suffix = if pass == 2 && step == 14 { "x" } else { "" };
                                    assert_eq!(value, format!("Café {a}{suffix}"));
                                    if pass == 1 && step >= 52 {
                                        let title = if step == 53 {
                                            "Saved card"
                                        } else {
                                            "One thing to remember"
                                        };
                                        assert_eq!(n[1].text.as_str(), title);
                                    }
                                }
                                Item::Pages => {
                                    let total = if pass == 1 {
                                        if step < 31 { 0 } else { 5 }
                                    } else if step < 56 {
                                        5
                                    } else {
                                        10
                                    };
                                    assert_eq!(n[3].value, total);
                                    assert_eq!(value, total.to_string());
                                }
                                _ => (),
                            }
                        } else {
                            match active {
                                Item::Family => {
                                    assert_eq!(v.stdout(), b"ABC");
                                    assert_eq!(v.state(), Some(State::Exit(0)));
                                }
                                Item::Coast => assert_eq!(
                                    v.frame(),
                                    if step == 73 || step == 50 { 1 } else { 2 }
                                ),
                                Item::Journal if pass == 1 && step == 70 => assert_eq!(
                                    v.stdout(),
                                    format!("Field journal\n> Sunrise {a}\nSaved\n> ").as_bytes()
                                ),
                                Item::Journal if pass == 2 && step < 33 => assert_eq!(
                                    v.stdout(),
                                    format!("Field journal\nSunrise {a}\n> ").as_bytes()
                                ),
                                Item::Journal if pass == 2 && step == 33 => assert!(
                                    v.stdout().ends_with(format!("> {b}\nSaved\n> ").as_bytes())
                                ),
                                Item::Journal if pass == 2 && step == 36 => {
                                    assert_eq!(v.state(), Some(State::Exit(0)))
                                }
                                Item::Journal if pass == 2 && step == 40 => {
                                    assert_eq!(v.state(), Some(State::Exit(23)))
                                }
                                _ => (),
                            }
                        }
                        assert!(stats.instructions > 0);
                    }
                }
            }
            assert_eq!(
                stale,
                if trace == Trace::Postcards && pass == 1 {
                    3
                } else {
                    usize::from(pass == 1)
                }
            );
            assert_eq!(
                obs.notifications,
                usize::from(trace == Trace::Library && pass == 1)
            );
            let (pages, model) = obs.result();
            assert_eq!(ui.sequence() as usize, expected.len() + 1);
            if expected.len() > 256 {
                assert_eq!(pages, format!("{}+", &expected[..256]));
            } else {
                assert_eq!(pages, expected);
            }
            assert_eq!(ui.page(), Page::Library);
            assert_eq!(
                ui.workspace.note.text().contains(&a),
                matches!(trace, Trace::Library | Trace::Sends)
            );
            println!("MODEL {pass} {}", hex(model));
            assert!(draws.partial > 0 && draws.pixels < draws.total);
            println!(
                "DAMAGE {pass} {},{},{},{},{}",
                draws.full, draws.partial, draws.skipped, draws.pixels, draws.total
            );
            home = ui.workspace.docs().snapshot().to_owned();
            ui.workspace.cursor = None;
            ui.workspace.app_library = false;
            ui.workspace
                .switch(crate::services::ui::App::Notes)
                .unwrap();
            let screen = ui.screen();
            assert!(crate::services::render::physical(
                ui.workspace,
                &mut frame,
                &mut font,
                screen
            ));
            let d = ui.workspace.seat.active();
            let mut pixels = format!("P6\n{} {}\n255\n", d.width, d.height).into_bytes();
            for pixel in &frame[..usize::from(d.width) * usize::from(d.height)] {
                pixels.extend_from_slice(&pixel.to_be_bytes()[1..]);
            }
            println!("RASTER {pass} native {}", hex(digest(&[&pixels])));
        }
        assert!(lines.next().is_none());
    })
}
fn hex(v: [u8; 32]) -> String {
    v.iter().map(|v| format!("{v:02x}")).collect()
}

#[test]
fn replay_app_session() {
    replay("RAR_TEST_REPLAY", Trace::Library);
}
#[test]
fn replay_routes() {
    replay("RAR_ROUTE_REPLAY", Trace::Routes);
}
#[test]
fn replay_postcards() {
    replay("RAR_POSTCARD_REPLAY", Trace::Postcards);
}
#[test]
fn replay_sends() {
    replay("RAR_SEND_REPLAY", Trace::Sends);
}
#[test]
fn replay_look() {
    replay("RAR_LOOK_REPLAY", Trace::Look);
}
#[test]
fn replay_packing() {
    replay("RAR_PACK_REPLAY", Trace::Packing);
}
#[cfg(rar_seat)]
#[test]
fn replay_keys() {
    replay("RAR_KEYS_REPLAY", Trace::Keys);
}
#[cfg(rar_seat)]
#[test]
fn replay_type() {
    replay("RAR_TYPE_REPLAY", Trace::Type);
}
#[cfg(rar_seat)]
#[path = "device_trace.rs"]
mod devices;
#[path = "look.rs"]
mod look;
#[path = "packing_trace.rs"]
mod packing;
#[path = "sends.rs"]
mod sends;

fn replay(variable: &str, trace: Trace) {
    if let Ok(list) = std::env::var(variable) {
        for job in list.split(' ') {
            let fields = job.split(',').collect::<Vec<_>>();
            assert_eq!(fields.len(), 3);
            let cpu = match fields[0] {
                "arm64" => Cpu::Arm64,
                "x64" => Cpu::X64,
                _ => panic!(),
            };
            println!("JOB {job}");
            sample(cpu, fields[1], fields[2], trace);
        }
    } else {
        for cpu in CPUS {
            sample(cpu, "feedc0de", "decafbad", trace);
        }
    }
}

#[path = "postcards.rs"]
mod postcards;
#[path = "removal.rs"]
mod removal;
#[path = "routes.rs"]
mod routes;
