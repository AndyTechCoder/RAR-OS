//! Replaceable RAR painter for the optional application window. Signed
//! input cannot supply trusted chrome, absolute coordinates or a palette.
#![forbid(unsafe_code)]
use super::{
    contract::{
        bridge::Route,
        protocol::{Item, SCREEN_BYTES, State},
        view::Role,
    },
    services::{
        art,
        font::{Cache, Face},
        paint::{Canvas, mix},
        ui::{Ink, Rect},
    },
    surface::{Cell, Detail, Layout, Line, Window, name, wrapped},
};

#[path = "checklist.rs"]
pub mod checklist;
#[path = "postcard.rs"]
mod postcard;

pub enum Content<'a> {
    Controls(&'a Layout<'a>),
    Checklist(checklist::Model<'a>),
    Console {
        state: State,
        stdout: &'a [u8],
        stderr: &'a [u8],
        draft: &'a str,
    },
    Bitmap(&'a [u8]),
    Paused,
}

fn outline(c: &mut Canvas<'_>, r: Rect, corner: i32, edge: Ink, fill: Ink, stroke: i32) {
    c.rounded(r, corner, edge);
    c.rounded(r.inset(stroke, stroke), (corner - stroke).max(0), fill);
}
fn grain(u: i32, v: i32) -> i32 {
    let k = (u as u32).wrapping_mul(514229) ^ (v as u32).wrapping_mul(317811);
    ((k.wrapping_mul(0x9e3779b1) >> 29) as i32) - 3
}

/// Decorative local map. No coordinates, live position or map service.
fn harbour(c: &mut Canvas<'_>, r: Rect, radius: i32) {
    let coast = |y: i32| r.w * 13 / 100 + (y - r.h / 2).abs() / 3 + (y / 24 % 2) * 6;
    c.shade(r, radius, 255, |x, y| {
        let shore = coast(y);
        let v = x - shore;
        let road = x + y / 3;
        let cross = y + (r.w - x) / 3;
        let noise = grain(x, y);
        let ink = |a, b| mix(a, b, (95 + noise * 12).clamp(0, 255) as u32);
        if v < 0 {
            if v >= -4 {
                return 0x7bbebf;
            }
            if y % 17 == 5 && (x + 7 * y) % 25 < 12 {
                return 0xb8e6d9;
            }
            return ink(0x5eaebe, 0x88d1c6);
        }
        if v < 4 {
            return 0xffdfae;
        }
        let (block, row) = (road / 42, cross / 28);
        let park = matches!((block + 3 * row) % 7, 1 | 4);
        if road % 42 < 5 || cross % 28 < 4 {
            return 0xfff6d8;
        }
        if park {
            if (road % 42 - 17).abs() <= 4 && (cross % 28 - 14).abs() <= 6 {
                return 0x90b08d;
            }
            ink(0xa8c39a, 0xc4d4a3)
        } else if road % 21 < 4 || cross % 14 < 3 {
            0xf4dbb6
        } else if (block + row) % 3 == 0 {
            ink(0xd69f88, 0xf3bb93)
        } else {
            ink(0xe4b9a3, 0xf5c99f)
        }
    });
    c.clip(r.inset(5, 5), |c| {
        let point = |x: i32, y: i32| (r.x + r.w * x / 100, r.y + r.h * y / 100);
        let track = [
            point(28, 72),
            point(39, 78),
            point(47, 56),
            point(58, 62),
            point(67, 39),
            point(79, 46),
        ];
        for (size, ink) in [(7, 0xfff9df), (4, 0x235c71)] {
            for p in track.windows(2) {
                c.line(p[0], p[1], size, ink);
            }
        }
        let (x, y) = track[0];
        c.disc(x, y, 7, 0xffffff);
        c.disc(x, y, 4, 0x205063);
        let (x, y) = track[5];
        let size = (r.w.min(r.h) / 11).clamp(8, 14);
        c.disc(x, y, 4, 0xffeed1);
        c.disc(x, y, 2, 0x235c71);
        for n in 1..=size {
            let w = n * 4 / 5;
            c.fill(Rect::new(x - w, y - 2 - n, w * 2 + 1, 1), 0xbc335b);
        }
        c.disc(x, y - size - 5, size, 0xd64463);
        c.disc(x, y - size - 5, size / 2, 0xfff6d8);
    });
}

fn landscape(c: &mut Canvas<'_>, r: Rect, radius: i32) {
    let (cx, cy, sun) = (
        r.w * 73 / 100,
        r.h * 27 / 100,
        (r.h.min(r.w) * 14 / 100).max(6),
    );
    c.shade(r, radius, 255, |x, y| {
        let u = x * 400 / r.w;
        let v = y * 240 / r.h;
        let n = grain(x, y);
        let tint = |a, b, w: i32| mix(a, b, (w + n).clamp(0, 255) as u32);
        let mut color = tint(0x7fc6ca, 0xffe4a9, v * 2);
        if (x - cx) * (x - cx) + (y - cy) * (y - cy) <= sun * sun {
            color = 0xfff2bf;
        }
        // Far granite peaks, broken snow lines and a shadowed east face.
        let ridge = (43 + (u - 125).abs() * 7 / 10)
            .min(68 + (u - 202).abs() / 2)
            .min(72 + (u - 24).abs() * 2 / 5)
            .min(90 + (u - 352).abs() / 2);
        let snow = 60 + (u - 125).abs() / 3 + (u / 5 % 2) * 5;
        if v >= ridge {
            color = if u < 125 + (v - 43) / 5 {
                tint(0x739099, 0xbcc3ae, v)
            } else {
                tint(0x506b89, 0x8fa1a4, v)
            };
            if v < snow && ridge < 78 {
                color = if u < 124 { 0xfbf2d8 } else { 0xc7d6d4 };
            }
        }
        let floor = 112 + (u - 210) * (u - 210) / 1800;
        if v > floor - 15 {
            color = tint(0x76967e, 0x40595e, (u + v) / 2);
        }
        if v > 160 - u / 5 {
            color = tint(0x50787a, 0x1a4e54, v);
        }
        let lip = 113 + u / 6 + (u - 98).abs() / 10;
        if v >= lip {
            color = tint(0x7eaa73, 0x236462, (v - lip) * 3 + u / 10);
        }
        if v > 141 {
            let depth = v - 141;
            let x = if depth < 24 {
                207 + depth * 2
            } else if depth < 53 {
                255 - (depth - 24) * 3
            } else {
                168 + (depth - 53) * (depth - 53) / 17
            };
            let slope = (x - u).abs();
            if slope <= 1 + depth * depth / 460 {
                color = tint(0xffdb98, 0xc38b51, depth);
            }
        }
        if v > 204 + u / 4 {
            color = tint(0x194550, 0x266766, u);
        }
        if v > 300 - u / 3 {
            color = tint(0x28514e, 0x0e3947, u - 140);
        }
        color
    });
    c.clip(r.inset(3, 3), |c| {
        for (u, v, s, ink) in [
            (7, 81, 31, 0x18474b),
            (13, 76, 19, 0x1e5251),
            (21, 69, 12, 0x285d55),
            (90, 68, 29, 0x143f48),
            (84, 69, 16, 0x285754),
            (95, 70, 21, 0x133b45),
        ] {
            let (x, y, h) = (
                r.x + r.w * u / 100,
                r.y + r.h * v / 100,
                r.h.min(r.w) * s / 100,
            );
            c.fill(Rect::new(x - 1, y - h, 2, h + 3), ink);
            for i in 0..h {
                let w = i / 6 + (i % ((h / 4).max(2))) / 3;
                c.fill(Rect::new(x - w, y - h + i, 2 * w + 1, 1), ink);
            }
        }
        for (x, y) in [(50, 17), (55, 12), (59, 21)] {
            c.path(
                (r.x + x * r.w / 100, r.y + y * r.h / 100),
                &[(-4, -1), (-2, -1), (0, 1), (2, -1), (4, -1)],
                1,
                0x264350,
            );
        }
    });
}
/// Fixed illustration. The contours and needle never encode position,
/// heading or the availability of a device sensor.
fn compass(c: &mut Canvas<'_>, r: Rect, radius: i32) {
    let (cx, cy) = r.center();
    let size = r.w.min(r.h) * 36 / 100;
    c.shade(r, radius, 255, |x, y| {
        // Two offset hills with contour lines in the ocean gradient.
        let hill = |u: i32, v: i32| ((u * u + v * v) as u32).isqrt() as i32;
        let a = hill(x - r.w / 7, y - r.h / 5);
        let b = hill(x - 5 * r.w / 6, y - 3 * r.h / 4);
        let land = a.min(b) - (32 - (a - b).abs()).max(0) / 3 + (x + 2 * y) / 8;
        let t = (x * 124 / r.w + y * 134 / r.h + grain(x, y)).clamp(0, 255) as u32;
        let mut ink = mix(0x61dfc8, 0x1d4a95, t);
        if land % 11 == 0 {
            ink = mix(ink, 0xcffff1, 80);
        }
        let d = hill(x - r.w / 2, y - r.h / 2 - size / 9);
        if d < size + 9 {
            ink = mix(ink, 0x123754, ((size + 9 - d) * 11) as u32);
        }
        ink
    });
    c.disc(cx, cy + 2, size, 0x12435d);
    c.disc(cx, cy, size, 0xfffbe4);
    c.disc(cx, cy, size - 3, 0x28506b);
    let dial = size - 5;
    c.shade(
        Rect::new(cx - dial, cy - dial, 2 * dial, 2 * dial),
        dial,
        255,
        |x, y| {
            let (u, v) = (2 * (x - dial) + 1, 2 * (y - dial) + 1);
            let (axis, across) = (u - 2 * v, 2 * u + v);
            let edge = 7 * dial / 2 - axis.abs() - 4 * across.abs();
            if edge >= 0 {
                match (axis >= 0, across > 0) {
                    (true, true) => 0xe34544,
                    (true, false) => 0xff8460,
                    (false, true) => 0xffffee,
                    (false, false) => 0xa3d8eb,
                }
            } else {
                mix(0x3179a0, 0x192d56, (y * 120 / dial) as u32)
            }
        },
    );
    // Sixteen indexed divisions on a unit circle, in thousandths.
    for (i, (x, y)) in [(1000, 0), (924, 383), (707, 707), (383, 924)]
        .into_iter()
        .enumerate()
    {
        for (u, v) in [(x, y), (-y, x), (-x, -y), (y, -x)] {
            let point = |d| (cx + u * d / 1000, cy + v * d / 1000);
            let major = i == 0;
            c.line(
                point(dial - 2),
                point(dial - if major { dial / 5 } else { dial / 9 }),
                if major { 2 } else { 1 },
                if major { 0xffebbc } else { 0xb2e5ee },
            );
        }
    }
    c.disc(cx, cy, size / 8, 0xf6c579);
    c.disc(cx, cy, size / 13, 0x163651);
}

fn stationery(c: &mut Canvas<'_>, r: Rect, radius: i32) {
    c.shade(r, radius, 255, |x, y| {
        let (u, v) = (x * 500 / r.w, y * 300 / r.h);
        let shade = (u / 3 + v / 3 + grain(x, y)).clamp(0, 255) as u32;
        if v > 115 + (u - 245) * (u - 245) / 690 {
            mix(0xcc7754, 0x8d4558, shade)
        } else if u + v > 415 {
            mix(0xffbb72, 0xed865c, shade)
        } else {
            mix(0xffe3ac, 0xf0aa7a, shade)
        }
    });
    let (a, b) = r.center();
    let scale = r.h.min(r.w).clamp(72, 180);
    let h = scale * 6 / 10;
    let w = scale * 8 / 10;
    let card = Rect::new(a - w / 2, b - h / 2, w, h);
    c.clip(r, |c| {
        for (off, color) in [(8, 0x853e45), (5, 0xb15942), (2, 0xffcd95), (0, 0xfff6d8)] {
            c.rounded(
                Rect {
                    x: card.x - off,
                    y: card.y + off,
                    ..card
                },
                7,
                color,
            );
        }
        c.disc(card.x + w / 5, card.y + h / 3, h / 11, 0xe57447);
        for j in 0..3 {
            c.fill(
                Rect::new(
                    card.x + w / 8,
                    card.y + h / 2 + j * h / 8,
                    if j < 2 { w * 6 / 10 } else { w * 4 / 10 },
                    2,
                ),
                0xcb9a70,
            );
        }
        let point = (a + w / 6, b + h / 7);
        let tip = (a + 3 * w / 7, b - h / 2);
        c.line(point, tip, (h / 6).max(5), 0x244d50);
        c.line(
            (point.0 + 1, point.1 - 2),
            (tip.0 - 1, tip.1 + 1),
            (h / 11).max(3),
            0x64aca0,
        );
        c.line(
            (tip.0, tip.1),
            (tip.0 + 2, tip.1 - 4),
            (h / 6).max(5),
            0xffae64,
        );
        c.line(point, (point.0 - 2, point.1 + 5), 3, 0x124043);
    });
}

pub fn icon(c: &mut Canvas<'_>, item: Item, r: Rect) {
    let (x, y) = r.center();
    let bg = Rect::new(x - 16, y - 16, 32, 32);
    let (a, b) = match item {
        Item::Card | Item::CardSend => (0xffad65, 0xd14749),
        Item::Lookout => (0x24bcc3, 0x13488e),
        Item::Postcard | Item::PostPreview => (0x62bccc, 0x1953a2),
        Item::Pages | Item::Divide => (0xb68add, 0x6a46a6),
        Item::Journal => (0x4395a9, 0x16547b),
        Item::Family => (0x4b697d, 0x1a3541),
        Item::Sum | Item::SumUpdate => (0x40b8d4, 0x1f57a5),
        Item::Packing | Item::PackingUpdate => (0xffaf62, 0xae4223),
        Item::Waypoints | Item::WayUpdate | Item::WayProgress => (0xf68cac, 0xac396d),
        Item::Coast => (0xffb36e, 0x6754a4),
        _ => (0x54c997, 0x08715b),
    };
    c.shade(bg, 9, 255, |_, v| mix(a, b, (v * 8) as u32));
    match item {
        Item::Pages | Item::Divide => {
            for d in [-1, 1] {
                c.path(
                    (x, y),
                    &[
                        (0, 8),
                        (5 * d, 6),
                        (10 * d, 6),
                        (10 * d, -8),
                        (5 * d, -8),
                        (0, -6),
                        (0, 8),
                    ],
                    2,
                    0xfff4ed,
                );
            }
        }
        Item::Lookout => {
            // A small compass with a coral north tip.
            c.disc(x, y, 12, 0xffffff);
            c.disc(x, y, 10, 0x194d79);
            for i in 0..8 {
                let w = (8 - i) / 3;
                c.line((x - w + i / 2, y - i), (x + w + i / 2, y - i), 2, 0xff886c);
                c.line(
                    (x - w - i / 2, y + 1 + i),
                    (x + w - i / 2, y + 1 + i),
                    2,
                    0xffffff,
                );
            }
            c.disc(x, y, 2, 0x194d79);
        }
        Item::Card | Item::CardSend => {
            c.rounded(Rect::new(x - 10, y - 7, 20, 15), 3, 0xfff7d7);
            for i in 0..2 {
                c.fill(
                    Rect::new(x - 6, y - 2 + i * 4, if i == 0 { 12 } else { 8 }, 2),
                    0xe37545,
                );
            }
        }
        Item::Journal | Item::Family => {
            c.path((x, y), &[(-9, -6), (-3, 0), (-9, 6)], 2, 0xffffff);
            c.line((x, y + 6), (x + 8, y + 6), 2, 0xffffff);
        }
        Item::Waypoints | Item::WayUpdate | Item::WayProgress => {
            c.disc(x, y - 3, 8, 0xfff9ed);
            for i in 0..9 {
                c.fill(
                    Rect::new(x - 7 + i * 7 / 8, y + 1 + i, 15 - 2 * (i * 7 / 8), 1),
                    0xfff9ed,
                );
            }
            c.disc(x, y - 3, 4, 0xcb4b7a);
            c.line((x - 5, y + 11), (x + 5, y + 11), 2, 0xffdeb3);
        }
        Item::Postcard | Item::PostPreview => postcard::plane(c, x, y, 23),
        Item::Packing | Item::PackingUpdate => checklist::icon(c, x, y),
        Item::Sum | Item::SumUpdate => {
            for d in [-4, 4] {
                c.line((x - 9, y + d), (x + 9, y + d), 2, 0xffffff);
                c.line((x + d + 2, y - 10), (x + d - 2, y + 10), 2, 0xffffff);
            }
        }
        Item::Coast => {
            c.disc(x, y - 4, 6, 0xffefb7);
            for i in 0..3 {
                c.line(
                    (x - 10 + i * 2, y + 2 + 3 * i),
                    (x + 10 - i * 2, y + 2 + 3 * i),
                    2,
                    0xfff1d8,
                );
            }
        }
        _ => {
            c.path(
                (x, y),
                &[(-10, 7), (-3, -6), (4, 7), (10, 7), (5, -2), (2, 3)],
                2,
                0xf1ffee,
            );
            c.disc(x + 6, y - 7, 3, 0xffdb84);
        }
    }
}

fn chrome(c: &mut Canvas<'_>, w: Window, paused: bool, finished: bool) {
    let st = w.style;
    let p = st.color;
    if w.wide {
        art::behind(c, w.screen, w.frame, st.corner, st.high_contrast);
        art::monogram(c, 17, 11, 0xf1fffb);
        c.text(43, 11, "RAR OS", Face::strong(13), 0xf1fffb);
        c.text(119, 11, "Apps", Face::regular(13), 0xd6e8e9);
        let label = "On device";
        c.text(
            w.screen.right() - 20 - st.meta.measure(label),
            11,
            label,
            st.meta,
            0xe3f5f1,
        );
        c.rounded(w.frame, st.corner, p.paper);
        c.shade(w.nav.inset(-1, -1), 21, 90, |_, _| 0xffffff);
        c.shade(
            w.nav,
            20,
            if st.high_contrast { 255 } else { 241 },
            |_, _| p.dock,
        );
    } else {
        c.fill(w.frame, p.paper);
        c.fill(w.nav, p.pane);
        c.fill(Rect::new(0, w.nav.y, w.nav.w, 1), p.rule);
    }
    c.path(w.back.center(), &[(3, -7), (-4, 0), (3, 7)], 2, p.accent);
    let (a, b) = w.close.center();
    c.disc(a, b, 14, p.pane);
    c.line((a - 5, b - 5), (a + 5, b + 5), 2, p.ink);
    c.line((a + 5, b - 5), (a - 5, b + 5), 2, p.ink);
    let title = name(w.item);
    let area = w.access();
    let available = area.w - 26;
    let mut face = st.heading;
    if face.measure(title) > available {
        face = st.label;
    }
    if face.measure(title) > available {
        face = Face::strong(11);
    }
    let image = if face.measure(title) + 42 <= available {
        42
    } else {
        0
    };
    let width = face.measure(title).min(available) + image + 26;
    let x = area.x + (area.w - width) / 2;
    if image > 0 {
        icon(c, w.item, Rect::new(x, area.y, 32, area.h));
    }
    c.label(
        Rect::new(x + image, area.y, width - image - 26, area.h),
        title,
        face,
        p.ink,
        false,
    );
    c.path(
        (x + width - 12, area.center().1),
        &[(-4, -2), (0, 2), (4, -2)],
        2,
        p.accent,
    );
    let (x, y) = w.library.center();
    for dx in [-1, 1] {
        for dy in [-1, 1] {
            c.rounded(
                Rect::new(x - 23 + dx * 5 - 4, y + dy * 5 - 4, 8, 8),
                2,
                p.accent,
            );
        }
    }
    c.label(
        Rect::new(x - 6, w.nav.y, 56, w.nav.h),
        "Apps",
        st.label,
        p.accent,
        false,
    );
    let label = match w.route {
        Route::Adapted => "Adapted",
        Route::Direct => "Direct",
        _ => "Original",
    };
    let mut body = w.badge();
    if w.unsaved {
        let tag = Rect::new(body.x, body.bottom() - 26, body.w, 23);
        c.label(tag, "Unsaved", st.label, p.warning, true);
        body.h = 27;
        body.y += 2;
    }
    let y = body.center().1;
    let update = w.upgrade && !paused;
    let shift = if update { 20 } else { 0 };
    let face = if st.meta.measure(label) + shift + 24 <= body.w {
        st.meta
    } else {
        Face::regular(11)
    };
    let x = body.x + (body.w - face.measure(label) - 24 - shift) / 2;
    c.path(
        (x + 8, y),
        &[
            (0, -8),
            (7, -5),
            (6, 2),
            (3, 6),
            (0, 8),
            (-3, 6),
            (-6, 2),
            (-7, -5),
            (0, -8),
        ],
        2,
        p.muted,
    );
    c.label(
        Rect::new(x + 23, body.y, body.right() - x - 23, body.h),
        label,
        face,
        p.muted,
        false,
    );
    if update {
        let a = (x + face.measure(label) + 34).min(body.right() - 8);
        c.disc(a, y, 8, p.accent);
        c.path((a, y), &[(-3, -1), (0, -4), (3, -1)], 1, p.on_accent);
        c.line((a, y - 4), (a, y + 4), 1, p.on_accent);
    }
    let origin = w.pause.center();
    if finished {
        c.path(origin, &[(-8, -1), (-2, 5), (8, -6)], 2, p.accent);
    } else if paused {
        c.path(origin, &[(-4, -8), (7, 0), (-4, 8), (-4, -8)], 2, p.accent);
    } else {
        for dx in [-3, 3] {
            c.rounded(
                Rect::new(origin.0 + dx - 2, origin.1 - 7, 4, 14),
                2,
                p.on_dock,
            );
        }
    }
}

/// Both lines belong to one immutable field in the same service epoch.
/// Changes to the scrolled origin move every glyph. Otherwise only the
/// interval swept by a moving endpoint and its caret can change.
pub fn selection_damage(old: Line, next: Line) -> Rect {
    let field = next.rect;
    if old.origin != next.origin {
        return field;
    }
    let mut left = next.caret.min(old.caret);
    let mut right = next.caret.max(old.caret);
    if old.anchor != next.anchor {
        left = left.min(next.anchor).min(old.anchor);
        right = right.max(next.anchor).max(old.anchor);
    }
    if old.caret == next.caret && old.anchor == next.anchor {
        return Rect::default();
    }
    let y = field.y + (field.h - next.face.height()) / 2;
    Rect::new(
        left,
        y - 3,
        right.saturating_sub(left).saturating_add(3),
        next.face.height() + 7,
    )
    .clip(field)
}
fn entry(c: &mut Canvas<'_>, line: Line, value: &str, color: Ink, selected: Ink) {
    let r = line.rect;
    let face = line.face;
    let y = r.y + (r.h - face.height()) / 2;
    c.clip(r, |c| {
        if line.caret != line.anchor {
            let x = line.caret.min(line.anchor);
            c.fill(
                Rect::new(
                    x,
                    y - 3,
                    (line.caret - line.anchor).abs(),
                    face.height() + 7,
                ),
                selected,
            );
        }
        c.text(line.origin, y, value, face, color);
        c.fill(
            Rect::new(line.caret + 1, y - 2, 2, face.height() + 5),
            color,
        );
    });
}
fn paragraph(c: &mut Canvas<'_>, r: Rect, text: &str, face: Face, color: Ink, center: bool) {
    let n = wrapped(text, face, r.w).count() as i32;
    let mut y = r.y + (r.h - n * face.line()) / 2;
    for line in wrapped(text, face, r.w) {
        c.label(
            Rect::new(r.x, y, r.w, face.line()),
            line,
            face,
            color,
            center,
        );
        y += face.line();
    }
}
fn widget(c: &mut Canvas<'_>, layout: &Layout<'_>, cell: Cell) {
    let n = layout.node(cell);
    let st = layout.window.style;
    let p = st.color;
    let r = cell.area;
    let direct = layout.window.route.original();
    let active = n.id == layout.surface.focus;
    let accent = if direct && !st.high_contrast && p.paper > 0x900000 {
        0x475aaf
    } else {
        p.accent
    };
    let corner = if direct { 4 } else { st.item_corner };
    let ink = if cell.available { p.ink } else { p.muted };
    match cell.kind {
        Detail::Group => {
            if n.clickable && active {
                outline(c, r, corner, accent, p.paper, 2);
            }
        }
        Detail::Button => {
            let fill = if cell.available { accent } else { p.pane };
            let fg = if cell.available { p.on_accent } else { p.muted };
            let box_rect = r.inset(3, 3);
            if active {
                outline(c, r, corner + 3, accent, p.paper, 1);
            }
            c.rounded(box_rect, corner, fill);
            paragraph(
                c,
                box_rect.inset(5, 0),
                n.text.as_str(),
                cell.face,
                fg,
                true,
            );
        }
        Detail::Edit => {
            if direct {
                c.fill(
                    Rect::new(r.x, r.bottom() - 2, r.w, 2),
                    if active { accent } else { p.rule },
                );
            } else {
                outline(
                    c,
                    r,
                    corner,
                    if active { accent } else { p.rule },
                    p.pane,
                    if active { 2 } else { 1 },
                );
            }
            let field = r.inset(12, 1);
            if n.text.is_empty() {
                c.label(
                    Rect {
                        x: field.x + 4,
                        ..field
                    },
                    n.hint.as_str(),
                    cell.face,
                    p.muted,
                    false,
                );
                if active {
                    entry(
                        c,
                        cell.line(layout.window.selection, n),
                        "",
                        accent,
                        p.selected,
                    );
                }
            } else if active {
                entry(
                    c,
                    cell.line(layout.window.selection, n),
                    n.text.as_str(),
                    ink,
                    p.selected,
                );
            } else {
                c.label(field, n.text.as_str(), cell.face, ink, false);
            }
        }
        Detail::Progress if n.role == Role::Busy => {
            let (x, y) = r.center();
            // An open ring, with no suggestion of a completion fraction.
            let arc = [
                (0, -9),
                (5, -8),
                (8, -5),
                (9, 0),
                (8, 5),
                (5, 8),
                (0, 9),
                (-5, 8),
                (-8, 5),
                (-9, 0),
            ];
            for pair in arc.windows(2) {
                let [(ax, ay), (bx, by)] = [pair[0], pair[1]];
                c.line((x + ax, y + ay), (x + bx, y + by), 3, accent);
            }
        }
        Detail::Progress => {
            let rail = Rect::new(r.x + 2, r.center().1 - 3, r.w - 4, 6);
            let count = i64::from(n.value) * i64::from(rail.w) / i64::from(n.maximum.max(1));
            c.rounded(rail, 3, p.rule);
            if count > 0 {
                c.rounded(
                    Rect {
                        w: count as i32,
                        ..rail
                    },
                    3,
                    accent,
                );
            }
        }
        _ => {
            let foreground = if direct {
                ink
            } else {
                match cell.kind {
                    Detail::Value => accent,
                    Detail::Hint => p.muted,
                    _ => ink,
                }
            };
            paragraph(c, r, n.text.as_str(), cell.face, foreground, !direct);
        }
    }
}

fn controls(c: &mut Canvas<'_>, l: &Layout<'_>) {
    let w = l.window;
    if !w.cover.clip(c.limit()).empty() {
        if matches!(w.item, Item::Card | Item::CardSend) {
            stationery(c, w.cover, w.style.item_corner);
        } else if w.item == Item::Lookout {
            compass(c, w.cover, w.style.item_corner);
        } else if w.item == Item::Postcard {
            postcard::sky(c, w.cover, w.style.item_corner);
        } else if matches!(w.item, Item::Waypoints | Item::WayUpdate) {
            harbour(c, w.cover, w.style.item_corner);
        } else {
            landscape(c, w.cover, w.style.item_corner);
        }
    }
    c.clip(w.viewport, |c| {
        for &cell in l.cells() {
            widget(c, l, cell);
        }
    });
    if l.max_scroll > 0 {
        let r = w.viewport;
        let size = (r.h * r.h / (r.h + l.max_scroll)).max(12);
        let top = r.y + (r.h - size) * l.scroll / l.max_scroll;
        c.rounded(
            Rect::new(r.right() - 3, top, 3, size),
            2,
            w.style.color.muted,
        );
    }
}

fn picture(c: &mut Canvas<'_>, w: Window, bytes: &[u8]) {
    let dest = w.picture();
    let scale = dest.w / 128;
    let r = dest.inset(-5, -5);
    c.rounded(r, 8, w.style.color.ink);
    c.clip(dest, |c| {
        for (j, pixel) in bytes.chunks_exact(4).enumerate() {
            let x = dest.x + (j % 128) as i32 * scale;
            let y = dest.y + (j / 128) as i32 * scale;
            let ink = u32::from_le_bytes([pixel[0], pixel[1], pixel[2], 0]);
            c.fill(Rect::new(x, y, scale, scale), ink);
        }
    });
    let foot = w.content.bottom() - r.bottom();
    if foot >= 26 {
        c.label(
            Rect::new(w.content.x, r.bottom(), w.content.w, foot),
            "Tap the picture to change the light",
            w.style.meta,
            w.style.color.muted,
            true,
        );
    }
}

fn terminal(
    c: &mut Canvas<'_>,
    w: Window,
    state: State,
    stdout: &[u8],
    stderr: &[u8],
    draft: &str,
) {
    let st = w.style;
    let p = st.color;
    let direct = w.route.original() && !st.high_contrast;
    let (bg, ink, dim, accent, alert) = if direct {
        (0x14232c, 0xe6f7fa, 0x9cb3bd, 0x88e4c4, 0xffac95)
    } else {
        (p.pane, p.ink, p.muted, p.accent, p.warning)
    };
    let body = w.content;
    c.rounded(body, st.item_corner, bg);
    let interior = body.inset(15, 13);
    let row = st.body.line();
    let status = match state {
        State::Input => "Input",
        State::Output => "More output",
        State::Exit(0) => "Finished",
        State::Exit(_) => "Stopped",
        State::Signal(_) => "Interrupted",
    };
    let footer = if state == State::Input { 52 } else { 0 };
    let heading = if interior.h >= 34 + row + footer {
        34
    } else {
        0
    };
    if heading != 0 {
        let head = Rect::new(interior.x, interior.y, interior.w, 22);
        c.label(
            head,
            if direct { "Terminal" } else { "Session" },
            st.label,
            accent,
            false,
        );
        c.label(
            Rect::new(
                head.right() - st.meta.measure(status),
                head.y,
                st.meta.measure(status),
                head.h,
            ),
            status,
            st.meta,
            dim,
            true,
        );
    }
    let area = Rect::new(
        interior.x,
        interior.y + heading,
        interior.w,
        interior.h - heading - footer,
    );
    let size = (area.h / row).max(1);
    let mut sequence = 0;
    // Count visual lines before painting the suffix. Inert replacement of
    // control bytes prevents terminal output from altering shell state.
    let lines = |bytes: &[u8], color, skip: i32, c: &mut Canvas<'_>, seq: &mut i32| {
        let mut pos = 0;
        let mut x = 0;
        let mut pen = |ch: char| {
            if ch == '\n' || x + st.body.advance(ch) > area.w {
                x = 0;
                pos += 1;
            }
            if ch == '\n' {
                return;
            }
            if *seq + pos >= skip {
                let mut bytes = [0; 4];
                let s = ch.encode_utf8(&mut bytes);
                c.text(
                    area.x + x,
                    area.y + (*seq + pos - skip) * row,
                    s,
                    st.body,
                    color,
                );
            }
            x += st.body.advance(ch);
        };
        let mut remaining = bytes;
        while !remaining.is_empty() {
            let next = core::str::from_utf8(remaining);
            let n = next.as_ref().map_or_else(|e| e.valid_up_to(), |s| s.len());
            if let Ok(text) = core::str::from_utf8(&remaining[..n]) {
                for ch in text.chars() {
                    if ch == '\n'
                        || !ch.is_control()
                            && super::contract::view::legible(ch.encode_utf8(&mut [0; 4]))
                    {
                        pen(ch);
                    } else {
                        pen('?');
                    }
                }
            }
            remaining = &remaining[n..];
            if !remaining.is_empty() {
                pen('?');
                remaining = &remaining[1..];
            }
        }
        *seq += pos + i32::from(x > 0);
    };
    c.clip(area, |c| {
        lines(stdout, ink, i32::MAX, c, &mut sequence);
        lines(stderr, alert, i32::MAX, c, &mut sequence);
        let skip = (sequence - size).max(0);
        sequence = 0;
        lines(stdout, ink, skip, c, &mut sequence);
        lines(stderr, alert, skip, c, &mut sequence);
    });
    if state == State::Input {
        let field = w.field();
        outline(c, field, 8, accent, bg, 1);
        let (x, y) = (field.right() - 22, field.center().1);
        c.path((x, y), &[(-10, 0), (6, 0), (0, -6)], 2, accent);
        c.path((x, y), &[(6, 0), (0, 6)], 2, accent);
        entry(
            c,
            w.line(draft),
            draft,
            ink,
            if direct { 0x28505a } else { p.selected },
        );
    }
}
pub fn draw(
    w: Window,
    content: Content<'_>,
    pixels: &mut [u32],
    cache: &mut Cache,
    damage: Rect,
) -> bool {
    let Some(mut canvas) = Canvas::new(pixels, w.screen.w as u16, w.screen.h as u16, cache) else {
        return false;
    };
    draw_on(w, content, &mut canvas, damage)
}
pub fn draw_on(w: Window, content: Content<'_>, canvas: &mut Canvas<'_>, damage: Rect) -> bool {
    if canvas.limit() != w.screen {
        return false;
    }
    match &content {
        Content::Controls(l)
            if l.window.frame != w.frame
                || l.window.route != w.route
                || l.window.item != w.item =>
        {
            return false;
        }
        Content::Bitmap(bytes) if bytes.len() != SCREEN_BYTES => return false,
        Content::Checklist(model)
            if w.route != Route::Adapted
                || !matches!(w.item, Item::Packing | Item::PackingUpdate)
                || !model.valid() =>
        {
            return false;
        }
        Content::Console {
            stdout,
            stderr,
            draft,
            ..
        } if stdout.len() > 2048 || stderr.len() > 1024 || draft.len() > 512 => return false,
        _ => (),
    }
    canvas.clip(damage, |c| {
        if c.limit().clip(w.content) == c.limit() {
            c.fill(w.content, w.style.color.paper);
        } else {
            chrome(
                c,
                w,
                matches!(content, Content::Paused),
                matches!(
                    content,
                    Content::Console {
                        state: State::Exit(_) | State::Signal(_),
                        ..
                    }
                ),
            );
        }
        c.clip(w.content, |c| match content {
            Content::Controls(l) => controls(c, l),
            Content::Checklist(model) => checklist::paint(c, w, model),
            Content::Bitmap(bytes) => picture(c, w, bytes),
            Content::Console {
                state,
                stdout,
                stderr,
                draft,
            } => terminal(c, w, state, stdout, stderr, draft),
            Content::Paused => {
                let p = w.style.color;
                c.rounded(w.content, w.style.corner, p.pane);
                c.label(w.content, "Paused", w.style.title, p.muted, true);
            }
        });
    });
    true
}
