use super::super::{
    display::{Change, TOUCH},
    layout::Scene,
    ui::Action,
    workspace::EXTERNAL,
};
use super::*;

fn setup<'a>(docs: &'a mut [u8], scratch: &'a mut [u8]) -> (Workspace<'a>, Desktop) {
    let mut w = Workspace::sample(1, docs, scratch).unwrap();
    assert!(Desktop::bind(&w).is_err());
    w.change(1, Change::Dock(EXTERNAL, KEYBOARD | POINTER))
        .unwrap();
    let d = Desktop::bind(&w).unwrap();
    (w, d)
}

fn key(d: &mut Desktop, w: &mut Workspace<'_>, code: u8, down: bool) -> Dispatch {
    d.submit(w, Report::Key { code, down }.pack().unwrap(), 9)
        .unwrap()
}
fn tap(d: &mut Desktop, w: &mut Workspace<'_>, code: u8) -> Dispatch {
    let value = key(d, w, code, true);
    assert_eq!(key(d, w, code, false), Dispatch::Ignored);
    value
}
fn pointer(
    d: &mut Desktop,
    w: &mut Workspace<'_>,
    dx: i16,
    dy: i16,
    left: bool,
    now: u64,
) -> Dispatch {
    d.submit(w, Report::Pointer { dx, dy, left }.pack().unwrap(), now)
        .unwrap()
}

#[test]
fn no_repeat_full_us_map_and_independent_modifiers() {
    let (mut docs, mut scratch) = ([0; 16 * 1024], [0; 16 * 1024]);
    let (mut w, mut d) = setup(&mut docs, &mut scratch);
    w.note.select(0, w.note.text().len()).unwrap();
    key(&mut d, &mut w, SHIFT, true);
    key(&mut d, &mut w, SHIFT_R, true);
    key(&mut d, &mut w, SHIFT, false);
    key(&mut d, &mut w, b'a', true);
    for _ in 0..1000 {
        assert_eq!(key(&mut d, &mut w, b'a', true), Dispatch::Ignored);
    }
    key(&mut d, &mut w, b'a', false);
    for ch in b"1234567890-=[]\\;'\x60,./ " {
        tap(&mut d, &mut w, *ch);
    }
    key(&mut d, &mut w, SHIFT_R, false);
    tap(&mut d, &mut w, b'x');
    assert_eq!(w.note.text(), "A!@#$%^&*()_+{}|:\"~<>? x");
    key(&mut d, &mut w, CTRL, true);
    key(&mut d, &mut w, CTRL_R, true);
    key(&mut d, &mut w, CTRL, false);
    assert_eq!(tap(&mut d, &mut w, b's'), Dispatch::Save);
    assert_eq!(tap(&mut d, &mut w, b'k'), Dispatch::Ignored);
    tap(&mut d, &mut w, b'a');
    assert_eq!(w.note.position().selection(), 0..w.note.text().len());
    key(&mut d, &mut w, CTRL_R, false);
    tap(&mut d, &mut w, b'b');
    assert_eq!(w.note.text(), "b");
}

#[test]
fn a_held_shortcut_cannot_type_into_the_next_client() {
    let (mut docs, mut scratch) = ([0; 8192], [0; 8192]);
    let (mut w, mut d) = setup(&mut docs, &mut scratch);
    key(&mut d, &mut w, CTRL, true);
    key(&mut d, &mut w, b'3', true);
    assert_eq!(w.app(), App::Terminal);
    key(&mut d, &mut w, b'3', true);
    tap(&mut d, &mut w, b'x');
    key(&mut d, &mut w, CTRL, false);
    key(&mut d, &mut w, b'3', true);
    key(&mut d, &mut w, b'3', false);
    assert!(w.terminal.input.as_str().is_empty());
    tap(&mut d, &mut w, b'3');
    assert_eq!(w.terminal.input.as_str(), "3");
}

#[test]
fn bounded_relative_motion_timeout_focus_and_button_capture() {
    for cancel in 0..=5 {
        let (mut docs, mut scratch) = ([0; 8192], [0; 8192]);
        let (mut w, mut d) = setup(&mut docs, &mut scratch);
        tap(&mut d, &mut w, b'a');
        pointer(&mut d, &mut w, 255, 255, false, 10);
        pointer(&mut d, &mut w, 255, 255, false, 11);
        assert_eq!(w.cursor, Some(Point { x: 639, y: 479 }));
        for _ in 0..3 {
            pointer(&mut d, &mut w, -255, -255, false, 11);
        }
        assert_eq!(w.cursor, Some(Point { x: 0, y: 0 }));
        for x in [200, 200, 184] {
            pointer(&mut d, &mut w, x, 0, false, 12);
        }
        pointer(&mut d, &mut w, 0, 64, false, 13);
        assert_eq!(Scene::new(&w).hit(584, 64), Some(Action::Save));
        pointer(&mut d, &mut w, 0, 0, true, 14);
        assert!(w.captured[10].is_some());
        match cancel {
            0 => (),
            1 => d.tick(&mut w, 14 + CAPTURE_TICKS).unwrap(),
            2 => {
                w.focus = Focus::Control(Action::New);
                d.tick(&mut w, 15).unwrap();
                w.focus = Focus::Editor;
            }
            3 => {
                pointer(&mut d, &mut w, -32, 16, true, 16);
                pointer(&mut d, &mut w, 32, -16, true, 17);
            }
            4 => {
                key(&mut d, &mut w, TAB, true);
                key(&mut d, &mut w, ESC, true);
            }
            _ => {
                w.switch(App::Files).unwrap();
                w.switch(App::Notes).unwrap();
            }
        }
        let value = pointer(
            &mut d,
            &mut w,
            0,
            0,
            false,
            if cancel == 1 { 215 } else { 18 },
        );
        assert_eq!(value == Dispatch::Save, cancel == 0);
        assert!(w.captured[10].is_none());
        assert_eq!(pointer(&mut d, &mut w, 0, 0, false, 225), Dispatch::Ignored);
        pointer(&mut d, &mut w, 0, 0, true, 226);
        assert_eq!(pointer(&mut d, &mut w, 0, 0, false, 227), Dispatch::Save);
    }
}

#[test]
fn stop_stale_or_invalid_input_does_not_affect_touch_or_later_capture() {
    for mode in 0..=3 {
        let (mut docs, mut scratch) = ([0; 8192], [0; 8192]);
        let (mut w, mut d) = setup(&mut docs, &mut scratch);
        key(&mut d, &mut w, SHIFT, true);
        pointer(&mut d, &mut w, 0, 0, true, 10);
        let before = w.continuity();
        match mode {
            0 => d.retire(&mut w),
            1 => assert!(d.submit(&mut w, 1 << 56, 11).is_err()),
            2 => w.change(2, Change::Mode(EXTERNAL)).unwrap(),
            _ => w.change(2, Change::Inputs(KEYBOARD)).unwrap(),
        }
        if mode < 2 {
            assert_eq!(w.cursor, None);
        }
        let epoch = w.seat.epoch();
        w.change(epoch, Change::Undock(2, TOUCH)).unwrap();
        assert!(d.submit(&mut w, Report::EMPTY.pack().unwrap(), 12).is_err());
        assert!(
            !d.live && !d.left && d.capture.is_none() && d.keys.held == 0 && d.keys.blocked == 0
        );
        assert_eq!(w.continuity(), before);
        let epoch = w.seat.epoch();
        input::frame(
            &mut w,
            Frame {
                epoch,
                event: Event::Text(TOUCH, "ok"),
            },
            13,
        )
        .unwrap();
        w.change(epoch, Change::Dock(EXTERNAL, KEYBOARD | POINTER))
            .unwrap();
        let mut fresh = Desktop::bind(&w).unwrap();
        pointer(&mut fresh, &mut w, 10, 0, true, 15);
        assert!(d.submit(&mut w, Report::EMPTY.pack().unwrap(), 16).is_err());
        assert!(w.captured[10].is_some());
        assert_eq!(w.cursor, Some(Point { x: 330, y: 240 }));
    }
}

#[test]
fn selection_can_take_focus_and_continue_without_renewing_capture() {
    let (mut docs, mut scratch) = ([0; 8192], [0; 8192]);
    let (mut w, mut d) = setup(&mut docs, &mut scratch);
    tap(&mut d, &mut w, TAB);
    assert!(matches!(w.focus, Focus::Control(_)));
    let scene = Scene::new(&w);
    let body = scene.g.body;
    let font = scene.style.body;
    let first = font.measure("Ro");
    let last = font.measure("Route");
    pointer(
        &mut d,
        &mut w,
        (body.x - 320) as i16,
        (body.y + 5 - 240) as i16,
        true,
        10,
    );
    assert_eq!(d.pending(&w, 10), Some(Action::Edit));
    pointer(&mut d, &mut w, first as i16, 0, true, 11);
    assert_eq!(w.focus, Focus::Editor);
    assert_eq!(d.pending(&w, 11), None);
    assert_eq!(&w.note.text()[w.note.position().selection()], "Ro");
    pointer(&mut d, &mut w, (last - first) as i16, 0, true, 100);
    assert_eq!(&w.note.text()[w.note.position().selection()], "Route");
    pointer(&mut d, &mut w, -20, 0, true, 10 + CAPTURE_TICKS);
    assert_eq!(&w.note.text()[w.note.position().selection()], "Route");
    pointer(&mut d, &mut w, 0, 0, false, 11 + CAPTURE_TICKS);
    assert!(d.capture.is_none() && w.captured[10].is_none());
}
