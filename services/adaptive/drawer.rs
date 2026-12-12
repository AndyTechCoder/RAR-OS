//! Trusted application picker and per-launch access sheet. The optional
//! worker cannot draw, populate or change a review.
#![forbid(unsafe_code)]
use super::{
    appview::icon,
    contract::{
        bridge::{Preference, Route},
        protocol::{Item, Start},
        types::{Error, Result, Rights},
    },
    services::{
        art,
        font::Face,
        paint::Canvas,
        theme::Style,
        ui::{App, Ink, Preferences, Rect},
    },
    surface::name,
};

#[path = "privacy.rs"]
mod privacy;
pub use privacy::{Access, Panel, Profile};

const EXTRA: [Item; 11] = [
    Item::Trail,
    Item::Pages,
    Item::Card,
    Item::Lookout,
    Item::Journal,
    Item::Coast,
    Item::Family,
    Item::Packing,
    Item::Sum,
    Item::Postcard,
    Item::Waypoints,
];
// Native shortcuts, installed applications, view switch and account.
const NATIVE: usize = App::INSTALLED.len();
const CAPACITY: usize = NATIVE + EXTRA.len() + 2;
const GRANTS: [(Rights, &str); 4] = [
    (Rights::DOCUMENT, "Private storage"),
    (Rights::NOTIFY, "Notifications"),
    (Rights::COARSE, "Approx. location"),
    (Rights::PROCESS, "Child processes"),
];

/// App tiles have less space than the trusted review, which always
/// shows the full name. Keep compact captions unique across the grid.
fn caption(item: Item, width: i32, face: Face) -> (&'static str, Face) {
    let full = name(item);
    if face.measure(full) <= width {
        return (full, face);
    }
    let short = match item {
        Item::Trail => "Trail",
        Item::Pages => "Reading",
        Item::Card | Item::CardSend => "Card",
        Item::Journal => "Journal",
        Item::Family => "Process",
        Item::Waypoints => "Trips",
        Item::Packing => "Pack",
        Item::Sum => "Sum",
        _ => full,
    };
    if face.measure(short) <= width {
        (short, face)
    } else {
        (
            short,
            if Face::regular(12).measure(short) <= width {
                Face::regular(12)
            } else {
                Face::regular(10)
            },
        )
    }
}

fn family(item: Item) -> &'static str {
    match item {
        Item::Card
        | Item::CardSend
        | Item::Lookout
        | Item::Trail
        | Item::Update
        | Item::Pages
        | Item::Waypoints
        | Item::WayUpdate
        | Item::Postcard
        | Item::PostPreview
        | Item::WayProgress => "Android",
        _ => "Linux",
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Target {
    Native(App),
    Package(Item),
    Browse,
    Profiles,
    Choose(Profile),
    EndAccess,
    Discard,
    Toggle(Rights),
    Route,
    Cancel,
    Confirm,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Review {
    pub start: Start,
    pub initial: Route,
    pub update: bool,
    pub rights: Rights,
    limit: Rights,
}
impl Review {
    pub fn new(
        start: Start,
        initial: Route,
        request: Rights,
        retain: Option<Rights>,
    ) -> Result<Self> {
        let request = if start.item == Item::Lookout {
            let declared = Rights::VIEW
                .with(Rights::DOCUMENT)
                .with(Rights::COARSE)
                .with(Rights::PRECISE);
            if request != declared || retain.is_some() {
                return Err(Error::Policy);
            }
            // Only the separate, live location prompt can elevate this release.
            Rights::VIEW
        } else {
            request
        };
        if !request.allows(Rights::VIEW)
            || start.preference != Preference::Automatic
            || !matches!(initial, Route::Adapted | Route::Fallback(_))
            || !GRANTS
                .into_iter()
                .fold(Rights::VIEW, |a, (b, _)| a.with(b))
                .allows(request)
        {
            return Err(Error::Policy);
        }
        let limit = retain.map_or(request, |old| request.intersect(old));
        if !limit.allows(Rights::VIEW) {
            return Err(Error::Denied);
        }
        let rights = if retain.is_some() {
            limit
        } else {
            limit.intersect(Rights::VIEW.with(Rights::DOCUMENT))
        };
        Ok(Self {
            start,
            initial,
            update: retain.is_some(),
            rights,
            limit,
        })
    }
    pub fn toggle(&mut self, right: Rights) -> Result<()> {
        if !self.limit.allows(right) || !GRANTS.iter().any(|g| g.0 == right) {
            return Err(Error::Denied);
        }
        self.rights = if self.rights.allows(right) {
            self.rights.without(right)
        } else {
            self.rights.with(right)
        };
        Ok(())
    }
    pub fn route(&mut self) {
        self.start.preference = if self.start.preference == Preference::Automatic {
            Preference::Direct
        } else {
            Preference::Automatic
        };
    }
    pub fn selected(&self) -> Route {
        if self.start.preference == Preference::Direct {
            Route::Direct
        } else {
            self.initial
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Control {
    pub area: Rect,
    pub target: Target,
}
#[derive(Clone, Copy)]
pub struct Drawer {
    pub screen: Rect,
    pub list: Rect,
    pub native: Rect,
    pub sheet: Rect,
    pub review: Option<Review>,
    pub style: Style,
    pub profile: Option<Profile>,
    pub panel: Option<Panel>,
    pub all_apps: bool,
    controls: [Control; CAPACITY],
    count: usize,
}
impl Drawer {
    pub fn new(
        width: u16,
        height: u16,
        prefs: Preferences,
        review: Option<Review>,
    ) -> Result<Self> {
        if !(256..=640).contains(&width) || !(384..=480).contains(&height) {
            return Err(Error::Bounds);
        }
        let w = i32::from(width);
        let h = i32::from(height);
        let style = Style::from(prefs);
        let wide = w >= 500;
        let featured = if !wide && h < 424 { 5 } else { 6 };
        let row = if wide {
            ((h - 116) / 6).clamp(44, 56)
        } else {
            ((h - 176) / 6).clamp(44, 50)
        };
        let list = if wide {
            let right = w * 53 / 100;
            Rect::new(w - right - 24, (h - 6 * row - 56) / 2, right, 6 * row + 56)
        } else {
            let top = h - featured * row - if h < 424 { 52 } else { 46 };
            Rect::new(0, top, w, h - top)
        };
        let native = if wide {
            Rect::new(14, list.bottom() - 184, list.x - 28, 174)
        } else {
            let top = (list.y - 72).max(44);
            Rect::new(2, top, w - 4, (list.y - top).min(64))
        };
        let mut ui = Self {
            screen: Rect::new(0, 0, w, h),
            list,
            native,
            style,
            review,
            sheet: Rect::default(),
            controls: [Control {
                area: Rect::default(),
                target: Target::Cancel,
            }; CAPACITY],
            all_apps: false,
            profile: None,
            panel: None,
            count: 0,
        };
        if let Some(r) = review {
            let count = GRANTS.iter().filter(|g| r.limit.allows(g.0)).count() as i32;
            let spacing = if h < 430 { 44 } else { 50 };
            let height = 158 + spacing * (1 + count);
            let width = (w - 20).min(370);
            let sheet = Rect::new((w - width) / 2, (h - height) / 2, width, height);
            ui.sheet = sheet;
            let pad = if width < 260 { 10 } else { 16 };
            let mut line = Rect::new(sheet.x + pad, sheet.y + 86, width - 2 * pad, spacing);
            ui.add(line, Target::Route);
            for (grant, _) in GRANTS {
                if r.limit.allows(grant) {
                    line.y += spacing;
                    ui.add(line, Target::Toggle(grant));
                }
            }
            let button = Rect::new(line.x, sheet.bottom() - 58, (line.w - 8) / 2, 46);
            ui.add(button, Target::Cancel);
            ui.add(
                Rect {
                    x: button.right() + 8,
                    ..button
                },
                Target::Confirm,
            );
        } else {
            let n = NATIVE as i32;
            let cols = if wide { (n + 1) / 2 } else { n };
            for app in App::INSTALLED {
                let index = app.index() as i32;
                let (x, y) = (index % cols, index / cols);
                let step = native.h / if wide { 2 } else { 1 };
                let area = Rect::new(
                    native.x + x * native.w / cols,
                    native.y + y * step,
                    (x + 1) * native.w / cols - x * native.w / cols,
                    step,
                );
                ui.add(area, Target::Native(app));
            }
            let first = list.bottom() - featured * row - if wide { 12 } else { 8 };
            for (index, item) in EXTRA
                .into_iter()
                .filter(|item| !matches!(item, Item::Lookout | Item::Packing))
                .take(featured as usize)
                .enumerate()
            {
                let area = Rect::new(list.x + 9, first + index as i32 * row, list.w - 18, row);
                ui.add(area, Target::Package(item));
            }
            ui.add(
                Rect::new(list.right() - 119, first - 44, 108, 44),
                Target::Browse,
            );
        }
        Ok(ui)
    }
    /// Transform only the lower part of the library. Reviews and account
    /// controls can never be installed from an application's view tree.
    pub fn catalog(mut self, all: bool) -> Result<Self> {
        if !all {
            return Ok(self);
        }
        if self.review.is_some() || self.profile.is_some() || self.panel.is_some() || self.all_apps
        {
            return Err(Error::State);
        }
        let browse = self.controls[self.count - 1];
        let first = self.controls[NATIVE].area;
        let bottom = self.controls[self.count - 2].area.bottom();
        // Keep the first and last rows stable on both device classes. A fourth
        // row would crowd the small panel and its native shortcuts.
        let grid = [&EXTRA[..4], &EXTRA[4..8], &EXTRA[8..]];
        let rows = grid.len() as i32;
        let y = |i| first.y + i * (bottom - first.y) / rows;
        self.count = NATIVE;
        for (row, items) in grid.into_iter().enumerate() {
            let x = |i| first.x + i * first.w / items.len() as i32;
            for (col, &item) in items.iter().enumerate() {
                let (col, row) = (col as i32, row as i32);
                let r = Rect::new(x(col), y(row), x(col + 1) - x(col), y(row + 1) - y(row));
                if r.h < 54 || r.w < 44 {
                    return Err(Error::Bounds);
                }
                self.add(r, Target::Package(item));
            }
        }
        self.add(browse.area, browse.target);
        self.all_apps = true;
        Ok(self)
    }
    fn add(&mut self, area: Rect, target: Target) {
        self.controls[self.count] = Control { area, target };
        self.count += 1;
    }
    pub fn controls(&self) -> &[Control] {
        &self.controls[..self.count]
    }
    pub fn hit(&self, x: i32, y: i32) -> Option<Target> {
        self.controls()
            .iter()
            .find(|t| t.area.contains(x, y))
            .map(|t| t.target)
    }
    pub fn focus(&self, old: Option<Target>, next: bool) -> Target {
        let pos = old.and_then(|t| self.controls().iter().position(|c| c.target == t));
        let i = if next {
            pos.map_or(0, |i| (i + 1) % self.count)
        } else {
            pos.map_or(self.count - 1, |i| (i + self.count - 1) % self.count)
        };
        self.controls[i].target
    }
    pub fn draw(&self, c: &mut Canvas<'_>, focus: Option<Target>) {
        let st = self.style;
        let p = st.color;
        let wide = self.screen.w >= 500;
        let (ink, sub) = if st.high_contrast {
            (p.ink, p.ink)
        } else {
            (0xf8fffc, 0xdff6f4)
        };
        if let Some(r) = self.review {
            self.review_sheet(c, r, focus);
            return;
        }
        if let Some(panel) = self.panel {
            self.draw_panel(c, panel, focus);
            return;
        }
        let list = self.list;
        c.behind_round(list, st.corner + 4, |c| {
            art::backdrop(c, self.screen, st.high_contrast);
        });
        let (x, y) = if wide {
            (30, list.y + 8)
        } else {
            (16, (self.native.y - 14) / 2)
        };
        art::monogram(c, x, y, ink);
        c.text(x + 26, y, "RAR OS", Face::strong(13), ink);
        if wide {
            c.text(x, y + 34, "Apps", st.title, ink);
            let top = y + if self.profile.is_some() { 128 } else { 80 };
            let r = Rect::new(x, top, list.x - x * 2, self.native.y - top - 14);
            if st.cover && r.h >= 42 {
                art::coast(c, r, st.item_corner);
            }
        } else if self.profile.is_none() {
            c.text(
                self.screen.w - 16 - st.label.measure("Apps"),
                y,
                "Apps",
                st.label,
                ink,
            );
        }
        let radius = st.corner + 4;
        let bg = if wide {
            list
        } else {
            Rect {
                h: list.h + radius,
                ..list
            }
        };
        c.rounded(bg, radius, p.paper);
        let first = self.controls[NATIVE].area;
        if first.y - list.y >= 34 {
            c.label(
                Rect::new(list.x + 20, list.y + 3, list.w - 143, first.y - list.y - 3),
                if self.all_apps {
                    "All apps"
                } else {
                    "Top apps"
                },
                st.label,
                p.accent,
                false,
            );
        }
        for &Control { area: r, target } in self.controls() {
            let selected = Some(target) == focus;
            match target {
                Target::Profiles => self.draw_profile(c, r, selected, ink),
                Target::Native(app) => {
                    if selected {
                        c.rounded(r.inset(2, 0), 12, ink);
                        c.rounded(r.inset(4, 2), 10, 0x173e49);
                    }
                    art::icon(c, app, Rect::new(r.x, r.y + 4, r.w, r.h - 31));
                    let label = Rect::new(r.x, r.bottom() - 26, r.w, 23);
                    let face = if r.w < 79 { Face::regular(10) } else { st.meta };
                    c.label(
                        label,
                        app.caption(r.w),
                        face,
                        if selected { ink } else { sub },
                        true,
                    );
                }
                Target::Browse => {
                    let width = if self.all_apps { 80 } else { r.w };
                    let button = Rect::new(r.right() - width, r.bottom() - 34, width, 30);
                    c.rounded(button, 15, if selected { p.accent } else { p.selected });
                    let tone = if selected { p.paper } else { p.accent };
                    let (x, y) = (button.x + 17, button.center().1);
                    if self.all_apps {
                        for dy in [-5, 0, 5] {
                            c.fill(Rect::new(x - 5, y + dy - 1, 12, 2), tone);
                        }
                    } else {
                        for dx in [-6, 1] {
                            for dy in [-6, 1] {
                                c.rounded(Rect::new(x + dx, y + dy, 5, 5), 1, tone);
                            }
                        }
                    }
                    c.label(
                        Rect::new(button.x + 29, button.y, button.w - 32, button.h),
                        if self.all_apps { "List" } else { "All apps" },
                        Face::strong(13),
                        tone,
                        true,
                    );
                }
                Target::Package(item) if self.all_apps => {
                    if selected {
                        c.rounded(r.inset(2, 1), st.item_corner, p.selected);
                    }
                    let (caption, face) = caption(item, r.w - 6, st.meta);
                    let space = (r.h - 54) / 2;
                    icon(c, item, Rect::new(r.x, r.y + space, r.w, 34));
                    c.label(
                        Rect::new(r.x + 2, r.y + space + 34, r.w - 4, 20),
                        caption,
                        face,
                        p.ink,
                        true,
                    );
                }
                Target::Package(item) => {
                    if selected {
                        c.rounded(r, st.item_corner, p.selected);
                    }
                    icon(c, item, Rect::new(r.x + 7, r.y, 36, r.h));
                    let (x, y) = (r.right() - 15, r.center().1);
                    c.path((x, y), &[(-3, -5), (2, 0), (-3, 5)], 2, p.muted);
                    let mut body = Rect::new(r.x + 53, r.y, r.w - 82, r.h);
                    let platform = family(item);
                    let width = st.meta.measure(platform);
                    if self.list.w
                        >= st.body.measure("Reading list") + st.meta.measure("Android") + 114
                        && body.w >= st.body.measure(name(item)) + width + 14
                    {
                        c.label(
                            Rect {
                                x: body.right() - width,
                                w: width,
                                ..body
                            },
                            platform,
                            st.meta,
                            p.muted,
                            true,
                        );
                        body.w -= width + 14;
                    }
                    c.label(body, name(item), st.body, p.ink, false);
                    if r.y != first.y && !selected {
                        c.fill(Rect::new(body.x, r.y, r.right() - body.x - 10, 1), p.rule);
                    }
                }
                _ => (),
            }
        }
    }

    fn paper(&self, c: &mut Canvas<'_>) {
        let st = self.style;
        let p = st.color;
        let sheet = self.sheet;
        c.behind_round(sheet, st.corner, |c| {
            art::backdrop(c, self.screen, st.high_contrast);
            if st.high_contrast {
                c.rounded(sheet.inset(-2, -2), st.corner + 2, p.accent);
            } else {
                for (extra, dy, a) in [(10, 7, 15), (5, 4, 30), (2, 3, 39)] {
                    c.shade(
                        Rect {
                            y: sheet.y + dy,
                            ..sheet
                        }
                        .inset(-extra, -extra),
                        st.corner + extra,
                        a,
                        |_, _| 0x081828,
                    );
                }
            }
        });
        c.rounded(sheet, st.corner, p.paper);
    }
    fn review_sheet(&self, c: &mut Canvas<'_>, review: Review, focus: Option<Target>) {
        let st = self.style;
        let p = st.color;
        let sheet = self.sheet;
        let r = self.controls[0].area;
        let item = review.start.item;
        self.paper(c);
        icon(c, item, Rect::new(r.x, sheet.y + 14, 40, 42));
        let title = Rect::new(r.x + 50, sheet.y + 12, r.w - 50, 27);
        c.label(title, name(item), st.heading, p.ink, false);
        let version = match item {
            Item::Update | Item::WayUpdate | Item::PostPreview | Item::CardSend
                if review.update =>
            {
                "Android · Update to v2"
            }
            Item::Update | Item::WayUpdate | Item::PostPreview | Item::CardSend => {
                "Android · Version 2"
            }
            Item::WayProgress if review.update => "Android · Update to v3",
            Item::WayProgress => "Android · Version 3",
            Item::SumUpdate | Item::PackingUpdate if review.update => "Linux · Update to v2",
            Item::SumUpdate | Item::PackingUpdate => "Linux · Version 2",
            Item::Trail
            | Item::Pages
            | Item::Card
            | Item::Waypoints
            | Item::Postcard
            | Item::Lookout => "Android · Version 1",
            _ => "Linux · Version 1",
        };
        c.label(
            Rect {
                y: title.bottom(),
                h: 22,
                ..title
            },
            version,
            Face::regular(12),
            p.muted,
            false,
        );
        let label = if item == Item::Lookout {
            "Location on request"
        } else if review.update {
            "Keep existing access"
        } else {
            "Access for 10 minutes"
        };
        c.label(
            Rect::new(r.x, sheet.y + 62, r.w, 22),
            label,
            st.meta,
            p.accent,
            false,
        );
        for &Control { area, target } in self.controls() {
            let active = focus == Some(target);
            let round = st.item_corner;
            if active {
                c.rounded(area, round, p.accent);
                c.rounded(area.inset(2, 2), round - 2, p.paper);
            }
            let left = area.inset(6, 0);
            match target {
                Target::Cancel | Target::Confirm => {
                    let (label, bg, fg) = if target == Target::Cancel {
                        ("Cancel", p.pane, p.ink)
                    } else {
                        (
                            if review.update { "Update" } else { "Open" },
                            p.accent,
                            p.on_accent,
                        )
                    };
                    c.rounded(if active { area.inset(4, 4) } else { area }, round, bg);
                    c.label(area, label, st.label, fg, true);
                }
                Target::Route => {
                    let label = match review.selected() {
                        Route::Adapted => "RAR view",
                        Route::Direct => "Direct",
                        _ => "Original",
                    };
                    let w = st.label.measure(label) + 27;
                    let split = left.right() - w;
                    let label_width = split - left.x - 3;
                    c.label(
                        Rect {
                            w: label_width,
                            ..left
                        },
                        "Display",
                        if st.body.measure("Display") <= label_width {
                            st.body
                        } else {
                            st.meta
                        },
                        p.ink,
                        false,
                    );
                    c.label(
                        Rect {
                            x: split,
                            w: w - 24,
                            ..left
                        },
                        label,
                        st.label,
                        p.accent,
                        true,
                    );
                    c.path(
                        (left.right() - 9, left.center().1),
                        &[(-5, -3), (0, 2), (5, -3)],
                        2,
                        p.accent,
                    );
                }
                Target::Toggle(right) => {
                    let label = GRANTS.iter().find(|g| g.0 == right).unwrap().1;
                    if !active {
                        c.fill(Rect::new(left.x, left.y, left.w, 1), p.rule);
                    }
                    let text = Rect {
                        w: left.w - 55,
                        ..left
                    };
                    let face = if st.body.measure(label) <= text.w {
                        st.body
                    } else {
                        st.meta
                    };
                    c.label(text, label, face, p.ink, false);
                    toggle(
                        c,
                        left,
                        review.rights.allows(right),
                        p.accent,
                        p.on_accent,
                        p.muted,
                        p.paper,
                    );
                }
                _ => (),
            }
        }
    }
}
fn toggle(
    c: &mut Canvas<'_>,
    r: Rect,
    on: bool,
    accent: Ink,
    selected: Ink,
    stroke: Ink,
    paper: Ink,
) {
    let x = r.right() - 43;
    let y = r.center().1;
    let t = Rect::new(x, y - 12, 43, 24);
    if on {
        c.rounded(t, 12, accent);
        c.disc(x + 31, y, 9, selected);
        c.path((x + 11, y), &[(-4, 0), (-1, 3), (4, -3)], 2, selected);
    } else {
        c.rounded(t, 12, stroke);
        c.rounded(t.inset(2, 2), 10, paper);
        c.disc(x + 12, y, 8, stroke);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{contract::types::Cpu, services::ui::Theme};
    fn trail() -> Start {
        Start {
            item: Item::Trail,
            cpu: Cpu::Arm64,
            preference: Preference::Automatic,
        }
    }
    fn all() -> Rights {
        Rights::VIEW
            .with(Rights::DOCUMENT)
            .with(Rights::COARSE)
            .with(Rights::NOTIFY)
    }
    #[test]
    fn sheet_never_adds_rights_on_update() {
        let mut sheet = Review::new(trail(), Route::Adapted, all(), None).unwrap();
        let allowed = Rights::VIEW.with(Rights::DOCUMENT);
        assert_eq!(sheet.rights, allowed);
        for r in [
            Rights::VIEW,
            Rights::PROCESS,
            Rights::NOTIFY.with(Rights::PRECISE),
            Rights::NONE,
        ] {
            assert_eq!(sheet.toggle(r), Err(Error::Denied));
        }
        sheet.route();
        assert_eq!(sheet.selected(), Route::Direct);
        sheet.route();
        assert_eq!(sheet.selected(), Route::Adapted);
        assert_eq!(sheet.rights, allowed);
        let mut update = Review::new(
            Start {
                item: Item::Update,
                ..trail()
            },
            Route::Adapted,
            all(),
            Some(allowed),
        )
        .unwrap();
        assert_eq!(update.toggle(Rights::COARSE), Err(Error::Denied));
        update.toggle(Rights::DOCUMENT).unwrap();
        assert_eq!(update.rights, Rights::VIEW);
        assert!(Review::new(trail(), Route::Native, all(), None).is_err());
        assert!(Review::new(trail(), Route::Adapted, Rights::ALL, None).is_err());
    }
    #[test]
    fn no_refusal_profile_or_unbound_controls() {
        for invalid in [None, Some((0, 0)), Some((1, 1)), Some((2, 0)), Some((3, 5))] {
            let profile = Profile::session(invalid);
            assert_eq!(profile, None);
            let d = Drawer::new(320, 480, Preferences::STANDARD, None).unwrap();
            assert!(matches!(
                d.bind(profile, Some(Panel::Profiles)),
                Err(Error::Denied)
            ));
            assert!(
                !d.bind(profile, None)
                    .unwrap()
                    .controls()
                    .iter()
                    .any(|c| c.target == Target::Profiles)
            );
        }
    }
    #[test]
    fn all_app_cells_are_reachable_without_overlaps_at_every_height() {
        for h in 384..=480 {
            for w in [256, 290, 320, 499, 500, 512, 581, 640] {
                let d = Drawer::new(w, h, Preferences::STANDARD, None)
                    .unwrap()
                    .catalog(true)
                    .unwrap()
                    .bind(Some(Profile::Personal), None)
                    .unwrap();
                let mut focus = None;
                for (i, c) in d.controls().iter().enumerate() {
                    focus = Some(d.focus(focus, true));
                    assert_eq!(focus, Some(c.target));
                    assert_eq!(c.area.clip(d.screen), c.area);
                    assert!(c.area.w >= 44 && c.area.h >= 44);
                    let (x, y) = c.area.center();
                    assert_eq!(d.hit(x, y), focus);
                    for prior in &d.controls()[..i] {
                        assert!(
                            prior.area.clip(c.area).empty(),
                            "{w} {h} {:?} {:?}",
                            prior.target,
                            c.target
                        );
                    }
                }
                assert_eq!(d.count, CAPACITY);
                for size in [12, 14] {
                    let mut captions = Vec::new();
                    for control in d.controls() {
                        if let Target::Package(item) = control.target {
                            let width = control.area.w - 6;
                            let (label, face) = caption(item, width, Face::regular(size));
                            assert!(face.measure(label) <= width, "{label} {w} {width}");
                            assert!(!captions.contains(&label));
                            captions.push(label);
                        }
                    }
                }
                for item in EXTRA {
                    assert_eq!(
                        d.controls()
                            .iter()
                            .filter(|c| c.target == Target::Package(item))
                            .count(),
                        1
                    );
                }
            }
        }
    }
    #[test]
    fn drawer_geometry_click_and_tab_order_match() {
        for (w, h) in [
            (256, 384),
            (290, 436),
            (320, 480),
            (512, 384),
            (581, 436),
            (640, 480),
        ] {
            for (review, panel) in [
                (None, None),
                (
                    Some(Review::new(trail(), Route::Adapted, all(), None).unwrap()),
                    None,
                ),
                (None, Some(Panel::Profiles)),
                (
                    None,
                    Some(Panel::Access(Access {
                        item: Item::Trail,
                        cpu: trail().cpu,
                        version: 1,
                        route: Route::Adapted,
                        rights: all(),
                    })),
                ),
            ] {
                for theme in [Theme::Ink, Theme::Contrast, Theme::Paper] {
                    let d = Drawer::new(
                        w,
                        h,
                        Preferences {
                            large_text: true,
                            theme,
                            ..Preferences::STANDARD
                        },
                        review,
                    )
                    .unwrap()
                    .bind(Some(Profile::Personal), panel)
                    .unwrap();
                    let mut focus = None;
                    for (i, c) in d.controls().iter().enumerate() {
                        focus = Some(d.focus(focus, true));
                        assert_eq!(focus, Some(c.target));
                        assert_eq!(c.area.clip(d.screen), c.area);
                        assert!(c.area.w >= 44 && c.area.h >= 44);
                        let (x, y) = c.area.center();
                        assert_eq!(d.hit(x, y), focus);
                        for prior in &d.controls()[..i] {
                            assert!(prior.area.clip(c.area).empty());
                        }
                    }
                    assert_eq!(d.focus(None, false), focus.unwrap());
                    assert_eq!(d.focus(focus, true), d.controls()[0].target);
                    assert_eq!(d.hit(0, 0), None);
                }
            }
        }
    }
}
