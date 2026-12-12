//! Single-line editing geometry. The surface retains only byte offsets.
//! Normalize to the cluster *after* a seam when an insertion or deletion
//! joins graphemes across it. All callers limit text to 511 UTF-8 bytes.
#![forbid(unsafe_code)]
use super::super::services::{
    editor::{cluster_len, without_last},
    font::Face,
    ui::Rect,
};
use core::ops::Range;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Span {
    pub anchor: usize,
    pub caret: usize,
}
impl Span {
    pub fn at(at: usize) -> Self {
        Self {
            anchor: at,
            caret: at,
        }
    }
    pub fn range(self) -> Range<usize> {
        self.anchor.min(self.caret)..self.anchor.max(self.caret)
    }
    pub fn normalize(self, text: &str) -> Self {
        let align = |wanted: usize| {
            if wanted >= text.len() {
                return text.len();
            }
            let mut at = 0;
            while at < wanted {
                at += cluster_len(&text[at..]);
            }
            at
        };
        let caret = align(self.caret);
        let anchor = if self.anchor == self.caret {
            caret
        } else {
            align(self.anchor)
        };
        Self { anchor, caret }
    }
    pub fn advance(self, text: &str, key: u8) -> Self {
        let now = self.normalize(text);
        let at = now.caret;
        let extent = now.range();
        let caret = match key {
            10 if !extent.is_empty() => extent.start,
            11 if !extent.is_empty() => extent.end,
            10 | 21 => without_last(&text[..at]).len(),
            11 | 22 => at + cluster_len(&text[at..]),
            14 | 25 => 0,
            15 | 26 => text.len(),
            27 => {
                return Self {
                    anchor: 0,
                    caret: text.len(),
                };
            }
            _ => return now,
        };
        let anchor = if matches!(key, 21 | 22 | 25 | 26) {
            now.anchor
        } else {
            caret
        };
        Self { anchor, caret }
    }
    pub fn deletion(self, text: &str, backward: bool) -> Range<usize> {
        let now = self.normalize(text);
        if now.anchor != now.caret {
            return now.range();
        }
        now.advance(text, if backward { 21 } else { 22 }).range()
    }
}

// Terminal line uses field 0. A semantic node always has a nonzero ID.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Selection {
    pub field: u32,
    pub span: Span,
}
impl Selection {
    pub fn resolve(selection: Option<Self>, field: u32, text: &str) -> Span {
        selection
            .filter(|s| s.field == field)
            .map_or_else(|| Span::at(text.len()), |s| s.span.normalize(text))
    }
}

#[derive(Clone, Copy)]
pub struct Line {
    pub rect: Rect,
    pub face: Face,
    pub origin: i32,
    pub caret: i32,
    pub anchor: i32,
}
impl Line {
    // Use whole clusters for the left-hand scroll step. Hit testing and
    // rendering share the same origin even at a fractional physical scale.
    pub fn new(rect: Rect, face: Face, text: &str, span: Span) -> Self {
        let span = span.normalize(text);
        let prefix = &text[..span.caret];
        let width = face.measure(prefix);
        let mut caret = width;
        let mut tail = prefix;
        while caret + 4 > rect.w && !tail.is_empty() {
            let n = cluster_len(tail);
            caret -= face.measure(&tail[..n]);
            tail = &tail[n..];
        }
        let origin = rect.x + caret - width;
        let anchor = if span.anchor == span.caret {
            width
        } else {
            face.measure(&text[..span.anchor])
        };
        Self {
            rect,
            face,
            origin,
            caret: origin + width,
            anchor: origin + anchor,
        }
    }
    pub fn hit(self, text: &str, x: i32) -> usize {
        self.face.hit(text, x.saturating_sub(self.origin))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_key_range_and_visible_hit_lands_on_a_cluster() {
        for text in [
            "",
            "a",
            "a\u{301}i",
            "中é 🌟e\u{301}𐐀",
            "🏊🏾🇪🇸🇺🇸ʕ",
            "a very long line for a small screen",
        ] {
            let mut stops = vec![0];
            let mut at = 0;
            while at < text.len() {
                at += cluster_len(&text[at..]);
                stops.push(at);
            }
            for at in 0..=text.len() + 1 {
                let expected = *stops.iter().find(|&&n| n >= at).unwrap_or(&text.len());
                let current = Span::at(at).normalize(text);
                assert_eq!(current, Span::at(expected));
                for key in [10, 11, 14, 15, 21, 22, 25, 26, 27] {
                    let moved = current.advance(text, key);
                    assert!(stops.contains(&moved.anchor) && stops.contains(&moved.caret));
                    for backwards in [true, false] {
                        let del = moved.deletion(text, backwards);
                        assert!(
                            del.start <= del.end
                                && stops.contains(&del.start)
                                && stops.contains(&del.end)
                        );
                    }
                }
                for width in [24, 41, 167] {
                    let rect = Rect::new(17, 40, width, 42);
                    let line = Line::new(rect, Face::regular(17), text, current);
                    assert!((rect.x..rect.right() - 2).contains(&line.caret));
                    assert_eq!(line.hit(text, line.caret), expected);
                    for x in rect.x - 2..rect.right() + 2 {
                        assert!(stops.contains(&line.hit(text, x)));
                    }
                }
            }
        }
    }
    #[test]
    fn merging_clusters_at_a_seam_and_reversing_the_selection() {
        let text = "x\u{301}y";
        assert_eq!(Span::at(1).normalize(text), Span::at(3));
        assert_eq!(Span::at(3).deletion(text, true), 0..3);
        assert_eq!(Span::at(0).deletion(text, false), 0..3);
        let all = Span::at(4).advance(text, 25);
        assert_eq!(all.range(), 0..4);
        assert_eq!(all.advance(text, 10), Span::at(0));
        assert_eq!(all.advance(text, 11), Span::at(4));
        assert_eq!(
            all.advance(text, 22),
            Span {
                anchor: 4,
                caret: 3
            }
        );
        assert_eq!(all.advance(text, 22).advance(text, 22), Span::at(4));
    }
}
