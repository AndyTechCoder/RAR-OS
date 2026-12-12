//! Host-only comparison. The left-hand member of each pair uses the
//! earlier bitmap presenter. Both consume exactly the same workspace.
#[path = "../../services/adaptive/lib.rs"]
#[allow(dead_code, unused_attributes)]
mod services;
use services::{
    connector::{Event, Frame},
    display::{Change, KEYBOARD, POINTER, TOUCH},
    font::Cache,
    input::frame,
    layout::Scene,
    render, scanout,
    ui::{Action, App},
    workspace::{EXTERNAL, Workspace},
};
use std::{hint::black_box, io::Write, time::Instant};

struct Sample {
    logical: Vec<u32>,
    physical: Vec<u32>,
    font: Cache,
}
impl Sample {
    fn new() -> Self {
        Self {
            logical: vec![u32::MAX; 640 * 480],
            physical: vec![u32::MAX; 640 * 480],
            font: Cache::new(),
        }
    }
    fn compose(&mut self, w: &Workspace<'_>, native: bool) {
        let screen = Scene::new(w).g.screen;
        let display = w.seat.active();
        if native {
            assert!(render::physical(
                w,
                &mut self.physical,
                &mut self.font,
                screen
            ));
        } else {
            assert!(render::render(w, &mut self.logical, &mut self.font, screen));
            assert!(scanout::scaled(display, &self.logical, screen, |i, p| {
                self.physical[i] = p
            }));
        }
        black_box(&self.physical);
    }
    fn emit(&self, w: &Workspace<'_>) {
        let d = w.seat.active();
        let count = usize::from(d.width) * usize::from(d.height);
        assert!(!self.physical[..count].contains(&u32::MAX));
        let mut out = std::io::BufWriter::new(std::io::stdout().lock());
        write!(out, "P6\n{} {}\n255\n", d.width, d.height).unwrap();
        for p in &self.physical[..count] {
            out.write_all(&p.to_be_bytes()[1..]).unwrap();
        }
        out.flush().unwrap();
    }
}

fn compare(w: &Workspace<'_>) {
    let mut samples = [Sample::new(), Sample::new()];
    let mut elapsed = [[0u128; 31]; 2];
    for (i, sample) in samples.iter_mut().enumerate() {
        sample.compose(w, i == 1);
        sample.emit(w);
    }
    for i in 0..31 {
        for order in [0, 1] {
            let k = (order + i) % 2;
            let before = Instant::now();
            samples[k].compose(black_box(w), k == 1);
            elapsed[k][i] = before.elapsed().as_nanos();
        }
    }
    let d = w.seat.active();
    let median = elapsed.map(|mut row| {
        row.sort_unstable();
        row[15]
    });
    eprintln!(
        "{:?} {}x{} at {} percent, median ns {} bitmap and {} direct",
        w.app(),
        d.width,
        d.height,
        d.scale,
        median[0],
        median[1]
    );
}

fn main() {
    for scale in [125, 110] {
        let (mut docs, mut buf) = ([0; 8192], [0; 8192]);
        let mut w = Workspace::sample(1, &mut docs, &mut buf).unwrap();
        frame(
            &mut w,
            Frame {
                epoch: 1,
                event: Event::Scale(scale),
            },
            1,
        )
        .unwrap();
        compare(&w);
        w.switch(App::Terminal).unwrap();
        w.command("ls Journal", 2).unwrap();
        w.perform(Action::FocusCommand, 2).unwrap();
        w.commit_text(w.seat.epoch(), TOUCH, "cat Journal/Books", 2)
            .unwrap();
        compare(&w);
        w.change(w.seat.epoch(), Change::Dock(EXTERNAL, KEYBOARD | POINTER))
            .unwrap();
        let epoch = w.seat.epoch();
        frame(
            &mut w,
            Frame {
                epoch,
                event: Event::Scale(scale),
            },
            3,
        )
        .unwrap();
        w.switch(App::Settings).unwrap();
        w.perform(Action::ToggleTheme, 3).unwrap();
        w.perform(Action::ToggleSize, 4).unwrap();
        compare(&w);
        w.switch(App::Notes).unwrap();
        compare(&w);
    }
}
