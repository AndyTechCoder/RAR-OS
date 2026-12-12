//! Host-only inspection of the native keypad, using the same four-word
//! boundary as the guest. No process, device or storage access.
#![forbid(unsafe_code)]
#[path = "../../services/adaptive/lib.rs"]
#[allow(unused_attributes, dead_code)]
mod services;
use services::{
    calculator_api::{self, Key, Op},
    client,
    display::{Change, KEYBOARD, POINTER},
    font::Cache,
    layout::Scene,
    render::physical,
    ui::{Action, App, Theme},
    workspace::{EXTERNAL, Workspace},
};
#[allow(dead_code)]
#[path = "../../apps/adaptive/calculator.rs"]
mod calculator;
use std::{cell::RefCell, io::Write};
thread_local! {
    static DEVICE:RefCell<(client::Server,calculator::Machine)>=RefCell::new(Default::default());
}
fn snapshot(w: &Workspace<'_>) {
    let s = Scene::new(w);
    let d = w.seat.active();
    let mut pixels = vec![u32::MAX; usize::from(d.width) * usize::from(d.height)];
    assert!(physical(w, &mut pixels, &mut Cache::new(), s.g.screen));
    assert!(!pixels.contains(&u32::MAX));
    let mut out = std::io::BufWriter::new(std::io::stdout().lock());
    write!(out, "P6\n{} {}\n255\n", d.width, d.height).unwrap();
    for p in pixels {
        out.write_all(&p.to_be_bytes()[1..]).unwrap();
    }
    out.flush().unwrap();
}
fn main() {
    let (mut docs, mut scratch) = ([0; 8192], [0; 4096]);
    let mut w = Workspace::sample(88, &mut docs, &mut scratch).unwrap();
    w.pad
        .attach(|word| {
            DEVICE.with_borrow_mut(|(port, app)| port.serve(word, |code| app.reply(code)).ok())
        })
        .unwrap();
    w.switch(App::Calculator).unwrap();
    snapshot(&w);
    for key in [
        Key::Digit(2),
        Key::Digit(9),
        Key::Point,
        Key::Digit(7),
        Key::Digit(5),
        Key::Apply(Op::Multiply),
        Key::Digit(3),
    ] {
        w.perform(Action::Calculate(key), 1).unwrap();
    }
    w.app_library = true;
    snapshot(&w);
    w.perform(Action::Submit, 2).unwrap();
    snapshot(&w);
    w.preferences.theme = Theme::Ink;
    w.preferences.large_text = true;
    w.change(1, Change::Dock(EXTERNAL, KEYBOARD | POINTER))
        .unwrap();
    snapshot(&w);
    w.commit_text(2, KEYBOARD, "-12.25=", 21).unwrap();
    w.commit_text(2, KEYBOARD, "/0=", 23).unwrap();
    snapshot(&w);
    w.commit_text(2, KEYBOARD, "123456", 31).unwrap();
    w.commit_text(2, KEYBOARD, ".987654", 32).unwrap();
    w.perform(Action::Calculate(Key::Negate), 33).unwrap();
    w.perform(Action::Calculate(Key::Apply(Op::Divide)), 34)
        .unwrap();
    w.change(2, Change::Undock(EXTERNAL.id, services::display::TOUCH))
        .unwrap();
    let mut d = w.seat.active();
    d.scale = 125;
    w.change(3, Change::Mode(d)).unwrap();
    snapshot(&w);
    w.app_library = false;
    w.preferences.theme = Theme::Contrast;
    snapshot(&w);
}
