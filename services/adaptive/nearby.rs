//! Replaceable Nearby presentation. The scene contains only local strings,
//! the approved display geometry and a checked size. Overflow fails closed.
#![forbid(unsafe_code)]
use super::{
    art,
    font::{Cache, Face},
    paint::Canvas,
    share::{Page, Scene},
    terminal::Text,
    theme::Style,
    ui::{App, Ink, Rect},
};
use core::fmt::Write;

struct Prompt {
    title: &'static str,
    peer: &'static str,
    item: &'static str,
    bytes: Option<u32>,
    first: &'static str,
    second: &'static str,
}
fn prompt(page: Page) -> Option<Prompt> {
    Some(match page {
        Page::Share(n) | Page::Current(n) => Prompt {
            title: "Send a copy?",
            peer: "To Cove · Paired",
            item: if matches!(page, Page::Current(_)) {
                "Current note"
            } else {
                "Field notes"
            },
            bytes: Some(n),
            first: "Sign in with this peer",
            second: "One delivery notice",
        },
        Page::Listen => Prompt {
            title: "Connect once?",
            peer: "From Harbour · Paired",
            item: "One note",
            bytes: None,
            first: "See the size first",
            second: "Decide before saving",
        },
        Page::Review(n) => Prompt {
            title: "Save this copy?",
            peer: "From Harbour · Paired",
            item: "Field notes",
            bytes: Some(n),
            first: "Save in Journal",
            second: "One delivery notice",
        },
        _ => return None,
    })
}
fn status(page: Page) -> Option<(&'static str, &'static str, &'static str)> {
    Some(match page {
        Page::Connecting => (
            "Connecting",
            "Checking the identity",
            "of the paired device",
        ),
        Page::Sending => ("Sharing", "Waiting for the", "other device"),
        Page::Receiving => ("Receiving", "Checking this copy", "before saving"),
        Page::Waiting => ("Finishing", "Closing the private", "connection"),
        Page::Offline => ("Cancelled", "Stayed offline", "Nothing was shared"),
        Page::Declined => ("Declined", "The offer was closed", "Nothing was copied"),
        Page::Stopped => ("Stopped", "The connection ended", "No delivery notice"),
        Page::CheckPeer => (
            "No receipt",
            "Check the other device",
            "before sending again",
        ),
        Page::CheckJournal => ("Check Journal", "The note may have", "been saved"),
        Page::SavedHere => ("Saved in Journal", "The sender may lack", "a receipt"),
        _ => return None,
    })
}

/// The pictured devices are symbolic. No claim about radio or hardware.
fn devices(c: &mut Canvas<'_>, cx: i32, cy: i32, st: Style, warning: bool) {
    let p = st.color;
    let ink = if warning { p.warning } else { p.accent };
    let left = Rect::new(cx - 62, cy - 22, 28, 44);
    let right = Rect::new(cx + 19, cy - 19, 51, 32);
    for (r, radius) in [(left, 7), (right, 5)] {
        c.rounded(r, radius, ink);
        c.rounded(r.inset(3, 3), radius - 2, p.selected);
    }
    c.rounded(Rect::new(cx - 54, cy - 20, 12, 3), 2, ink);
    c.rounded(Rect::new(cx - 53, cy + 14, 10, 2), 1, ink);
    c.fill(Rect::new(cx + 41, cy + 13, 7, 5), ink);
    c.rounded(Rect::new(cx + 32, cy + 17, 25, 3), 2, ink);
    for x in [-27, -19, 6, 14] {
        c.disc(cx + x, cy, 2, ink);
    }
    let mid = cx - 7;
    if warning {
        c.disc(mid, cy, 9, ink);
        c.line((mid, cy - 5), (mid, cy), 2, p.paper);
        c.disc(mid, cy + 4, 1, p.paper);
    } else {
        c.rounded(Rect::new(mid - 6, cy - 9, 12, 14), 6, ink);
        c.rounded(Rect::new(mid - 3, cy - 6, 6, 10), 3, p.paper);
        c.rounded(Rect::new(mid - 8, cy - 2, 16, 12), 3, ink);
        c.disc(mid, cy + 3, 2, p.on_accent);
        c.fill(Rect::new(mid - 1, cy + 4, 2, 3), p.on_accent);
    }
}

fn label(
    c: &mut Canvas<'_>,
    r: Rect,
    value: &str,
    mut face: Face,
    ink: Ink,
    strong: bool,
    center: bool,
) -> Option<()> {
    while face.measure(value) + 2 > r.w {
        let next = face.height() - 1;
        if next < 12 {
            return None;
        }
        face = if strong {
            Face::strong(next as u8)
        } else {
            Face::regular(next as u8)
        };
    }
    if r.clip(c.limit()) != r || face.height() + 2 > r.h {
        return None;
    }
    c.label(r, value, face, ink, center);
    Some(())
}

pub fn render(s: Scene, pixels: &mut [u32], cache: &mut Cache) -> Option<()> {
    let g = s.layout()?;
    let mut c = Canvas::physical(pixels, s.display, cache)?;
    let st = Style::from(s.prefs);
    let p = st.color;
    let b = g.panel;
    let (x, y) = b.center();
    let y0 = g.negative.y;
    let row = |y, h| Rect::new(b.x + 12, y, b.w - 24, h);
    art::behind(&mut c, g.screen, b, st.corner, st.high_contrast);
    c.rounded(b, st.corner, p.paper);
    if b.y >= 40 {
        let word = "Nearby";
        let off = x - (st.label.measure(word) + 25) / 2;
        art::monogram(&mut c, off, b.y - 31, 0xffffff);
        c.text(off + 25, b.y - 31, word, st.label, 0xffffff);
    }
    if let Some(info) = prompt(s.page) {
        devices(&mut c, x, b.y + (y0 - b.y - 236) / 2, st, false);
        label(
            &mut c,
            row(y0 - 236, 34),
            info.title,
            st.title,
            p.ink,
            true,
            true,
        )?;
        label(
            &mut c,
            row(y0 - 195, 26),
            info.peer,
            st.body,
            p.accent,
            false,
            true,
        )?;
        let item = row(y0 - 157, 70);
        c.rounded(item, st.item_corner, p.pane);
        art::icon(
            &mut c,
            App::Notes,
            Rect::new(item.x + 12, item.y + 19, 32, 32),
        );
        let mut bytes = Text::<28>::new();
        if let Some(n) = info.bytes {
            if n == 1 {
                bytes.push("1 byte").ok()?;
            } else if n < 1000 {
                write!(&mut bytes, "{n} bytes").ok()?;
            } else {
                write!(&mut bytes, "{},{:03} bytes", n / 1000, n % 1000).ok()?;
            }
        } else {
            bytes.push("Review first").ok()?;
        }
        let a = Rect::new(item.x + 56, item.y + 7, item.w - 66, 28);
        label(&mut c, a, info.item, st.heading, p.ink, true, false)?;
        label(
            &mut c,
            Rect {
                y: a.bottom() + 1,
                h: 24,
                ..a
            },
            bytes.as_str(),
            st.meta,
            p.muted,
            false,
            false,
        )?;
        label(
            &mut c,
            row(y0 - 76, 28),
            info.first,
            st.body,
            p.ink,
            false,
            true,
        )?;
        label(
            &mut c,
            row(y0 - 47, 28),
            info.second,
            st.body,
            p.muted,
            false,
            true,
        )?;
        let (no, yes) = s.actions()?;
        for (r, name, primary) in [(g.negative, no, false), (g.positive, yes, true)] {
            let (back, ink) = if primary {
                (p.accent, p.on_accent)
            } else {
                (p.pane, p.ink)
            };
            if s.display.id == 2 && primary == s.primary {
                c.rounded(r.inset(-3, -3), st.item_corner + 3, p.accent);
                c.rounded(r.inset(-1, -1), st.item_corner + 1, p.paper);
            } else if st.high_contrast {
                c.rounded(r.inset(-1, -1), st.item_corner + 1, p.rule);
            }
            c.rounded(r, st.item_corner, back);
            label(&mut c, r.inset(5, 1), name, st.heading, ink, true, true)?;
        }
    } else {
        let (title, first, second) = status(s.page)?;
        let warn = matches!(
            s.page,
            Page::Stopped | Page::CheckPeer | Page::CheckJournal | Page::SavedHere
        );
        devices(&mut c, x, y - 86, st, warn);
        label(
            &mut c,
            row(y - 32, 36),
            title,
            st.title,
            if warn { p.warning } else { p.ink },
            true,
            true,
        )?;
        label(&mut c, row(y + 24, 28), first, st.body, p.ink, false, true)?;
        label(&mut c, row(y + 52, 28), second, st.body, p.ink, false, true)?;
    }
    if let Some((px, py)) = s.pointer {
        art::cursor(&mut c, px, py);
    }
    Some(())
}
