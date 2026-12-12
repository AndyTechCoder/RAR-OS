//! Host oracle with separate worker instances. Only sealed installation
//! records and serialized native documents survive the boot boundaries.
use super::{
    super::{Memory, lab_with},
    *,
};
use crate::{
    contract::{
        Rights,
        bridge::Preference,
        protocol::{Action as Command, Start},
    },
    library,
    portal::Delivery,
    services::{
        display::Display,
        input::{self, Dispatch},
        layout::Scene,
        render,
        ui::App,
    },
};

fn inputs(episode: usize, nonce: &str) -> Vec<(Vec<u8>, &'static str)> {
    let mut stage = 1;
    let mut result = Vec::new();
    let script = if cfg!(rar_pad) {
        include_str!("clients.hex")
    } else {
        include_str!("removal.hex")
    };
    for row in script.lines() {
        let (data, label) = row.split_once(' ').unwrap();
        let mut packet: Vec<u8> = (0..data.len())
            .step_by(2)
            .map(|at| u8::from_str_radix(&data[at..at + 2], 16).unwrap())
            .collect();
        let end = packet[0] == b'S';
        if stage == episode {
            if packet.ends_with(b"feedc0de") {
                assert_eq!(stage, 2);
                packet[3..].copy_from_slice(nonce.as_bytes());
            }
            #[cfg(rar_pad)]
            if packet.ends_with(b"24270") {
                assert_eq!(stage, 2);
                packet[3..].copy_from_slice(operand(nonce).to_string().as_bytes());
            }
            result.push((packet, label));
        }
        if end {
            stage += 1;
        }
    }
    assert_eq!(stage, 4);
    let counts = if cfg!(rar_pad) {
        [22, 30, 8]
    } else {
        [14, 14, 6]
    };
    assert_eq!(result.len(), counts[episode - 1]);
    result
}
fn picture(episode: usize, name: &str, d: Display, frame: &[u32]) {
    let mut image = format!("P6\n{} {}\n255\n", d.width, d.height).into_bytes();
    for pixel in &frame[..usize::from(d.width) * usize::from(d.height)] {
        assert_ne!(*pixel, u32::MAX);
        image.extend_from_slice(&pixel.to_be_bytes()[1..]);
    }
    println!("IMAGE {episode} {name} {}", hex(digest(&[&image])));
}
fn native(episode: usize, name: &str, w: &Workspace<'_>) {
    let mut frame = vec![u32::MAX; 640 * 480];
    assert!(render::physical(
        w,
        &mut frame,
        &mut Cache::new(),
        Scene::new(w).g.screen
    ));
    picture(episode, name, w.seat.active(), &frame);
}
fn tree(w: &Workspace<'_>) -> String {
    hex(digest(&[w.docs().snapshot()]))
}
fn restored<'a>(home: &[u8], storage: &'a mut [u8], edit: &'a mut [u8]) -> Workspace<'a> {
    storage[..home.len()].copy_from_slice(home);
    let docs = Tree::open(storage, home.len()).unwrap();
    let id = docs.resolve(0, "Journal/Coast path").unwrap();
    let mut w = Workspace::new(2, docs, edit, id, false).unwrap();
    w.gallery = id;
    w
}
#[cfg(rar_pad)]
fn operand(token: &str) -> u32 {
    10000 + u32::from_str_radix(token, 16).unwrap() % 90000
}
fn check_document(w: &Workspace<'_>, token: &str) {
    #[cfg(not(rar_pad))]
    assert!(w.note.text().ends_with(&format!(" / Saturday {token}")));
    #[cfg(rar_pad)]
    {
        assert!(
            w.note
                .text()
                .starts_with(&format!("{} morning\nRoute  ", operand(token) * 123))
        );
        assert_eq!(w.preferences.theme, crate::services::ui::Theme::Ink);
        assert!(w.preferences.large_text);
    }
}
fn middle(home: &[u8], nonce: &str) -> Vec<u8> {
    let mut body = vec![0; 65536];
    let mut edit = vec![0; 32768];
    let mut w = restored(home, &mut body, &mut edit);
    #[cfg(rar_pad)]
    crate::services::pad::attach(&mut w);
    let mut saved = Vec::new();
    let before = tree(&w);
    for (i, (bytes, name)) in inputs(2, nonce).into_iter().enumerate() {
        if name != "-" {
            native(2, name, &w);
        }
        let result =
            input::frame(&mut w, connector::parse(&bytes).unwrap(), i as u64 + 10).unwrap();
        if result == Dispatch::Save {
            assert_eq!(saved.is_empty(), !cfg!(rar_pad) || i == 19);
            w.save(|docs| {
                saved = docs.snapshot().to_vec();
                Ok(())
            })
            .unwrap();
        }
        if matches!(i, 2 | 3) {
            assert_eq!(&w.note.text()[w.note.position().selection()], "Saturday");
        }
        #[cfg(not(rar_pad))]
        if i == 4 {
            assert!(w.has_copy());
        }
        #[cfg(rar_pad)]
        {
            let product = (operand(nonce) * 123).to_string();
            match i + 1 {
                4 => assert_eq!(w.pad.display(), "0"),
                8 => assert_eq!(w.pad.status(), "Divide by zero"),
                13 | 14 => {
                    assert_eq!(w.pad.status(), "123 ×");
                    assert_eq!(w.pad.requests(), Some(10));
                }
                16 => {
                    assert_eq!(w.pad.result(), Some(product.as_str()));
                    assert_eq!(&w.note.text()[w.note.position().selection()], "Saturday");
                }
                17 | 19 | 20 => {
                    assert_eq!(w.app(), App::Notes);
                    assert!(w.note.text().starts_with(&format!("{product} morning")));
                }
                18 => assert_eq!(&w.note.text()[w.note.position().selection()], "Saturday"),
                21 => assert_eq!(w.pad.result(), Some(product.as_str())),
                22 | 27..=30 => assert_eq!(w.pad.result(), Some("18")),
                _ => (),
            }
        }
        assert_eq!(
            result == Dispatch::Finish,
            i == if cfg!(rar_pad) { 29 } else { 13 }
        );
    }
    assert!(!w.dirty());
    check_document(&w, nonce);
    #[cfg(rar_pad)]
    {
        assert_eq!(w.pad.requests(), Some(24));
        w.pad.disconnect();
        w.switch(App::Notes).unwrap();
        native(2, "returned", &w);
    }
    assert_eq!(w.docs().snapshot(), saved);
    assert_ne!(tree(&w), before);
    println!("TREE 2 {before} {}", tree(&w));
    saved
}
fn optional(
    episode: usize,
    cpu: Cpu,
    store: Memory,
    home: Vec<u8>,
    nonce: String,
) -> (Memory, Vec<u8>) {
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    lab_with(store, move |p| {
        let mut body = vec![0; 65536];
        let mut edit = vec![0; 32768];
        let mut w = if episode == 1 {
            Workspace::sample(1, &mut body, &mut edit).unwrap()
        } else {
            let w = restored(&home, &mut body, &mut edit);
            check_document(&w, &nonce);
            w
        };
        #[cfg(rar_pad)]
        crate::services::pad::attach(&mut w);
        let before = tree(&w);
        assert_eq!(p.catalog().invocation(), None);
        let mut frame = vec![u32::MAX; 640 * 480];
        let mut backing = frame.clone();
        let mut font = Cache::new();
        let mut cache = Cache::new();
        let mut retained = Retained::new(&mut backing, &mut cache);
        let mut ui = Front::new(&mut w, p, cpu);
        let mut draws = Draws::default();
        let mut obs = Monitor::new();
        draws.check(&mut ui, &mut retained, &mut frame, &mut font);
        obs.observe(&mut ui).unwrap();
        for (i, (bytes, name)) in inputs(episode, &nonce).into_iter().enumerate() {
            if name != "-" {
                picture(episode, name, ui.workspace.seat.active(), &frame);
            }
            let changed = ui
                .event(connector::parse(&bytes).unwrap(), i as u64 + 11)
                .unwrap();
            ui.checkpoint(changed, |_| Ok(())).unwrap();
            if changed == Change::Finish {
                break;
            }
            draws.check(&mut ui, &mut retained, &mut frame, &mut font);
            let (mark, _) = obs.observe(&mut ui).unwrap();
            #[cfg(rar_pad)]
            match (episode, i + 1) {
                (1, 1) | (3, 6) => {
                    assert_eq!(ui.workspace.app(), App::Calculator);
                    assert_eq!(ui.workspace.pad.display(), "0");
                }
                (1, 3) => assert_eq!(ui.workspace.pad.status(), "7 ×"),
                (1, 5) | (1, 20) => {
                    assert_eq!(ui.workspace.app(), App::Calculator);
                    assert_eq!(ui.workspace.pad.result(), Some("14"));
                    assert_eq!(ui.workspace.pad.requests(), Some(5));
                }
                _ => (),
            }
            let step = if cfg!(rar_pad) && episode == 1 {
                (i + 1).saturating_sub(6)
            } else {
                i + 1
            };
            if ui.page() == Page::Application {
                let rights = ui.access().bits();
                let nodes = ui.portal.picture().unwrap().controls.nodes();
                let expected = match (episode, step) {
                    (1, 4) => ('T', 15, "0"),
                    (1, 5..=7) => ('T', 15, "1"),
                    (1, 10) => ('U', 11, "1"),
                    (1, 11..=12) => ('U', 11, "3"),
                    (3, 3) => ('u', 3, "3"),
                    (3, 4) => ('u', 3, "5"),
                    _ => panic!("unexpected launch {episode} step {step}"),
                };
                assert_eq!((mark, rights, nodes[2].text.as_str()), expected);
                if episode == 3 {
                    assert_eq!(nodes[4].text.as_str(), "Location off");
                }
            }
        }
        assert_eq!(ui.page(), Page::Library);
        assert_eq!(obs.notifications, usize::from(episode == 1));
        let (pages, hash) = obs.result();
        println!("MODEL {episode} {pages} {}", hex(hash));
        println!(
            "AREA {episode} {},{},{},{},{}",
            draws.full, draws.partial, draws.skipped, draws.pixels, draws.total
        );
        let old = Start {
            cpu,
            item: Item::Trail,
            preference: Preference::Direct,
        };
        assert_eq!(
            p.catalog().installed(library::review(old).unwrap()),
            Ok(Some(2))
        );
        assert_eq!(
            p.start(old, Rights::VIEW, 500, 1),
            Ok(Delivery::Refused(Error::Rollback))
        );
        assert_eq!(p.catalog().invocation(), None);
        let stale = p.command(Command::Resize(
            crate::contract::view::Orientation::Portrait,
        ));
        p.shutdown().unwrap();
        assert_eq!(p.session(), None);
        assert!(p.deliver(stale).is_err());
        #[cfg(rar_pad)]
        {
            assert_eq!(w.pad.requests(), Some(if episode == 1 { 5 } else { 1 }));
            w.pad.disconnect();
        }
        w.app_library = false;
        w.cursor = None;
        w.switch(App::Notes).unwrap();
        native(episode, "native", &w);
        assert_eq!(tree(&w), before);
        println!("TREE {episode} {before} {}", tree(&w));
        tx.send((p.catalog().store().clone(), w.docs().snapshot().to_vec()))
            .unwrap();
    });
    rx.recv().unwrap()
}
#[test]
fn replay_removal() {
    let jobs = std::env::var("RAR_REMOVAL_REPLAY")
        .unwrap_or_else(|_| "arm64,feedc0de x64,decafbad".to_owned());
    for job in jobs.split(' ') {
        let (arch, middle_token) = job.split_once(',').unwrap();
        let cpu = match arch {
            "arm64" => Cpu::Arm64,
            "x64" => Cpu::X64,
            _ => panic!(),
        };
        assert!(middle_token.len() == 8 && middle_token.bytes().all(|b| b.is_ascii_hexdigit()));
        println!("JOB {job}");
        let (state, docs) = optional(1, cpu, Memory::default(), Vec::new(), middle_token.into());
        let saved = middle(&docs, middle_token);
        let (_, reopened) = optional(3, cpu, state, saved.clone(), middle_token.into());
        assert_eq!(saved, reopened);
    }
}
