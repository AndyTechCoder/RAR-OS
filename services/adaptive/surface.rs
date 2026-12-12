//! Shared semantic geometry for the trusted optional window. Neither
//! the control model nor application callbacks observe RAR colors.
#![forbid(unsafe_code)]
use super::{
    contract::{
        bridge::Route,
        protocol::{Action, Command, Item},
        types::{Error, Result},
        view::{CONTROLS, Extent, Input, Node, Phase, Role, Surface},
    },
    services::{
        editor::cluster_len,
        font::Face,
        theme::Style,
        ui::{Preferences, Rect},
    },
};

#[path = "inline.rs"]
mod inline;
pub use inline::{Line, Selection, Span};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Back,
    Close,
    Library,
    Upgrade,
    Access,
    Pause,
    Body,
    Control(Command),
}
#[derive(Clone, Copy)]
pub struct Window {
    pub screen: Rect,
    pub frame: Rect,
    pub header: Rect,
    pub back: Rect,
    pub close: Rect,
    pub nav: Rect,
    pub library: Rect,
    pub pause: Rect,
    pub content: Rect,
    pub cover: Rect,
    pub viewport: Rect,
    pub item: Item,
    pub style: Style,
    pub route: Route,
    pub wide: bool,
    pub upgrade: bool,
    pub unsaved: bool,
    pub selection: Option<Selection>,
    /// Distance from the end of this console response in logical pixels.
    pub history: i32,
}
pub fn name(item: Item) -> &'static str {
    match item {
        Item::Trail | Item::Update => "Trail log",
        Item::Pages | Item::Divide => "Reading list",
        Item::Card | Item::CardSend => "Pocket card",
        Item::Lookout => "Lookout",
        Item::Journal => "Field journal",
        Item::Family => "Process log",
        Item::Coast => "Coast",
        Item::Sum | Item::SumUpdate => "Checksum",
        Item::Packing | Item::PackingUpdate => "Packing list",
        Item::Postcard | Item::PostPreview => "Postcard",
        Item::Waypoints | Item::WayUpdate | Item::WayProgress => "Waypoints",
        _ => "Application",
    }
}
impl Window {
    pub fn new(
        width: u16,
        height: u16,
        prefs: Preferences,
        item: Item,
        route: Route,
    ) -> Result<Self> {
        if !(256..=640).contains(&width) || !(384..=480).contains(&height) || route == Route::Native
        {
            return Err(Error::Bounds);
        }
        let style = Style::from(prefs);
        let screen = Rect::new(0, 0, width.into(), height.into());
        // The floating frame spends 120 vertical units on desktop chrome.
        // At 110% and 125% it would obscure a primary action and status.
        // Keep the two-column artwork but use the full height instead.
        let wide = width >= 500 && height >= 460;
        let frame = if wide {
            Rect::new(38, 42, screen.w - 76, screen.h - 120)
        } else {
            Rect::new(0, 0, screen.w, screen.h - 52)
        };
        let header = Rect { h: 54, ..frame };
        let back = Rect::new(frame.x + 4, header.y + 3, 48, 48);
        let close = Rect::new(frame.right() - 52, header.y + 3, 48, 48);
        let nav = if wide {
            Rect::new((screen.w - 310) / 2, screen.h - 64, 310, 52)
        } else {
            Rect::new(0, screen.h - 52, screen.w, 52)
        };
        let library = Rect { w: 100, ..nav };
        let pause = Rect::new(nav.right() - 54, nav.y, 54, nav.h);
        let gap = if wide {
            22
        } else if width < 300 {
            14
        } else {
            18
        };
        let content = Rect::new(
            frame.x + gap,
            header.bottom() + 6,
            frame.w - 2 * gap,
            frame.h - header.h - gap - 6,
        );
        let mut viewport = content;
        let mut cover = Rect::default();
        if style.cover
            && route == Route::Adapted
            && matches!(
                item,
                Item::Trail
                    | Item::Update
                    | Item::Card
                    | Item::CardSend
                    | Item::Waypoints
                    | Item::WayUpdate
                    | Item::Postcard
                    | Item::Lookout
            )
        {
            if screen.w >= 500 && content.w >= 472 {
                let w = (content.w * 41 / 100).min(content.w - 256);
                cover = Rect { w, ..content };
                viewport = Rect {
                    x: cover.right() + 24,
                    w: content.w - w - 24,
                    ..content
                };
            } else if matches!(item, Item::Waypoints | Item::WayUpdate | Item::Postcard) {
                // Leave the editor, two commands and status in view.
                if content.h >= 322 {
                    let h = (content.h - 264).clamp(58, 104);
                    cover = Rect { h, ..content };
                    viewport = Rect {
                        y: cover.bottom() + 8,
                        h: content.h - h - 8,
                        ..content
                    };
                }
            } else if content.h >= 296 {
                let h = (content.h - 222).clamp(64, 124);
                cover = Rect { h, ..content };
                viewport = Rect {
                    y: cover.bottom() + 8,
                    h: content.h - h - 8,
                    ..content
                };
            }
        }
        Ok(Self {
            screen,
            frame,
            header,
            back,
            close,
            nav,
            library,
            pause,
            content,
            cover,
            viewport,
            item,
            style,
            route,
            wide,
            upgrade: item.upgrade().is_some(),
            unsaved: false,
            selection: None,
            history: 0,
        })
    }
    /// The trusted keyboard uses the bottom of the physical surface.
    /// Retain the header and both navigation targets even at 125% scale.
    pub fn editing(mut self) -> Result<Self> {
        // Even if a wider touch display is introduced, remove the outer
        // margins during entry to keep the nav and the field in reach.
        if self.wide {
            self.wide = false;
            self.frame = self.screen;
            self.header = Rect {
                h: 54,
                ..self.frame
            };
            self.back = Rect::new(4, 3, 48, 48);
            self.close = Rect::new(self.screen.right() - 52, 3, 48, 48);
            self.nav = Rect {
                h: 52,
                ..self.screen
            };
            self.library = Rect { w: 100, ..self.nav };
            self.pause = Rect::new(self.nav.right() - 54, self.nav.y, 54, self.nav.h);
            self.content = Rect::new(22, 60, self.screen.w - 44, 0);
        }
        let bottom = super::services::keyboard::bounds(self.screen).y;
        let top = bottom - self.nav.h;
        self.nav.y = top;
        self.library.y = top;
        self.pause.y = top;
        self.frame.h = top - self.frame.y;
        self.content.h = top - 8 - self.content.y;
        if self.content.h < 108 {
            return Err(Error::Bounds);
        }
        self.cover = Rect::default();
        self.viewport = self.content;
        Ok(self)
    }
    pub fn access(&self) -> Rect {
        self.header.inset(52, 3)
    }
    pub fn badge(&self) -> Rect {
        Rect::new(
            self.library.right(),
            self.nav.y,
            self.pause.x - self.library.right(),
            self.nav.h,
        )
    }
    pub fn send(&self) -> Rect {
        Rect::new(
            self.content.right() - 59,
            self.content.bottom() - 57,
            44,
            44,
        )
    }
    pub fn field(&self) -> Rect {
        let interior = self.content.inset(15, 13);
        Rect::new(interior.x, interior.bottom() - 44, interior.w, 44)
    }
    pub fn line(&self, draft: &str) -> Line {
        let field = self.field();
        let rect = Rect::new(field.x + 10, field.y, field.w - 54, field.h);
        Line::new(
            rect,
            self.style.body,
            draft,
            Selection::resolve(self.selection, 0, draft),
        )
    }
    pub fn hit(&self, x: i32, y: i32) -> Option<Hit> {
        if self.upgrade && self.badge().contains(x, y) {
            return Some(Hit::Upgrade);
        }
        for (r, action) in [
            (self.close, Hit::Close),
            (self.back, Hit::Back),
            (self.access(), Hit::Access),
            (self.library, Hit::Library),
            (self.pause, Hit::Pause),
            (self.viewport, Hit::Body),
        ] {
            if r.contains(x, y) {
                return Some(action);
            }
        }
        None
    }
    pub fn picture(&self) -> Rect {
        let r = self.content;
        let scale = (r.w / 128).min(r.h / 80).clamp(1, 4);
        Rect::new(
            r.x + (r.w - scale * 128) / 2,
            r.y + (r.h - scale * 80) / 2,
            128 * scale,
            80 * scale,
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Detail {
    Group,
    Heading,
    Body,
    Value,
    Hint,
    Edit,
    Button,
    Progress,
}
#[derive(Clone, Copy)]
pub struct Cell {
    pub index: usize,
    pub area: Rect,
    pub face: Face,
    pub kind: Detail,
    pub available: bool,
}
impl Cell {
    pub fn line(self, selection: Option<Selection>, node: &Node) -> Line {
        let text = node.text.as_str();
        Line::new(
            self.area.inset(12, 1),
            self.face,
            text,
            Selection::resolve(selection, node.id, text),
        )
    }
    const EMPTY: Self = Self {
        index: 0,
        area: Rect::new(0, 0, 0, 0),
        face: Face::regular(12),
        kind: Detail::Group,
        available: false,
    };
}
/// Word wrap without splitting the editor's supported clusters. One
/// overwide cluster still consumes input so narrow columns always progress.
pub fn wrapped(mut text: &str, face: Face, space: i32) -> impl Iterator<Item = &str> {
    core::iter::from_fn(move || {
        if text.is_empty() {
            return None;
        }
        let mut end = 0;
        let mut width = 0;
        let mut last = None;
        while let Some(ch) = text[end..].chars().next() {
            let bytes = cluster_len(&text[end..]);
            if ch == '\n' {
                let line = &text[..end];
                text = &text[end + bytes..];
                return Some(line);
            }
            if ch == ' ' && end > 0 {
                last = Some((end, end + bytes));
            }
            if width + face.advance(ch) > space && end > 0 {
                let (len, next) = last.unwrap_or((end, end));
                let line = &text[..len];
                text = &text[next..];
                return Some(line);
            }
            width += face.advance(ch);
            end += bytes;
        }
        Some(core::mem::take(&mut text))
    })
}
pub struct Layout<'a> {
    pub surface: &'a Surface,
    pub window: Window,
    cells: [Cell; CONTROLS],
    count: usize,
    pub scroll: i32,
    pub max_scroll: i32,
    compact: bool,
}
impl<'a> Layout<'a> {
    pub fn new(window: Window, surface: &'a Surface, scroll: i32, reveal: bool) -> Result<Self> {
        surface.validate()?;
        if surface.phase != Phase::Foreground {
            return Err(Error::Denied);
        }
        let mut layout = Self {
            window,
            surface,
            cells: [Cell::EMPTY; CONTROLS],
            count: 0,
            scroll: 0,
            max_scroll: 0,
            compact: false,
        };
        let r = window.viewport;
        let mut height = layout.place(0, r.x, r.y, r.w, true)?;
        // Try the smaller RAR gaps before introducing a scrollbar.
        // Preserve the requested type, order and minimum 44-unit hit area.
        if height > r.h && window.route == Route::Adapted {
            layout.count = 0;
            layout.compact = true;
            height = layout.place(0, r.x, r.y, r.w, true)?;
        }
        // Reserve the thumb only for scrollable content. Reflow after
        // narrowing so even a wrapped row stays inside the viewport.
        if height > r.h {
            layout.count = 0;
            height = layout.place(0, r.x, r.y, r.w - 9, true)?;
        }
        layout.max_scroll = (height - r.h).max(0);
        let mut offset = scroll.clamp(0, layout.max_scroll);
        if reveal && let Some(focus) = layout.find(surface.focus) {
            let a = focus.area;
            if a.y - offset < r.y {
                offset = a.y - r.y;
            }
            if a.bottom() - offset > r.bottom() {
                offset = a.bottom() - r.bottom();
            }
        }
        layout.scroll = offset.clamp(0, layout.max_scroll);
        let center = if window.route == Route::Adapted {
            (r.h - height).max(0) / 2
        } else {
            0
        };
        for cell in &mut layout.cells[..layout.count] {
            cell.area.y += center - layout.scroll;
        }
        Ok(layout)
    }
    pub fn cells(&self) -> &[Cell] {
        &self.cells[..self.count]
    }
    pub fn node(&self, c: Cell) -> &'a Node {
        &self.surface.nodes()[c.index]
    }
    pub fn find(&self, id: u32) -> Option<Cell> {
        self.cells()
            .iter()
            .copied()
            .find(|c| self.node(*c).id == id)
    }
    fn look(&self, node: &Node) -> (Detail, Face, i32) {
        let st = self.window.style;
        let direct = self.window.route.original();
        let regular = Face::regular(node.size.clamp(10, 32) as u8);
        let mut kind = match node.role {
            Role::Column | Role::Row => Detail::Group,
            Role::Edit => Detail::Edit,
            Role::Button => Detail::Button,
            Role::Progress | Role::Busy => Detail::Progress,
            Role::Label if node.size >= 26 => Detail::Value,
            Role::Label if self.cells().iter().all(|v| v.kind == Detail::Group) => Detail::Heading,
            Role::Label if self.cells().iter().any(|v| v.kind == Detail::Button) => Detail::Hint,
            _ => Detail::Body,
        };
        if node.clickable && node.role == Role::Label {
            kind = Detail::Button;
        }
        let (face, min) = match kind {
            Detail::Heading => (st.heading, 36),
            Detail::Edit => (st.body, if self.compact { 48 } else { 52 }),
            Detail::Button => (st.heading, if self.compact { 46 } else { 50 }),
            Detail::Value => (Face::strong(32), 58),
            Detail::Hint => (st.meta, 28),
            Detail::Progress => (st.body, 24),
            _ => (st.body, 30),
        };
        let face = if direct && kind != Detail::Button {
            regular
        } else {
            face
        };
        let minimum = if node.interactive() { min.max(44) } else { min };
        (kind, face, minimum.max(face.line() + 8))
    }
    /// Direct layout honors the signed content-width hint. A group
    /// cannot be its own descendant. Surface::add requires each parent
    /// to precede its children and the whole tree has at most 12 nodes.
    fn fit_width(&self, n: &Node, limit: i32) -> i32 {
        if n.width == Extent::Fill || !self.window.route.original() {
            return limit;
        }
        let (kind, face, _) = self.look(n);
        let preferred = match kind {
            Detail::Group => {
                let mut widest = 0;
                let mut count = 0;
                for child in self.surface.nodes() {
                    if child.visible && child.parent == n.id {
                        widest = widest.max(self.fit_width(child, limit));
                        count += 1;
                    }
                }
                if n.role == Role::Row && count > 0 {
                    // Equal lanes, as in the hit-tested row below.
                    widest * count + 5 * (count - 1)
                } else {
                    widest
                }
            }
            Detail::Button => face.measure(n.text.as_str()) + 24,
            Detail::Edit => {
                face.measure(n.text.as_str())
                    .max(face.measure(n.hint.as_str()))
                    + 36
            }
            Detail::Progress => {
                if n.role == Role::Busy {
                    28
                } else {
                    96
                }
            }
            _ => face.measure(n.text.as_str()) + 4,
        };
        preferred
            .max(if n.interactive() { 44 } else { 1 })
            .min(limit)
    }
    fn place(&mut self, index: usize, x: i32, y: i32, width: i32, parent: bool) -> Result<i32> {
        let n = self.surface.nodes().get(index).ok_or(Error::State)?;
        if !n.visible {
            return Ok(0);
        }
        let (kind, face, mut h) = self.look(n);
        let width = self.fit_width(n, width);
        if matches!(n.role, Role::Label | Role::Button) {
            let space = if kind == Detail::Button {
                width - 16
            } else {
                width
            };
            let lines = wrapped(n.text.as_str(), face, space).count() as i32;
            h = h.max(lines * face.line() + if kind == Detail::Button { 16 } else { 8 });
        }
        let enabled = parent && n.enabled;
        let own = self.count;
        if own == CONTROLS || width < 1 {
            return Err(Error::Bounds);
        }
        self.cells[own] = Cell {
            index,
            area: Rect::new(x, y, width, h),
            face,
            kind,
            available: enabled,
        };
        self.count += 1;
        if n.group() {
            let mut children = [0; CONTROLS];
            let mut count = 0;
            for (i, child) in self.surface.nodes().iter().enumerate() {
                if child.visible && child.parent == n.id {
                    if i <= index {
                        return Err(Error::InvalidCode);
                    }
                    children[count] = i;
                    count += 1;
                }
            }
            let gap = if self.window.route.original() {
                5
            } else if self.compact {
                4
            } else {
                self.window.style.gap
            };
            let columns = if n.role == Role::Row {
                count
                    .min(((width + gap) / (44 + gap)).max(1) as usize)
                    .max(1)
            } else {
                1
            };
            let mut top = y;
            for row in children[..count].chunks(columns) {
                let mut row_height = 0;
                let n = row.len() as i32;
                let step = (width + gap) / n;
                for (i, &child) in row.iter().enumerate() {
                    let left = x + i as i32 * step;
                    let w = if i + 1 == row.len() {
                        x + width - left
                    } else {
                        step - gap
                    };
                    row_height = row_height.max(self.place(child, left, top, w, enabled)?);
                }
                top += row_height + gap;
            }
            h = (top - y - gap).max(if n.interactive() { 44 } else { 0 });
        }
        if n.height == Extent::Fill && self.window.route.original() {
            h = h.max(self.window.viewport.h);
        }
        self.cells[own].area.h = h;
        Ok(h)
    }
    pub fn command(&self, input: Input) -> Command {
        Command {
            invocation: self.surface.invocation,
            epoch: self.surface.epoch,
            action: Action::Event(input),
        }
    }
    pub fn hit(&self, x: i32, y: i32) -> Option<Hit> {
        let hit = self.window.hit(x, y)?;
        if hit != Hit::Body {
            return Some(hit);
        }
        for &cell in self.cells().iter().rev() {
            let n = self.node(cell);
            if cell.area.contains(x, y) && n.interactive() {
                if !cell.available {
                    return None;
                }
                let input = if n.role == Role::Edit && !n.clickable {
                    Input::Focus(n.id)
                } else {
                    Input::Activate(n.id)
                };
                return Some(Hit::Control(self.command(input)));
            }
        }
        None
    }
}
