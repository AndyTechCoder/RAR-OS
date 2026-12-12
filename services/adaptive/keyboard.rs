//! One native key map for all touch text fields. Carries no typed content.
#![forbid(unsafe_code)]
use super::{
    font::Face,
    paint::Canvas,
    theme::Style,
    ui::{Action, Node, Rect, Role},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Default)]
pub enum Keys {
    #[default]
    Letters,
    Capitals,
    Symbols,
    Accents,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Return {
    Enter,
    Done,
    Send,
    Save,
}
impl Return {
    fn label(self) -> &'static str {
        match self {
            Self::Enter => "Enter",
            Self::Done => "Done",
            Self::Send => "Send",
            Self::Save => "Save",
        }
    }
}

pub fn bounds(screen: Rect) -> Rect {
    let h = (screen.h * 4 / 10).clamp(112, 234).min(screen.h);
    Rect::new(screen.x, screen.bottom() - h, screen.w, h)
}

impl Keys {
    pub fn toggle(&mut self, action: Action) {
        use Keys::*;
        *self = match (action, *self) {
            (Action::Shift, Letters) => Capitals,
            (Action::Shift, Capitals) => Letters,
            (Action::Shift, Symbols) => Accents,
            (Action::Shift, Accents) => Symbols,
            (Action::Layer, Letters | Capitals) => Symbols,
            (Action::Layer, Symbols | Accents) => Letters,
            _ => *self,
        };
    }
    pub fn consumed(&mut self) {
        if matches!(*self, Self::Capitals | Self::Accents) {
            *self = Self::Letters;
        }
    }
    fn symbol(self) -> bool {
        matches!(self, Self::Symbols | Self::Accents)
    }

    pub fn visit(self, region: Rect, primary: Return, mut emit: impl FnMut(Node<'static>)) {
        if region.empty() {
            return;
        }
        let b = region.inset(1, 2);
        let rows = match self {
            Self::Letters => ["1234567890", "qwertyuiop", "asdfghjkl", "⇧zxcvbnm⌫"],
            Self::Capitals => ["1234567890", "QWERTYUIOP", "ASDFGHJKL", "⇧ZXCVBNM⌫"],
            Self::Symbols => ["!@#$%&*()?", "-/:;_+=\"'~", "[]<>\\|^·…", "⇧×✓¿¡’—•⌫"],
            Self::Accents => ["áéíóúñçüäö", "àèìòùâêîôû", "ãåæøõýÿëï", "⇧čšžřłßα⌫"],
        };
        // Each row spans twenty half units. Shared edges are computed
        // from the same integer fraction so neighboring keys never overlap.
        for (i, row) in rows.into_iter().chain(["⤓§, .↵"]).enumerate() {
            let y = b.y + i as i32 * b.h / 5;
            let bottom = b.y + (i as i32 + 1) * b.h / 5;
            let mut col = i32::from(i == 2);
            for (index, ch) in row.char_indices() {
                let (name, action, width, selected) = match ch {
                    '⇧' => (
                        match self {
                            Self::Symbols => "Accents",
                            Self::Accents => "Symbols",
                            _ => "Shift",
                        },
                        Action::Shift,
                        3,
                        matches!(self, Self::Capitals | Self::Accents),
                    ),
                    '⌫' => ("Backspace", Action::Erase, 3, false),
                    '⤓' => ("Hide keyboard", Action::Keyboard, 3, false),
                    '§' => (
                        if self.symbol() { "Letters" } else { "Symbols" },
                        Action::Layer,
                        3,
                        false,
                    ),
                    ' ' => ("Space", Action::Key(' '), 6, false),
                    '↵' => (primary.label(), Action::Submit, 4, false),
                    _ => (
                        &row[index..index + ch.len_utf8()],
                        Action::Key(ch),
                        2,
                        false,
                    ),
                };
                let start = b.x + col * b.w / 20;
                col += width;
                let area = Rect::new(start, y, b.x + col * b.w / 20 - start, bottom - y);
                emit(Node::new(name, Role::Button, area, action).selected(selected));
            }
        }
    }

    pub fn hit(self, region: Rect, x: i32, y: i32) -> Option<Action> {
        if !region.contains(x, y) {
            return None;
        }
        let mut key = None;
        self.visit(region, Return::Enter, |n| {
            if n.bounds.contains(x, y) {
                key = Some(n.action)
            }
        });
        key
    }

    pub fn draw(self, c: &mut Canvas<'_>, r: Rect, st: Style, primary: Return) {
        if c.limit().clip(r).empty() {
            return;
        }
        c.fill(r, st.color.pane);
        self.visit(r, primary, |key| self.draw_key(c, key, st));
    }

    pub fn draw_key(self, c: &mut Canvas<'_>, n: Node<'_>, st: Style) {
        if c.limit().clip(n.bounds).empty() {
            return;
        }
        let p = st.color;
        let r = n.bounds.inset(2, 2);
        let (x, y) = r.center();
        let radius = (st.item_corner - 4).clamp(3, 9);
        let accent = n.action == Action::Submit || n.selected;
        let (ink, bg) = if !n.enabled {
            (p.muted, p.pane)
        } else if accent {
            (p.on_accent, p.accent)
        } else if matches!(n.action, Action::Key(_)) {
            (p.ink, p.paper)
        } else {
            (p.accent, p.selected)
        };
        if st.high_contrast && (!accent || !n.enabled) {
            c.rounded(r, radius, p.rule);
            c.rounded(r.inset(1, 1), radius - 1, bg);
        } else {
            c.rounded(Rect { y: r.y + 1, ..r }, radius, p.rule);
            c.rounded(r, radius, bg);
        }
        let text = match n.action {
            Action::Keyboard => {
                c.path((x, y), &[(-6, -2), (0, 4), (6, -2)], 2, ink);
                return;
            }
            Action::Erase => {
                c.path(
                    (x, y),
                    &[(-9, 0), (-4, -6), (8, -6), (8, 6), (-4, 6), (-9, 0)],
                    2,
                    ink,
                );
                c.path((x, y), &[(-1, -3), (5, 3)], 1, ink);
                c.path((x, y), &[(-1, 3), (5, -3)], 1, ink);
                return;
            }
            Action::Shift if self.symbol() => {
                if self == Self::Symbols {
                    "é"
                } else {
                    "#+="
                }
            }
            Action::Shift => {
                c.path(
                    (x, y),
                    &[
                        (0, -7),
                        (8, 1),
                        (4, 1),
                        (4, 7),
                        (-4, 7),
                        (-4, 1),
                        (-8, 1),
                        (0, -7),
                    ],
                    2,
                    ink,
                );
                return;
            }
            Action::Layer => {
                if self.symbol() {
                    "ABC"
                } else {
                    "#+="
                }
            }
            _ => n.name,
        };
        let face = if matches!(n.action, Action::Submit | Action::Layer) {
            st.label
        } else {
            st.body
        };
        let face = if face.measure(text) <= r.w {
            face
        } else if st.meta.measure(text) <= r.w {
            st.meta
        } else {
            Face::regular(10)
        };
        c.label(r, text, face, ink, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keys_have_unique_nonoverlapping_targets_and_names_at_every_scale() {
        for (width, height) in [(320, 480), (290, 436), (256, 384)] {
            let region = bounds(Rect::new(0, 0, width, height));
            for page in [Keys::Letters, Keys::Capitals, Keys::Symbols, Keys::Accents] {
                let mut keys = vec![];
                page.visit(region, Return::Send, |n| keys.push(n));
                assert_eq!(keys.len(), 44);
                for (i, n) in keys.iter().enumerate() {
                    assert!(!n.name.is_empty() && n.enabled);
                    assert!(n.bounds.w >= 25 && n.bounds.h >= 29);
                    assert_eq!(n.bounds.clip(region), n.bounds);
                    let (x, y) = n.bounds.center();
                    assert_eq!(page.hit(region, x, y), Some(n.action));
                    for prior in &keys[..i] {
                        assert!(n.bounds.clip(prior.bounds).empty());
                        assert_ne!(n.action, prior.action);
                    }
                }
                assert_eq!(page.hit(region, width - 5, region.y - 1), None);
            }
        }
    }
    #[test]
    fn shift_and_accent_are_one_shot_and_punctuation_is_sticky() {
        let mut keys = Keys::Letters;
        keys.toggle(Action::Shift);
        assert_eq!(keys, Keys::Capitals);
        keys.consumed();
        assert_eq!(keys, Keys::Letters);
        keys.toggle(Action::Layer);
        keys.consumed();
        assert_eq!(keys, Keys::Symbols);
        keys.toggle(Action::Shift);
        assert_eq!(keys, Keys::Accents);
        keys.consumed();
        assert_eq!(keys, Keys::Letters);
    }
}
