//! Host-only reference for a saved copy, two paired seats and results.
//! Selected from the public challenge, never a reported screen or disk.
#[allow(dead_code, unused_attributes)]
#[path = "../../../services/adaptive/lib.rs"]
mod services;

use services::{
    display::Display,
    font::Cache,
    layout, nearby, render,
    sha256::sha256,
    share::{Page, Scene},
    tree::Tree,
    ui::Preferences,
    workspace::{EXTERNAL, PANEL, Workspace},
};

fn record(side: u8, label: &str, d: Display, pixels: Vec<u32>) {
    assert!(!pixels.contains(&u32::MAX));
    let mut ppm = format!("P6\n{} {}\n255\n", d.width, d.height).into_bytes();
    for pixel in pixels {
        ppm.extend_from_slice(&pixel.to_be_bytes()[1..]);
    }
    let hex: String = sha256(&ppm)
        .unwrap()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    println!("IMAGE {side} {label} {} {hex}", d.width);
}

fn panel(
    side: u8,
    name: &str,
    display: Display,
    page: Page,
    primary: bool,
    pointer: Option<(i32, i32)>,
) {
    let mut pixels = vec![u32::MAX; display.width as usize * display.height as usize];
    let s = Scene {
        display,
        page,
        prefs: Preferences::STANDARD,
        primary,
        pointer,
    };
    nearby::render(s, &mut pixels, &mut Cache::new()).unwrap();
    record(side, name, display, pixels);
}
fn note(side: u8, choose: bool, data: &[u8]) {
    let mut bytes = vec![0; 65536];
    let mut backing = vec![0; 32768];
    let mut tree = Tree::fresh(&mut bytes).unwrap();
    let id = if side == 1 {
        tree.create(0, "Shared card", data).unwrap()
    } else {
        let folder = tree.mkdir(0, "Journal").unwrap();
        tree.create(folder, "Field notes", data).unwrap()
    };
    let mut w = Workspace::new(1, tree, &mut backing, id, false).unwrap();
    let mut pixels = vec![u32::MAX; 320 * 480];
    let mut cache = Cache::new();
    if choose {
        w.offer_nearby(1).unwrap();
    }
    assert!(render::physical(
        &w,
        &mut pixels,
        &mut cache,
        layout::Scene::new(&w).g.screen
    ));
    if !choose {
        let message = if side == 1 {
            "Saved on paired device"
        } else {
            "Saved in Journal"
        };
        assert!(render::delivery(&w, &mut pixels, &mut cache, message));
    }
    record(
        side,
        if choose { "choose" } else { "notice" },
        PANEL,
        pixels,
    );
}
fn job(mode: &str, token: &str) {
    assert!(
        token.len() == 8
            && token
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    );
    let body = format!("Café {token}");
    let data = body.as_bytes();
    assert_eq!(data.len(), 14);
    let status = match mode {
        "forward" => None,
        "withdraw" => Some(Page::Offline),
        "refuse" => Some(Page::Declined),
        _ => panic!("profile"),
    };
    note(1, true, data);
    if mode != "withdraw" {
        panel(1, "send", PANEL, Page::Current(14), false, None);
    }
    if let Some(page) = status {
        panel(1, "outcome", PANEL, page, false, None);
    } else {
        note(1, false, data);
    }
    panel(2, "listen", PANEL, Page::Listen, false, None);
    panel(2, "default", EXTERNAL, Page::Listen, false, None);
    if mode != "withdraw" {
        panel(2, "focused", EXTERNAL, Page::Listen, true, None);
        panel(2, "proposal", EXTERNAL, Page::Review(14), false, None);
        panel(
            2,
            "pointer",
            EXTERNAL,
            Page::Review(14),
            false,
            Some((390, 393)),
        );
        panel(2, "compact", PANEL, Page::Review(14), false, None);
    }
    if let Some(page) = status {
        panel(
            2,
            "outcome",
            if mode == "withdraw" { EXTERNAL } else { PANEL },
            page,
            false,
            None,
        );
    } else {
        note(2, false, data);
    }
}
fn main() {
    let jobs = std::env::args().nth(1).unwrap();
    assert!(jobs.split(' ').count() <= 12);
    for args in jobs.split(' ') {
        let (mode, token) = args.split_once(',').unwrap();
        println!("JOB {mode} {token}");
        job(mode, token);
    }
}
