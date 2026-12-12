//! User controls for the optional catalog. The worker has no path to
//! draw here, choose a slot or interpret an information-panel event.
#![forbid(unsafe_code)]
use super::super::contract::types::{Cpu, Text};
use super::{
    Canvas, Drawer, Error, Face, GRANTS, Ink, Item, Rect, Result, Rights, Route, Target, family,
    icon, name,
};
use core::fmt::Write;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Profile {
    Personal,
    Work,
}

impl Profile {
    pub fn session(binding: Option<(usize, u64)>) -> Option<Self> {
        match binding? {
            (0, 1..) => Some(Self::Personal),
            (2, 1..) => Some(Self::Work),
            _ => None,
        }
    }
    pub fn slot(self) -> usize {
        match self {
            Self::Personal => 0,
            Self::Work => 2,
        }
    }
    fn name(self) -> &'static str {
        match self {
            Self::Personal => "Personal",
            Self::Work => "Work",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Access {
    pub item: Item,
    pub cpu: Cpu,
    pub version: u32,
    pub route: Route,
    pub rights: Rights,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    Profiles,
    Access(Access),
    Discard(Item),
}

// Keep small labels legible at the narrowest large-text width. Avoid
// clipping a decision label to an ambiguous prefix.
fn fit(c: &mut Canvas<'_>, r: Rect, text: &str, face: Face, ink: Ink, center: bool) {
    let mut font = face;
    for size in (10..face.height() as u8).rev() {
        if font.measure(text) <= r.w {
            break;
        }
        font = Face::regular(size);
    }
    c.label(r, text, font, ink, center);
}

impl Drawer {
    pub fn bind(mut self, profile: Option<Profile>, panel: Option<Panel>) -> Result<Self> {
        if self.profile.is_some() || self.panel.is_some() {
            return Err(Error::State);
        }
        if self.review.is_some() {
            if panel.is_some() {
                return Err(Error::State);
            }
            return Ok(self);
        }
        self.profile = profile;
        let Some(panel) = panel else {
            if profile.is_some() {
                let area = if self.screen.w >= 500 {
                    Rect::new(24, self.list.y + 78, self.list.x - 48, 44)
                } else {
                    Rect::new(self.screen.w - 138, (self.native.y - 44) / 2, 130, 44)
                };
                self.add(area, Target::Profiles);
            }
            return Ok(self);
        };
        profile.ok_or(Error::Denied)?;
        self.panel = Some(panel);
        self.count = 0;
        let w = (self.screen.w - 20).min(356);
        let h = match panel {
            Panel::Profiles => 306,
            Panel::Access(_) => 360,
            Panel::Discard(_) => 226,
        };
        self.sheet = Rect::new((self.screen.w - w) / 2, (self.screen.h - h) / 2, w, h);
        let body = self.sheet.inset(14, 14);
        let row = Rect::new(body.x, body.bottom() - 46, body.w, 46);
        match panel {
            Panel::Profiles => {
                for (i, choice) in [Profile::Personal, Profile::Work].into_iter().enumerate() {
                    self.add(
                        Rect::new(body.x, self.sheet.y + 90 + i as i32 * 56, body.w, 50),
                        Target::Choose(choice),
                    );
                }
                self.add(row, Target::Cancel);
            }
            Panel::Access(_) | Panel::Discard(_) => {
                let discarding = matches!(panel, Panel::Discard(_));
                let left = if discarding {
                    (row.w - 8) / 2
                } else {
                    (row.w * 39) / 100
                };
                self.add(Rect { w: left, ..row }, Target::Cancel);
                self.add(
                    Rect {
                        x: row.x + left + 8,
                        w: row.w - left - 8,
                        ..row
                    },
                    if discarding {
                        Target::Discard
                    } else {
                        Target::EndAccess
                    },
                );
            }
        }
        Ok(self)
    }

    pub(super) fn draw_profile(&self, c: &mut Canvas<'_>, r: Rect, focused: bool, ink: Ink) {
        let Some(profile) = self.profile else {
            return;
        };
        let (_, y) = r.center();
        let len = self.style.meta.measure(profile.name()) + 48;
        let x = r.x + (r.w - len) / 2;
        if focused {
            c.rounded(r.inset(0, 2), 18, ink);
        }
        let fg = if focused { 0x173e49 } else { ink };
        if self.style.high_contrast && focused {
            c.rounded(r.inset(2, 4), 16, 0);
        }
        let fg = if self.style.high_contrast { ink } else { fg };
        c.disc(x + 9, y - 5, 4, fg);
        c.path(
            (x + 9, y),
            &[(-7, 7), (-6, 4), (-3, 2), (3, 2), (6, 4), (7, 7)],
            2,
            fg,
        );
        c.label(
            Rect::new(x + 24, r.y, len - 48, r.h),
            profile.name(),
            self.style.meta,
            fg,
            false,
        );
        c.path((x + len - 9, y), &[(-4, -2), (0, 2), (4, -2)], 2, fg);
    }

    pub(super) fn draw_panel(&self, c: &mut Canvas<'_>, panel: Panel, focus: Option<Target>) {
        let Some(profile) = self.profile else {
            return;
        };
        let st = self.style;
        let p = st.color;
        self.paper(c);
        let s = self.sheet;
        let row = |y, height| Rect::new(s.x + 16, s.y + y, s.w - 32, height);
        match panel {
            Panel::Profiles => {
                fit(c, row(8, 36), "App profiles", st.heading, p.ink, false);
                fit(
                    c,
                    row(44, 20),
                    "Separate app data and grants.",
                    st.meta,
                    p.muted,
                    false,
                );
                fit(
                    c,
                    row(65, 20),
                    "Notes and Files stay shared.",
                    st.meta,
                    p.muted,
                    false,
                );
                fit(
                    c,
                    row(206, 28),
                    "Lab profiles have no passcode.",
                    st.meta,
                    p.warning,
                    true,
                );
            }
            Panel::Discard(item) => {
                icon(c, item, Rect::new(s.center().0 - 18, s.y + 13, 36, 36));
                fit(c, row(56, 36), "Discard draft?", st.heading, p.ink, true);
                let mut info = Text::<64>::EMPTY;
                let _ = write!(&mut info, "Changes in {}", name(item));
                fit(c, row(96, 26), info.as_str(), st.body, p.ink, true);
                fit(c, row(122, 24), "will be lost.", st.body, p.ink, true);
            }
            Panel::Access(app) => {
                let title = row(8, 36);
                icon(c, app.item, Rect { w: 36, ..title });
                fit(
                    c,
                    Rect {
                        x: title.x + 46,
                        w: title.w - 46,
                        ..title
                    },
                    name(app.item),
                    st.heading,
                    p.ink,
                    false,
                );
                let mut info = Text::<64>::EMPTY;
                let arch = match app.cpu {
                    Cpu::Arm64 => "ARM64",
                    Cpu::X64 => "x86-64",
                };
                let _ = write!(
                    &mut info,
                    "{} v{} · {}",
                    family(app.item),
                    app.version,
                    arch
                );
                fit(c, row(46, 20), info.as_str(), st.meta, p.muted, false);
                info.clear();
                let mode = match app.route {
                    Route::Adapted => "Adapted",
                    Route::Direct => "Direct",
                    Route::Fallback(_) => "Original",
                    Route::Native => "Native",
                };
                let _ = write!(&mut info, "{} · {}", profile.name(), mode);
                fit(c, row(67, 20), info.as_str(), st.meta, p.muted, false);
                c.fill(row(96, 1), p.rule);
                fit(
                    c,
                    row(102, 26),
                    "Session permissions",
                    st.label,
                    p.accent,
                    false,
                );
                for (i, (scope, label)) in GRANTS.into_iter().enumerate() {
                    let bounds = row(130 + i as i32 * 32, 32);
                    fit(
                        c,
                        Rect {
                            w: bounds.w - 48,
                            ..bounds
                        },
                        label,
                        st.body,
                        p.ink,
                        false,
                    );
                    let permitted = app.rights.allows(scope);
                    let tag = Rect::new(bounds.right() - 43, bounds.y + 3, 43, 26);
                    c.rounded(tag, 9, if permitted { p.selected } else { p.pane });
                    fit(
                        c,
                        tag,
                        if permitted { "On" } else { "Off" },
                        st.label,
                        if permitted { p.accent } else { p.muted },
                        true,
                    );
                }
                c.fill(row(263, 1), p.rule);
                fit(
                    c,
                    row(266, 28),
                    "Ending discards unsaved edits.",
                    st.meta,
                    p.warning,
                    true,
                );
            }
        }
        for control in self.controls() {
            let r = control.area;
            if Some(control.target) == focus {
                c.rounded(r.inset(-2, -2), st.item_corner + 2, p.accent);
                c.rounded(r, st.item_corner, p.paper);
            }
            let inner = r.inset(2, 2);
            if st.high_contrast && Some(control.target) != focus {
                c.rounded(r, st.item_corner + 2, p.rule);
            }
            match control.target {
                Target::Choose(choice) => {
                    let active = choice == profile;
                    c.rounded(
                        inner,
                        st.item_corner,
                        if active { p.selected } else { p.pane },
                    );
                    let (x, y) = (r.right() - 26, r.center().1);
                    c.disc(x, y, 10, if active { p.accent } else { p.muted });
                    if active {
                        c.path((x, y), &[(-4, 0), (-1, 3), (5, -4)], 2, p.on_accent);
                    } else {
                        c.disc(x, y, 8, p.pane);
                    }
                    fit(
                        c,
                        Rect::new(r.x + 16, r.y, r.w - 62, r.h),
                        choice.name(),
                        st.body,
                        p.ink,
                        false,
                    );
                }
                Target::Cancel | Target::EndAccess | Target::Discard => {
                    let (label, bg, fg) = if control.target == Target::Cancel {
                        ("Back", p.pane, p.ink)
                    } else if control.target == Target::Discard {
                        ("Discard", p.warning, p.paper)
                    } else {
                        ("End access", p.warning, p.paper)
                    };
                    c.rounded(inner, st.item_corner, bg);
                    fit(c, inner.inset(5, 0), label, st.label, fg, true);
                }
                _ => (),
            }
        }
    }
}
