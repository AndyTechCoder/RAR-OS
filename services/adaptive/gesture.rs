//! Contact tracking in logical units. Only a completed tap can activate
//! a control. Dragging never invokes a file, a key or an edit operation.
#![forbid(unsafe_code)]
use super::{
    display::Point,
    editor::cluster_len,
    layout::Scene,
    ui::{Action, App},
    workspace::{Failure, Focus, Workspace},
};

const HOLD: u64 = 40;

#[derive(Clone, Copy)]
enum Mode {
    Pending,
    Cancelled,
    Scroll(i32),
    Selection(usize),
    Word,
}

#[derive(Clone, Copy)]
pub(super) struct Press {
    target: Option<Action>,
    start: Point,
    since: u64,
    content: bool,
    mode: Mode,
}

pub(super) enum Change {
    Tap(Action),
    View,
    None,
}

// Group neighboring letters or spaces. Punctuation, emoji and other
// symbols form one editor cluster each. A line break is a hard boundary.
fn word(text: &str, offset: usize) -> (usize, usize) {
    let mut end = 0;
    let mut first = 0;
    let mut prior = 0;
    while end < text.len() {
        let tail = &text[end..];
        let c = tail.chars().next().unwrap();
        let kind = if c.is_alphanumeric() || c == '_' {
            1
        } else if matches!(c, ' ' | '\t') {
            2
        } else {
            0
        };
        if kind == 0 || kind != prior {
            if end > offset {
                break;
            }
            first = end;
        }
        prior = kind;
        end += cluster_len(tail);
    }
    (first, end)
}

impl Press {
    #[cfg(rar_seat)]
    pub fn selecting(self) -> bool {
        matches!(self.mode, Mode::Selection(_))
    }
    #[cfg(rar_seat)]
    pub fn pending(self) -> Option<Action> {
        if matches!(self.mode, Mode::Pending) {
            self.target
        } else {
            None
        }
    }
    pub fn begin(w: &Workspace<'_>, start: Point, since: u64) -> Self {
        let s = Scene::new(w);
        let (x, y) = (i32::from(start.x), i32::from(start.y));
        let target = s.hit(x, y);
        let content = w.dialog.is_none()
            && s.g.body.contains(x, y)
            && match w.app() {
                App::Notes => target == Some(Action::Edit),
                App::Terminal | App::Files => true,
                _ => false,
            };
        Self {
            target,
            start,
            since,
            content,
            mode: Mode::Pending,
        }
    }

    pub fn update(
        &mut self,
        w: &mut Workspace<'_>,
        point: Point,
        touch: bool,
        up: bool,
        now: u64,
    ) -> Result<Change, Failure> {
        let (a, b) = (i32::from(self.start.x), i32::from(self.start.y));
        let (x, y) = (i32::from(point.x), i32::from(point.y));
        let (dx, dy) = ((x - a).abs(), (y - b).abs());
        let moved = dx.max(dy) >= if touch { 8 } else { 3 };
        if matches!(self.mode, Mode::Pending) {
            let s = Scene::new(w);
            let notes = self.content && w.app() == App::Notes;
            if notes && moved && (!touch || dx >= dy) {
                self.mode = Mode::Selection(s.position(a, b));
            } else if self.content && touch && moved && dy > dx {
                self.mode = Mode::Scroll(b);
            } else if moved || s.hit(x, y) != self.target {
                self.mode = Mode::Cancelled;
            } else if notes && touch && now.saturating_sub(self.since) >= HOLD {
                self.mode = Mode::Word;
            } else if up && let Some(action) = self.target {
                return Ok(Change::Tap(action));
            } else {
                return Ok(Change::None);
            }
        }
        if matches!(self.mode, Mode::Word) && moved {
            self.mode = Mode::Selection(Scene::new(w).position(a, b));
        }
        match self.mode {
            Mode::Scroll(ref mut last) => {
                let s = Scene::new(w);
                let h = if w.app() == App::Files {
                    s.file_height()
                } else {
                    s.style.body.line()
                };
                let rows = (*last - y) / h;
                if rows == 0 {
                    return Ok(Change::None);
                }
                // A move cannot traverse more than one display's height.
                // Consume motion at a boundary too, allowing immediate reversal.
                *last -= rows * h;
                for _ in 0..rows.unsigned_abs().min(32) {
                    w.perform(if rows > 0 { Action::Down } else { Action::Up }, now)?;
                }
            }
            Mode::Selection(anchor) => {
                let caret = Scene::new(w).position(x, y);
                w.note.select(anchor, caret)?;
                w.focus = Focus::Editor;
            }
            Mode::Word => {
                let offset = Scene::new(w).position(a, b);
                let (first, end) = word(w.note.text(), offset);
                w.note.select(first, end)?;
                w.focus = Focus::Editor;
            }
            Mode::Pending | Mode::Cancelled => return Ok(Change::None),
        }
        // Suppress another finger that began over old content, even when
        // scrolling happened to stop at the end of a list.
        w.captured.fill(None);
        Ok(Change::View)
    }
}

#[cfg(test)]
#[test]
fn hold_uses_cluster_and_line_boundaries() {
    let text = "Cafe\u{301} déjà 🏝️\nshore";
    for (at, want) in [
        (0, "Cafe\u{301}"),
        (2, "Cafe\u{301}"),
        (6, " "),
        (8, "déjà"),
        (14, "🏝️"),
        (text.len(), "shore"),
    ] {
        let (a, b) = word(text, at);
        assert_eq!(&text[a..b], want);
    }
    assert_eq!(word("", 0), (0, 0));
}
