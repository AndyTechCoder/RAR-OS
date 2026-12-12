//! Original artwork shared by the launch icon and the adapted view.
//! Pure integer drawing using the normal damage and scale-aware canvas.
#![forbid(unsafe_code)]
use super::{Canvas, Rect, mix};

pub(super) fn plane(c: &mut Canvas<'_>, x: i32, y: i32, width: i32) {
    let left = x - width / 2;
    let top = y - width * 20 / 64;
    // Vertical spans between four folded edges. Coordinates are in a
    // 64 by 40 space and remain independent of the physical pixel grid.
    for col in 0..width {
        let u = col * 64 / width;
        let mut span = |a: i32, b: i32, ink| {
            let start = top + a * width / 64;
            let end = top + b * width / 64;
            c.fill(Rect::new(left + col, start, 1, (end - start).max(1)), ink);
        };
        let edge = 22 * (64 - u) / 64;
        if u < 20 {
            span(edge, 22 + 5 * u / 20, 0xfffbef);
        } else {
            let fold = 27 * (64 - u) / 44;
            span(edge, fold, 0xfffbef);
            span(fold, 40 * (64 - u) / 44, 0x719dbd);
            if u >= 25 {
                let upper = 27 * (64 - u) / 39;
                let bottom = if u < 47 {
                    27 + 11 * (u - 25) / 22
                } else {
                    38 * (64 - u) / 17
                };
                span(upper, bottom, 0xdaf4ff);
            }
        }
    }
}

pub(super) fn sky(c: &mut Canvas<'_>, r: Rect, radius: i32) {
    let (w, h) = (r.w, r.h);
    let size = w.min(h);
    let sun = (w / 4, h / 4, size / 9);
    let cloud = |x: i32, cell: i32| {
        let d = x % cell - cell / 2;
        (cell * cell / 4 - d * d) / cell
    };
    c.shade(r, radius, 255, |x, y| {
        let high = if y < h * 2 / 3 {
            mix(0x2263a0, 0x69c8db, (y * 380 / h) as u32)
        } else {
            mix(0x69c8db, 0xffce94, ((y - h * 2 / 3) * 764 / h) as u32)
        };
        let dx = x - sun.0;
        let dy = y - sun.1;
        let reach = dx * dx + dy * dy;
        if reach < sun.2 * sun.2 {
            return 0xffe895;
        }
        if y > h * 95 / 100 - cloud(x + 12, size * 2 / 3 + 4) {
            return 0xfff4e0;
        }
        if y > h * 86 / 100 - cloud(x + 46, size / 2 + 4) {
            return 0xd5f3f6;
        }
        if y > h * 79 / 100 - cloud(x + 8, size / 3 + 7) {
            return 0xaddfe9;
        }
        if reach < sun.2 * sun.2 * 3 {
            return mix(high, 0xffe6a0, 35);
        }
        let light = (super::grain(x, y) + 8).clamp(0, 17);
        mix(high, 0xeefaff, light as u32)
    });
    let x = r.x + w * 59 / 100;
    let y = r.y + h * 45 / 100;
    let paper = (size * 4 / 5).min(w * 3 / 5);
    let tail = x - paper / 3;
    let mut step = 0;
    // Dotted wake rises into the aircraft.
    while tail - step > r.x + 8 {
        let px = tail - step;
        let v = step * 100 / w;
        let py = y + paper / 6 + h * (v * (38 - v)) / 3400;
        c.disc(px, py, (size / 88).max(1), 0xfbfaf1);
        step += (size / 19).clamp(6, 12);
    }
    plane(c, x, y, paper);
}
