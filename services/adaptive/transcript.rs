//! One bounded, inert response. Count and paint use identical wrapping,
//! including the join between output streams and partial UTF-8 sequences.
#![forbid(unsafe_code)]
use super::super::contract::view::legible;
use super::{Canvas, Face, Ink, Rect, State, Window};

pub(super) struct Flow {
    pub heading: i32,
    pub area: Rect,
    pub max: i32,
    face: Face,
}
impl Flow {
    pub fn new(w: Window, state: State, stdout: &[u8], stderr: &[u8]) -> Self {
        let face = w.style.body;
        let row = face.line();
        let interior = w.content.inset(15, 13);
        let footer = if state == State::Input { 52 } else { 0 };
        let heading = if interior.h >= 34 + row + footer {
            34
        } else {
            0
        };
        let area = Rect::new(
            interior.x,
            interior.y + heading,
            interior.w,
            interior.h - heading - footer,
        );
        let mut flow = Self {
            heading,
            area,
            max: 0,
            face,
        };
        let count = flow.lines(stdout, |_, _, _| {}) + flow.lines(stderr, |_, _, _| {});
        let capacity = (area.h / row).max(1);
        flow.max = (count - capacity).max(0) * row;
        flow
    }
    fn lines(&self, mut bytes: &[u8], mut emit: impl FnMut(i32, i32, char)) -> i32 {
        let (mut x, mut y) = (0, 0);
        let mut glyph = |ch: char| {
            let width = self.face.advance(ch);
            if ch == '\n' || x + width > self.area.w {
                x = 0;
                y += 1;
            }
            if ch != '\n' {
                emit(x, y, ch);
                x += width;
            }
        };
        // A fixed-width record may be padded on the right. Only interior
        // spaces advance into another visual row. Preserve explicit newlines.
        let mut padding = 0;
        let mut put = |ch: char| {
            if ch == ' ' {
                padding += 1;
                return;
            }
            if ch != '\n' {
                for _ in 0..padding {
                    glyph(' ');
                }
            }
            padding = 0;
            glyph(ch);
        };
        while !bytes.is_empty() {
            let n = core::str::from_utf8(bytes).map_or_else(|e| e.valid_up_to(), |s| s.len());
            if let Ok(text) = core::str::from_utf8(&bytes[..n]) {
                for ch in text.chars() {
                    put(
                        if ch == '\n' || !ch.is_control() && legible(ch.encode_utf8(&mut [0; 4])) {
                            ch
                        } else {
                            '?'
                        },
                    );
                }
            }
            bytes = &bytes[n..];
            if let Some((_, rest)) = bytes.split_first() {
                put('?');
                bytes = rest;
            }
        }
        y + i32::from(x > 0 || padding != 0)
    }
    pub fn paint(
        &self,
        c: &mut Canvas<'_>,
        history: i32,
        out: (&[u8], Ink),
        err: (&[u8], Ink),
        accent: Ink,
    ) {
        let a = self.area;
        let row = self.face.line();
        let start = self.max - history.clamp(0, self.max);
        c.clip(a, |c| {
            let mut top = a.y - start;
            for (bytes, color) in [out, err] {
                top += row
                    * self.lines(bytes, |x, index, ch| {
                        let y = top + index * row;
                        if y < a.bottom() && y + row > a.y {
                            c.text(a.x + x, y, ch.encode_utf8(&mut [0; 4]), self.face, color);
                        }
                    });
            }
        });
        if self.max > 0 {
            // Keep the thumb in the padding, outside both text and input.
            let height = (a.h * a.h / (a.h + self.max)).max(10);
            let y = a.y + start * (a.h - height) / self.max;
            c.rounded(Rect::new(a.right() + 5, y, 4, height), 2, accent);
        }
    }
}

pub fn limit(w: Window, state: State, stdout: &[u8], stderr: &[u8]) -> i32 {
    if stdout.len() > 2048 || stderr.len() > 1024 {
        return 0;
    }
    Flow::new(w, state, stdout, stderr).max
}

/// Page along complete rows. The keyboard can leave just one line of
/// output. After a drag, align in the requested direction before moving
/// through any wholly visible rows.
pub fn page(w: Window, state: State, stdout: &[u8], stderr: &[u8], earlier: bool) -> i32 {
    if stdout.len() > 2048 || stderr.len() > 1024 {
        return 0;
    }
    let flow = Flow::new(w, state, stdout, stderr);
    let row = flow.face.line();
    let step = (flow.area.h / row).max(1) * row;
    let from = w.history.clamp(0, flow.max);
    let aligned = if earlier {
        (from / row) * row + step
    } else {
        ((from + row - 1) / row) * row - step
    };
    aligned.clamp(0, flow.max)
}
