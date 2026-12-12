//! Turn physical positions and relative reports into the same native
//! actions as the accessibility and synthetic connector paths.
#![forbid(unsafe_code)]
use super::{
    connector::{Event, Frame},
    display::{Contact, Display, Error, KEYBOARD, POINTER, Phase, Point},
    editor::Movement,
    input::{self, Dispatch, Key},
    report::*,
    ui::{Action, App},
    workspace::{Dialog, Failure, Focus, Workspace},
};

pub(crate) const CAPTURE_TICKS: u64 = 200;

#[derive(Default)]
pub(crate) struct KeyState {
    held: u128,
    blocked: u128,
}

impl KeyState {
    pub(crate) fn fence(&mut self) {
        self.blocked |= self.held;
        self.held = 0;
    }

    /// Both trusted presenters consume one edge at a time. Only a new
    /// nonmodifier make may yield a pair of active Shift and Control flags.
    pub(crate) fn press(&mut self, code: u8, down: bool) -> Option<(bool, bool)> {
        if !valid(code) {
            return None;
        }
        // Canonical reports guarantee 1..=127. A break never inserts text.
        let mask = 1u128 << code;
        if !down {
            self.held &= !mask;
            self.blocked &= !mask;
            return None;
        }
        if (self.held | self.blocked) & mask != 0 {
            return None;
        }
        // A continuing chord must not start typing into a fresh foreground.
        if self.blocked
            & ((1u128 << CTRL) | (1u128 << CTRL_R) | (1u128 << SHIFT) | (1u128 << SHIFT_R))
            != 0
        {
            self.blocked |= mask;
            return None;
        }
        self.held |= mask;
        if matches!(code, CTRL | CTRL_R | SHIFT | SHIFT_R) {
            return None;
        }
        let shift = self.held & ((1u128 << SHIFT) | (1u128 << SHIFT_R)) != 0;
        let ctrl = self.held & ((1u128 << CTRL) | (1u128 << CTRL_R)) != 0;
        Some((shift, ctrl))
    }
}

pub(crate) fn translate(at: &mut Point, display: Display, dx: i16, dy: i16) {
    at.x = at.x.saturating_add_signed(dx).min(display.width - 1);
    at.y = at.y.saturating_add_signed(dy).min(display.height - 1);
}

#[derive(Clone, Copy)]
struct Capture {
    until: u64,
    instance: u64,
    focus: Focus,
    dialog: Option<Dialog>,
    note: u32,
}
impl Capture {
    fn new(w: &Workspace<'_>, now: u64) -> Self {
        Self {
            until: now.saturating_add(CAPTURE_TICKS),
            instance: w.instance(w.app()).id,
            focus: w.focus,
            dialog: w.dialog,
            note: w.note.document(),
        }
    }
    fn current(&self, w: &Workspace<'_>, now: u64) -> bool {
        now < self.until
            && self.focus == w.focus
            && self.dialog == w.dialog
            && self.instance == w.instance(w.app()).id
            && self.note == w.note.document()
    }
}

pub struct Desktop {
    session: u64,
    epoch: u64,
    display: Display,
    keys: KeyState,
    at: Point,
    left: bool,
    capture: Option<Capture>,
    live: bool,
}

impl Desktop {
    pub fn bind(w: &Workspace<'_>) -> Result<Self, Failure> {
        let display = w.seat.active();
        if w.seat.inputs() != (KEYBOARD | POINTER)
            || display.id == super::workspace::PANEL.id
            || w.cursor.is_some()
        {
            return Err(Error::Input.into());
        }
        Ok(Self {
            session: w.continuity().session,
            epoch: w.seat.epoch(),
            display,
            keys: KeyState::default(),
            at: Point {
                x: display.width / 2,
                y: display.height / 2,
            },
            left: false,
            capture: None,
            live: true,
        })
    }

    fn same(&self, w: &Workspace<'_>) -> bool {
        w.continuity().session == self.session
            && w.seat.epoch() == self.epoch
            && w.seat.active() == self.display
            && w.seat.inputs() == (KEYBOARD | POINTER)
    }

    fn cancel(&mut self, w: &mut Workspace<'_>) {
        if self.capture.take().is_some() && self.same(w) {
            w.captured[10] = None;
            let _ = w.seat.contact(Contact {
                display: self.display.id,
                epoch: self.epoch,
                device: POINTER,
                slot: 0,
                phase: Phase::Cancel,
                position: self.at,
            });
        }
    }

    // A retired object cannot act on a new surface, even during cleanup.
    pub fn retire(&mut self, w: &mut Workspace<'_>) {
        if self.live && self.same(w) {
            w.cursor = None;
        }
        self.cancel(w);
        self.keys = KeyState::default();
        self.left = false;
        self.at = Point { x: 0, y: 0 };
        self.live = false;
    }

    pub fn tick(&mut self, w: &mut Workspace<'_>, now: u64) -> Result<(), Failure> {
        if !self.live || !self.same(w) {
            self.retire(w);
            return Err(Error::Stale.into());
        }
        if self.capture.is_some_and(|c| !c.current(w, now)) {
            self.cancel(w);
        }
        Ok(())
    }

    pub fn pending(&self, w: &Workspace<'_>, now: u64) -> Option<Action> {
        if self.live && self.left && self.same(w) && self.capture?.current(w, now) {
            w.captured[10]?.pending()
        } else {
            None
        }
    }

    pub fn submit(
        &mut self,
        w: &mut Workspace<'_>,
        word: u64,
        now: u64,
    ) -> Result<Dispatch, Failure> {
        self.tick(w, now)?;
        let prior = w.instance(w.app()).id;
        let result = match Report::parse(word) {
            Some(Report::Key { code, down }) => self.key(w, code, down, now),
            Some(Report::Pointer { dx, dy, left }) => self.pointer(w, dx, dy, left, now),
            None => {
                self.retire(w);
                return Err(Error::Input.into());
            }
        };
        if prior != w.instance(w.app()).id {
            self.cancel(w);
            self.keys.fence();
        }
        result
    }

    fn key(
        &mut self,
        w: &mut Workspace<'_>,
        code: u8,
        down: bool,
        now: u64,
    ) -> Result<Dispatch, Failure> {
        let Some((shift, ctrl)) = self.keys.press(code, down) else {
            return Ok(Dispatch::Ignored);
        };
        self.cancel(w);
        let key = if ctrl {
            match (code, shift) {
                (b'a', false) => Key::SelectAll,
                (b'x', false) => Key::Cut,
                (b'c', false) => Key::Copy,
                (b'v', false) => Key::Paste,
                (b'z', false) => Key::Undo,
                (b'y', false) | (b'z', true) => Key::Redo,
                (b's', false) => Key::Save,
                (b'n', false) => Key::New,
                (b'1'..=b'4', false) => Key::Switch(App::ALL[usize::from(code - b'1')]),
                _ => return Ok(Dispatch::Ignored),
            }
        } else {
            match code {
                ESC => Key::Escape,
                TAB => Key::Tab(shift),
                ENTER => Key::Enter,
                DELETE => Key::Delete,
                BACKSPACE => Key::Backspace,
                LEFT => Key::Move(Movement::Left, shift),
                RIGHT => Key::Move(Movement::Right, shift),
                UP => Key::Move(Movement::Up, shift),
                DOWN => Key::Move(Movement::Down, shift),
                _ => {
                    if matches!(w.focus, Focus::Control(_)) {
                        return Ok(Dispatch::Ignored);
                    }
                    let c = if shift { shifted(code) } else { code };
                    let text = [c];
                    let text = core::str::from_utf8(&text).map_err(|_| Failure::Unsupported)?;
                    return input::frame(
                        w,
                        Frame {
                            epoch: self.epoch,
                            event: Event::Text(KEYBOARD, text),
                        },
                        now,
                    );
                }
            }
        };
        input::key(w, self.epoch, key, now)
    }

    fn pointer(
        &mut self,
        w: &mut Workspace<'_>,
        dx: i16,
        dy: i16,
        left: bool,
        now: u64,
    ) -> Result<Dispatch, Failure> {
        translate(&mut self.at, self.display, dx, dy);
        let was = core::mem::replace(&mut self.left, left);
        let phase = if !was && left {
            self.capture = Some(Capture::new(w, now));
            Phase::Down
        } else if was && !left && self.capture.take().is_some() {
            Phase::Up
        } else if dx != 0 || dy != 0 {
            Phase::Move
        } else {
            return Ok(Dispatch::Ignored);
        };
        let c = Contact {
            display: self.display.id,
            epoch: self.epoch,
            device: POINTER,
            slot: 0,
            phase,
            position: self.at,
        };
        let result = input::contact(w, c, now);
        if result.is_err() {
            self.cancel(w);
        } else if phase == Phase::Move
            && w.app() == App::Notes
            && w.focus == Focus::Editor
            && w.captured[10].is_some_and(|press| press.selecting())
            && let Some(capture) = &mut self.capture
        {
            // The selection itself moved focus from the toolbar. Preserve
            // only this transition and never renew the original deadline.
            capture.focus = Focus::Editor;
        }
        result
    }
}

pub(crate) fn shifted(key: u8) -> u8 {
    const BASE: &[u8] = b"1234567890-=[]\\;'\x60,./";
    const MARK: &[u8] = b"!@#$%^&*()_+{}|:\"~<>?";
    const _: () = assert!(BASE.len() == MARK.len());
    if let Some(i) = BASE.iter().position(|&c| c == key) {
        MARK[i]
    } else {
        key.to_ascii_uppercase()
    }
}

#[cfg(test)]
#[path = "../../tests/adaptive/desktop.rs"]
mod tests;
