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
    services::{connector, font::Cache, tree::Tree, workspace::Workspace},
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
        if let Some(at) = retained.pixels()[..len]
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

fn sample(cpu: Cpu, token: &str, second: &str) {
    let a = token.to_owned();
    let b = second.to_owned();
    for value in [&a, &b] {
        assert!(value.len() == 8 && value.bytes().all(|v| v.is_ascii_hexdigit()));
    }
    lab(move |p| {
        let mut home = Vec::new();
        let mut lines = include_str!("session.hex").lines();
        for (pass, nonce) in [(1, a.as_str()), (2, b.as_str())] {
            let expected = lines.next().unwrap();
            if pass == 2 {
                p.catalog().account(0).unwrap();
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
                assert!(w.note.text().contains(&a));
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
            let mut clock = if pass == 1 { 10 } else { 200 };
            draws.check(&mut ui, &mut retained, &mut frame, &mut font);
            obs.observe(&mut ui).unwrap();
            let mut stale = 0;
            loop {
                let (input, label) = lines.next().unwrap().split_once(' ').unwrap();
                if label != "-" {
                    let screen = ui.screen();
                    let mut pixels = format!("P6\n{} {}\n255\n", screen.w, screen.h).into_bytes();
                    for pixel in frame.iter().take((screen.w * screen.h) as usize) {
                        pixels.extend_from_slice(&pixel.to_be_bytes()[1..]);
                    }
                    println!("RASTER {pass} {label} {}", hex(digest(&[&pixels])));
                }
                let mut packet = Vec::new();
                for i in (0..input.len()).step_by(2) {
                    packet.push(u8::from_str_radix(&input[i..i + 2], 16).unwrap());
                }
                if packet.ends_with(b"feedc0de") || packet.ends_with(b"decafbad") {
                    let at = packet.len() - 8;
                    packet[at..].copy_from_slice(nonce.as_bytes());
                }
                let frame_event = connector::parse(&packet).unwrap();
                clock += 1;
                let action = match ui.event(frame_event, clock) {
                    Err(Error::Stale) => {
                        stale += 1;
                        continue;
                    }
                    result => result.unwrap(),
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
                    "pass {pass}, step {step}, {frame_event:?}, {:?}",
                    ui.page()
                );
                if ui.page() == Page::Application {
                    let active = ui.active().unwrap().item;
                    if let Ok(v) = ui.portal.picture() {
                        if v.state().is_none() {
                            let n = v.controls.nodes();
                            let value = n[2].text.as_str();
                            match active {
                                Item::Trail => {
                                    assert_eq!(value, if step < 9 { "0" } else { "1" });
                                    assert_eq!(
                                        n[4].text.as_str(),
                                        "Approximate location available"
                                    );
                                }
                                Item::Update => {
                                    assert_eq!(
                                        value,
                                        if pass == 1 && step < 17 {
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
                                Item::Card if pass == 2 || step >= 27 => {
                                    assert_eq!(value, format!("Café {a}"));
                                }
                                Item::Pages => {
                                    let total = if pass == 1 {
                                        if step < 22 { 0 } else { 5 }
                                    } else if step < 38 {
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
                                    if step == 39 || step == 32 { 1 } else { 2 }
                                ),
                                Item::Journal if pass == 1 && step == 36 => assert_eq!(
                                    v.stdout(),
                                    format!("Field journal\n> Sunrise {a}\nSaved\n> ").as_bytes()
                                ),
                                Item::Journal if pass == 2 && step < 17 => assert_eq!(
                                    v.stdout(),
                                    format!("Field journal\nSunrise {a}\n> ").as_bytes()
                                ),
                                Item::Journal if pass == 2 && step == 17 => assert!(
                                    v.stdout().ends_with(format!("> {b}\nSaved\n> ").as_bytes())
                                ),
                                Item::Journal if pass == 2 && step == 18 => {
                                    assert_eq!(v.state(), Some(State::Exit(0)))
                                }
                                Item::Journal if pass == 2 && step == 22 => {
                                    assert_eq!(v.state(), Some(State::Exit(23)))
                                }
                                _ => (),
                            }
                        }
                        assert!(stats.instructions > 0);
                    }
                }
            }
            assert_eq!(stale, usize::from(pass == 1));
            assert_eq!(obs.notifications, usize::from(pass == 1));
            let (pages, model) = obs.result();
            assert_eq!(pages, expected);
            assert_eq!(ui.page(), Page::Library);
            assert!(ui.workspace.note.text().contains(&a));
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
            assert!(crate::services::render::render(
                ui.workspace,
                &mut frame,
                &mut font,
                screen
            ));
            let mut pixels = format!("P6\n{} {}\n255\n", screen.w, screen.h).into_bytes();
            for pixel in frame.iter().take((screen.w * screen.h) as usize) {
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
    if let Ok(list) = std::env::var("RAR_TEST_REPLAY") {
        for job in list.split(' ') {
            let fields = job.split(',').collect::<Vec<_>>();
            assert_eq!(fields.len(), 3);
            let cpu = match fields[0] {
                "arm64" => Cpu::Arm64,
                "x64" => Cpu::X64,
                _ => panic!(),
            };
            println!("JOB {job}");
            sample(cpu, fields[1], fields[2]);
        }
    } else {
        for cpu in CPUS {
            sample(cpu, "feedc0de", "decafbad");
        }
    }
}
