//! Presentation for the native calculator. The same semantic cells drive
//! hit testing, ordered focus and paint. The client never supplies labels,
//! colors, routes or document identifiers.
#![forbid(unsafe_code)]

use super::{
    calculator_api::{Issue, Key, Op},
    font::Face,
    layout::{Cell, Geometry, Look, Scene},
    paint::{Canvas, mix},
    ui::{Action, Node, Rect, Role},
    workspace::Workspace,
};

const GRID: [(&str, Key); 20] = [
    ("All clear", Key::Clear),
    ("Change sign", Key::Negate),
    ("Percent", Key::Percent),
    ("Divide", Key::Apply(Op::Divide)),
    ("7", Key::Digit(7)),
    ("8", Key::Digit(8)),
    ("9", Key::Digit(9)),
    ("Multiply", Key::Apply(Op::Multiply)),
    ("4", Key::Digit(4)),
    ("5", Key::Digit(5)),
    ("6", Key::Digit(6)),
    ("Subtract", Key::Apply(Op::Subtract)),
    ("1", Key::Digit(1)),
    ("2", Key::Digit(2)),
    ("3", Key::Digit(3)),
    ("Add", Key::Apply(Op::Add)),
    ("0", Key::Digit(0)),
    ("Decimal point", Key::Point),
    ("Erase digit", Key::Erase),
    ("Equals", Key::Equals),
];

pub fn readout(g: Geometry) -> Rect {
    let m = g.main;
    let space = (m.h - 5 * 44 - 6).max(0);
    Rect::new(m.x, m.y, m.w, (m.h * 29 / 100).min(space))
}

pub fn visit<'a>(w: &'a Workspace<'_>, g: Geometry, push: &mut impl FnMut(Cell<'a>)) {
    let h = readout(g);
    let mut add = |node| {
        push(Cell {
            node,
            look: Look::Pad,
        })
    };
    if h.h < 72 || h.w < 218 {
        add(Node::new(
            "More space needed",
            Role::Status,
            g.main,
            Action::None,
        ));
        return;
    }
    let inset = if h.w >= 300 { 14 } else { 9 };
    let top = h.y + (h.h - 74).max(0) / 5;
    let button = Rect::new(h.right() - inset - 101, top, 101, 44);
    let status = Rect::new(h.x + inset + 4, top, h.w - inset * 2 - 107, 44);
    add(Node::new(
        w.pad.status(),
        Role::Status,
        status,
        Action::None,
    ));
    let display = Rect::new(
        status.x,
        button.bottom() - 2,
        button.right() - status.x - 4,
        h.bottom() - button.bottom() + 2,
    );
    add(Node::new(
        w.pad.display(),
        Role::Text,
        display,
        Action::None,
    ));
    if w.can_insert_result() {
        add(Node::new(
            "Insert in Notes",
            Role::Button,
            button,
            Action::InsertResult,
        ));
    } else if w.save_error.is_some() || w.pad.result().is_some() {
        let label = if w.save_error.is_some() {
            "Unsaved"
        } else if w.may_edit().is_err() {
            "Read only"
        } else {
            "Notes full"
        };
        add(Node::new(label, Role::Status, button, Action::None).enabled(false));
    }
    let step_x = |i| h.x + inset + (h.w - 2 * inset) * i / 4;
    let step_y = |i| h.bottom() + (g.main.bottom() - h.bottom() - 6) * i / 5;
    for (i, (name, key)) in GRID.into_iter().enumerate() {
        let (u, v) = ((i % 4) as i32, (i / 4) as i32);
        let r = Rect::new(
            step_x(u),
            step_y(v),
            step_x(u + 1) - step_x(u),
            step_y(v + 1) - step_y(v),
        );
        add(Node::new(name, Role::Button, r, Action::Calculate(key)).enabled(w.pad.live()));
    }
}

/// Prefer a smaller readable number to dropping any digits. Both the
/// pending operand and the result have a strict bound on their length.
fn fit(text: &str, r: Rect, start: u8) -> Face {
    let mut size = start;
    while size > 9 {
        let face = Face::strong(size);
        if face.measure(text) <= r.w && face.height() + 2 <= r.h {
            return face;
        }
        size -= 1;
    }
    Face::strong(9)
}

pub fn draw(c: &mut Canvas<'_>, s: &Scene<'_, '_>, node: Node<'_>, focused: bool) {
    let st = s.style;
    let p = st.color;
    let r = node.bounds;
    let (x, y) = r.center();
    let ink = if node.enabled || st.high_contrast {
        p.ink
    } else {
        p.muted
    };
    match node.action {
        Action::InsertResult => {
            let rect = r.inset(3, 5);
            if st.high_contrast {
                c.rounded(rect, st.corner, p.accent);
            }
            c.rounded(rect.inset(1, 1), st.corner - 1, p.selected);
            let label = "To Notes";
            let face = fit(label, rect.inset(8, 1), if st.large { 15 } else { 13 });
            c.label(rect, label, face, p.accent, true);
        }
        Action::Calculate(key) => {
            let (bg, ink) = match key {
                Key::Equals => (p.accent, p.on_accent),
                Key::Apply(_) => (p.selected, p.accent),
                Key::Clear => (p.pane, p.warning),
                Key::Negate | Key::Percent => (p.pane, p.accent),
                _ => (mix(p.paper, p.pane, 187), ink),
            };
            let (bg, ink) = if node.enabled {
                (bg, ink)
            } else {
                (p.pane, p.muted)
            };
            let r = r.inset(3, 3);
            let round = st.corner.min(r.h / 2);
            let edge = i32::from(st.high_contrast || focused);
            if edge > 0 {
                c.rounded(r, round, if focused { p.accent } else { p.rule });
            }
            c.rounded(r.inset(edge, edge), round - edge, bg);
            let line =
                |c: &mut Canvas<'_>, dx, dy| c.line((x - dx, y - dy), (x + dx, y + dy), 2, ink);
            let wide = if st.large { 9 } else { 7 };
            match key {
                Key::Digit(_) => c.label(
                    r,
                    node.name,
                    Face::regular(if st.large { 25 } else { 21 }),
                    ink,
                    true,
                ),
                Key::Clear => c.label(r, "AC", st.heading, ink, true),
                Key::Negate => {
                    c.line((x - 10, y - 4), (x - 2, y - 4), 2, ink);
                    c.line((x - 6, y - 8), (x - 6, y), 2, ink);
                    c.line((x + 2, y + 5), (x + 10, y + 5), 2, ink);
                    line(c, 4, -8);
                }
                Key::Percent => c.label(r, "%", st.heading, ink, true),
                Key::Point => c.disc(x, y + 5, 2, ink),
                Key::Erase => {
                    c.path(
                        (x, y),
                        &[(-11, 0), (-5, -7), (10, -7), (10, 7), (-5, 7), (-11, 0)],
                        2,
                        ink,
                    );
                    c.line((x - 1, y - 3), (x + 5, y + 3), 2, ink);
                    c.line((x - 1, y + 3), (x + 5, y - 3), 2, ink);
                }
                Key::Apply(Op::Add) => {
                    line(c, wide, 0);
                    line(c, 0, wide);
                }
                Key::Apply(Op::Subtract) => line(c, wide, 0),
                Key::Apply(Op::Multiply) => {
                    line(c, wide - 2, wide - 2);
                    line(c, wide - 2, 2 - wide);
                }
                Key::Apply(Op::Divide) => {
                    line(c, wide, 0);
                    for dy in [-6, 6] {
                        c.disc(x, y + dy, 1, ink);
                    }
                }
                Key::Equals => {
                    for dy in [-3, 3] {
                        c.line((x - wide, y + dy), (x + wide, y + dy), 2, ink);
                    }
                }
                Key::Read => (),
            }
        }
        _ if node.role == Role::Text => {
            let face = fit(node.name, r, 32);
            let width = face.measure(node.name);
            c.label(
                Rect::new(r.right() - width, r.y, width, r.h),
                node.name,
                face,
                p.ink,
                false,
            );
        }
        _ => {
            let warning = !node.enabled || s.w.pad.view().is_none_or(|v| v.issue != Issue::None);
            let face = fit(
                node.name,
                r,
                if !node.enabled {
                    13
                } else if st.large {
                    19
                } else {
                    16
                },
            );
            c.label(
                r,
                node.name,
                face,
                if warning { p.warning } else { p.muted },
                !node.enabled,
            );
        }
    }
}
