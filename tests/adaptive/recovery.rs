//! Render the expected draft and read-only states from known document
//! contents. No guest code, block driver, interrupted device or serial.
#[path = "../../services/adaptive/lib.rs"]
#[allow(dead_code, unused_attributes)]
mod services;

use services::{
    display::TOUCH,
    font::Cache,
    layout::Scene,
    render::render,
    tree::{Error, Tree},
    workspace::{Failure, Workspace},
};
use std::io::Write;

fn main() {
    let token = std::env::args().nth(1).unwrap();
    assert!(token.len() == 8 && token.bytes().all(|c| c.is_ascii_hexdigit()));
    for read_only in [false, true] {
        let mut bytes = [0; 4096];
        let mut editor = [0; 4096];
        let mut t = Tree::fresh(&mut bytes).unwrap();
        let saved = format!("Meet on deck at nine.\nPermit {token}");
        let id = t.create(0, "Harbor log", saved.as_bytes()).unwrap();
        let mut w = Workspace::new(1, t, &mut editor, id, read_only).unwrap();
        w.gallery = id;
        if !read_only {
            w.note.select(saved.len(), saved.len()).unwrap();
            w.commit_text(1, TOUCH, "\nWind rising", 0).unwrap();
            assert_eq!(w.save(|_| Err(Error::Uncertain)), Err(Failure::Offline));
            w.commit_text(1, TOUCH, " slowly.", 100).unwrap();
        }
        let region = Scene::new(&w).g.screen;
        let mut pixels = vec![u32::MAX; 320 * 480];
        assert!(render(&w, &mut pixels, &mut Cache::new(), region));
        assert!(!pixels.contains(&u32::MAX));
        let mut output = std::io::BufWriter::new(std::io::stdout().lock());
        write!(output, "P6\n320 480\n255\n").unwrap();
        for px in pixels {
            output.write_all(&px.to_be_bytes()[1..]).unwrap();
        }
        output.flush().unwrap();
    }
}
