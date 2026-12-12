//! Native checklist geometry shared by keyboard focus, touch, pointer and
//! paint. Only the caller can deliver a command to an application.
#![forbid(unsafe_code)]
use super::{Canvas, Face, Ink, Rect, Window, entry, outline};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Control {
    Check(u8),
    Rename(u8),
    Cancel,
    Field,
    Save,
}

const LIST: [Control; 6] = [
    Control::Check(0),
    Control::Rename(0),
    Control::Check(1),
    Control::Rename(1),
    Control::Check(2),
    Control::Rename(2),
];
const EDIT: [Control; 3] = [Control::Field, Control::Save, Control::Cancel];

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Focus {
    pub control: Option<Control>,
    pub editing: Option<u8>,
}

impl Focus {
    pub fn tab(&mut self, forward: bool) {
        let choices = if self.editing.is_some() {
            &EDIT[..]
        } else {
            &LIST[..]
        };
        let here = choices.iter().position(|&c| self.control == Some(c));
        let count = choices.len();
        let next = if forward {
            here.map_or(0, |i| (i + 1) % count)
        } else {
            (here.unwrap_or(0) + count - 1) % count
        };
        self.control = Some(choices[next]);
    }
    pub fn field(self) -> bool {
        self.editing.is_some() && self.control == Some(Control::Field)
    }
    pub fn navigate(&mut self, key: u8) {
        if matches!(key, 3 | 4) || self.editing.is_some() {
            self.tab(matches!(key, 3 | 13));
            return;
        }
        let Some(here) = LIST.iter().position(|&c| Some(c) == self.control) else {
            self.tab(matches!(key, 11 | 13));
            return;
        };
        let pos = match key {
            10 => here & !1,
            11 => here | 1,
            12 => (here + 4) % 6,
            13 => (here + 2) % 6,
            _ => return,
        };
        self.control = Some(LIST[pos]);
    }
    pub fn hit(self, w: Window, x: i32, y: i32) -> Option<Control> {
        let choices = if self.editing.is_some() {
            &EDIT[..]
        } else {
            &LIST[..]
        };
        choices.iter().copied().find(|&v| area(w, v).contains(x, y))
    }
}

pub struct Model<'a> {
    pub labels: [&'a str; 3],
    pub checked: [bool; 3],
    pub focus: Focus,
    pub draft: &'a str,
    pub can_save: bool,
}

impl Model<'_> {
    pub(super) fn valid(&self) -> bool {
        self.labels
            .iter()
            .all(|label| !label.is_empty() && label.len() <= 32)
            && match self.focus.editing {
                None => {
                    self.draft.is_empty() && self.focus.control.is_none_or(|c| LIST.contains(&c))
                }
                Some(i) => {
                    i < 3
                        && self.draft.len() <= 32
                        && self.focus.control.is_some_and(|c| EDIT.contains(&c))
                }
            }
    }
}

fn top(w: Window) -> i32 {
    let body = w.content;
    (body.h - 3 * 62).clamp(44, 108)
}
pub fn area(w: Window, control: Control) -> Rect {
    let r = w.content;
    match control {
        Control::Field => {
            let field = w.field();
            Rect {
                w: field.w - 44,
                ..field
            }
        }
        Control::Save => w.send(),
        Control::Cancel => Rect::new(r.right() - 84, r.y, 84, 44),
        Control::Check(i) | Control::Rename(i) => {
            if i >= 3 {
                return Rect::default();
            }
            let body = top(w);
            let y = |index: i32| r.y + body + (r.h - body) * index / 3;
            let at = y(i32::from(i));
            let h = y(i32::from(i) + 1) - at;
            let edit = if r.w >= 425 { 116 } else { 48 };
            if matches!(control, Control::Check(_)) {
                Rect::new(r.x, at, r.w - edit, h)
            } else {
                Rect::new(r.right() - edit, at, edit, h)
            }
        }
    }
}

fn tick(c: &mut Canvas<'_>, x: i32, y: i32, ink: Ink) {
    c.path((x, y), &[(-6, 0), (-2, 4), (6, -5)], 2, ink);
}
fn pencil(c: &mut Canvas<'_>, x: i32, y: i32, ink: Ink) {
    c.path(
        (x, y),
        &[(-8, 8), (-6, 2), (4, -8), (8, -4), (-2, 6), (-8, 8)],
        2,
        ink,
    );
    c.line((x + 1, y - 5), (x + 5, y - 1), 2, ink);
}
fn case(c: &mut Canvas<'_>, x: i32, y: i32, scale: i32, ink: Ink, strap: Ink) {
    let r = Rect::new(x - 10 * scale, y - 6 * scale, 20 * scale, 14 * scale);
    c.rounded(
        Rect::new(x - 5 * scale, r.y - 4 * scale, 10 * scale, 6 * scale),
        2 * scale,
        ink,
    );
    c.rounded(
        Rect::new(x - 3 * scale, r.y - 2 * scale, 6 * scale, 4 * scale),
        scale,
        strap,
    );
    c.rounded(r, 3 * scale, ink);
    for offset in [-6, 4] {
        c.fill(Rect::new(x + scale * offset, r.y, 2 * scale, r.h), strap);
    }
    c.rounded(
        Rect::new(x - 2 * scale, y - scale, 4 * scale, 3 * scale),
        scale,
        strap,
    );
}

pub(super) fn icon(c: &mut Canvas<'_>, x: i32, y: i32) {
    case(c, x, y + 1, 1, 0xffffff, 0xb45132);
}

fn editor(c: &mut Canvas<'_>, w: Window, model: &Model<'_>) {
    let r = w.content;
    let st = w.style;
    let p = st.color;
    let caption = Rect::new(r.x + 4, r.y, r.w - 90, 44);
    c.label(caption, "Rename", st.heading, p.ink, false);
    let cancel = area(w, Control::Cancel);
    let focus = model.focus.control;
    if focus == Some(Control::Cancel) {
        outline(c, cancel, st.item_corner, p.accent, p.selected, 2);
    }
    c.label(cancel, "Cancel", st.label, p.accent, true);
    let field = w.field();
    let edge = if !model.can_save { p.warning } else { p.accent };
    let top = caption.bottom() + 3;
    if field.y - top >= 32 {
        let block = Rect::new(r.x + 8, top, r.w - 16, field.y - top);
        let name = match model.focus.editing {
            Some(0) => "Item 1",
            Some(1) => "Item 2",
            _ => "Item 3",
        };
        c.label(
            block,
            if model.can_save {
                name
            } else {
                "Enter a short name"
            },
            st.label,
            if model.can_save { p.muted } else { p.warning },
            false,
        );
    }
    outline(
        c,
        field,
        st.item_corner,
        edge,
        p.paper,
        if focus == Some(Control::Field) { 2 } else { 1 },
    );
    entry(c, w.line(model.draft), model.draft, p.ink, p.selected);
    let save = area(w, Control::Save);
    if focus == Some(Control::Save) {
        c.rounded(save.inset(2, 2), st.item_corner, p.selected);
    }
    let (x, y) = (save.x + 22, save.y + 22);
    c.disc(x, y, 15, if model.can_save { p.accent } else { p.pane });
    tick(c, x, y, if model.can_save { p.on_accent } else { p.muted });
}

pub(super) fn paint(c: &mut Canvas<'_>, w: Window, model: Model<'_>) {
    if model.focus.editing.is_some() {
        editor(c, w, &model);
        return;
    }
    let r = w.content;
    let st = w.style;
    let p = st.color;
    let count = model.checked.into_iter().filter(|v| *v).count();
    let summary = [
        "0 of 3 packed",
        "1 of 3 packed",
        "2 of 3 packed",
        "Ready to go",
    ][count];
    let h = top(w);
    let left = r.x + 4;
    let space = r.w - 8;
    let art = st.cover && h >= 78 && st.heading.measure(summary) + 70 <= space;
    if art {
        case(c, r.right() - 30, r.y + h / 2 - 6, 2, p.accent, p.paper);
    }
    let title = Rect::new(left, r.y, space - if art { 62 } else { 0 }, h - 14);
    c.label(title, summary, st.heading, p.ink, false);
    for i in 0..3 {
        let x = |n: i32| left + space * n / 3;
        let block = Rect::new(x(i), r.y + h - 12, x(i + 1) - x(i) - 4, 5);
        c.rounded(
            block,
            2,
            if (i as usize) < count {
                p.accent
            } else {
                p.rule
            },
        );
    }
    for (i, &label) in model.labels.iter().enumerate() {
        let checked = model.checked[i];
        let check = Control::Check(i as u8);
        let edit = Control::Rename(i as u8);
        let row = area(w, check);
        let control = area(w, edit);
        let gap = ((row.h - 44) / 2).clamp(0, 5);
        let body = Rect::new(r.x, row.y + gap, r.w, row.h - 2 * gap);
        let bg = if checked { p.selected } else { p.pane };
        c.rounded(body, st.item_corner, bg);
        for (index, rect) in [(check, row), (edit, control)] {
            if model.focus.control == Some(index) {
                outline(c, rect.inset(0, gap), st.item_corner, p.accent, bg, 2);
            }
        }
        let y = row.y + row.h / 2;
        let x = row.x + 23;
        if checked {
            c.rounded(Rect::new(x - 11, y - 11, 22, 22), 6, p.accent);
            tick(c, x, y, p.on_accent);
        } else {
            outline(c, Rect::new(x - 11, y - 11, 22, 22), 6, p.muted, bg, 2);
        }
        if control.w > 48 {
            pencil(c, control.x + 19, y, p.accent);
            c.label(
                Rect::new(control.x + 36, body.y, control.w - 40, body.h),
                "Rename",
                st.label,
                p.accent,
                false,
            );
        } else {
            pencil(c, control.x + control.w / 2, y, p.accent);
        }
        let title = Rect::new(row.x + 42, body.y, row.w - 46, body.h);
        let fits = |face: Face| {
            super::wrapped(label, face, title.w).count() as i32 * face.line() <= title.h - 4
        };
        if fits(st.body) {
            super::paragraph(c, title, label, st.body, p.ink, false);
        } else if !st.large && fits(Face::regular(13)) {
            super::paragraph(c, title, label, Face::regular(13), p.ink, false);
        } else {
            c.label(title, label, st.body, p.ink, false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::{
        contract::{bridge::Route, protocol::Item},
        services::{
            font::Cache,
            ui::{Preferences, Theme},
        },
        surface::Hit,
    };
    use super::super::{Content, draw};
    use super::*;

    fn check_areas(w: Window, mut f: Focus, controls: &[Control]) {
        let original = f;
        for (i, &c) in controls.iter().enumerate() {
            let r = area(w, c);
            assert!(r.w >= 44 && r.h >= 44, "{c:?} {r:?} {:?}", w.content);
            assert_eq!(r.clip(w.content), r);
            for &prior in &controls[..i] {
                assert!(area(w, prior).clip(r).empty());
            }
            for (x, y) in [(r.x, r.y), r.center(), (r.right() - 1, r.bottom() - 1)] {
                assert_eq!(w.hit(x, y), Some(Hit::Body));
                assert_eq!(f.hit(w, x, y), Some(c));
            }
            f.tab(true);
            assert_eq!(f.control, Some(c));
        }
        f.tab(true);
        assert_eq!(f.control, Some(controls[0]));
        let mut back = original;
        for &c in controls.iter().rev() {
            back.tab(false);
            assert_eq!(back.control, Some(c));
        }
    }

    #[test]
    fn target_bounds_keyboard_order_and_back_edges_match_in_both_display_classes() {
        for large_text in [false, true] {
            for width in [256, 290, 320, 499, 500, 512, 581, 640] {
                for height in 384..=480 {
                    let prefs = Preferences {
                        large_text,
                        ..Preferences::STANDARD
                    };
                    let w =
                        Window::new(width, height, prefs, Item::Packing, Route::Adapted).unwrap();
                    check_areas(w, Focus::default(), &LIST);
                    for view in [w, w.editing().unwrap()] {
                        check_areas(
                            view,
                            Focus {
                                editing: Some(2),
                                control: None,
                            },
                            &EDIT,
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn presentation_accepts_only_the_registered_widget_class_and_bounded_model() {
        let mut font = Cache::new();
        let mut buf = vec![0; 640 * 480 + 1];
        let model = |i| Model {
            labels: ["Water", "12 café", "12345678901234567890123456789012"],
            checked: [true, false, true],
            focus: Focus {
                control: Some(Control::Field),
                editing: Some(i),
            },
            draft: "café",
            can_save: true,
        };
        for (width, height) in [(256, 384), (320, 480), (640, 480)] {
            for theme in [Theme::Paper, Theme::Ink, Theme::Contrast] {
                for large_text in [false, true] {
                    let prefs = Preferences {
                        theme,
                        large_text,
                        ..Preferences::STANDARD
                    };
                    let first =
                        Window::new(width, height, prefs, Item::PackingUpdate, Route::Adapted)
                            .unwrap();
                    for (item, route) in [
                        (Item::Packing, Route::Direct),
                        (Item::Journal, Route::Adapted),
                    ] {
                        let wrong = Window::new(width, height, prefs, item, route).unwrap();
                        assert!(!draw(
                            wrong,
                            Content::Checklist(model(0)),
                            &mut buf,
                            &mut font,
                            wrong.screen
                        ));
                    }
                    assert!(!draw(
                        first,
                        Content::Checklist(model(3)),
                        &mut buf,
                        &mut font,
                        first.screen
                    ));
                    for edit in [false, true] {
                        let w = if edit {
                            first.editing().unwrap()
                        } else {
                            first
                        };
                        let m = if edit {
                            model(1)
                        } else {
                            Model {
                                focus: Focus::default(),
                                draft: "",
                                can_save: false,
                                ..model(1)
                            }
                        };
                        buf.fill(u32::MAX);
                        assert!(draw(
                            w,
                            Content::Checklist(m),
                            &mut buf,
                            &mut font,
                            w.screen
                        ));
                        let len = usize::from(width) * usize::from(height);
                        assert_eq!(buf[len], u32::MAX);
                        for y in w.content.y..w.content.bottom() {
                            let start = y as usize * usize::from(width) + w.content.x as usize;
                            assert!(!buf[start..start + w.content.w as usize].contains(&u32::MAX));
                        }
                    }
                }
            }
        }
    }
}
