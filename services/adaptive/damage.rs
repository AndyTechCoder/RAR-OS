//! Retain one exclusively borrowed physical buffer. Never retain a picture,
//! a command, an application string, a grant token or a reference to a worker.
#![forbid(unsafe_code)]
use super::super::{appview, contract::bridge::Route, surface::Selection as Cursor};
use super::{
    Cache, Channel, Error, Front, Keypad, Page, Phase, Point, Preferences, Rect, Result, Rights,
    Stamp, Start, State, Store, Target, keyboard,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Body {
    Controls,
    Checklist,
    Bitmap,
    Terminal(State),
    Hidden(Phase),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Selection {
    app: Start,
    route: Route,
    body: Body,
    rights: Rights,
    upgrade: bool,
    unsaved: bool,
}

#[derive(Clone, Copy)]
struct Last {
    stamp: Stamp,
    page: Page,
    sequence: u64,
    screen: Rect,
    preferences: Preferences,
    cursor: Option<Point>,
    focus: Option<Target>,
    all_apps: bool,
    selection: Option<Selection>,
    scroll: i32,
    notice: bool,
    keys: Option<Keypad>,
    // Field number and cluster boundaries only. Never retain user text.
    edit: Option<Cursor>,
    pack: appview::checklist::Focus,
}

pub struct Retained<'a> {
    pixels: &'a mut [u32],
    font: &'a mut Cache,
    last: Option<Last>,
}

impl<'a> Retained<'a> {
    pub fn new(pixels: &'a mut [u32], font: &'a mut Cache) -> Self {
        Self {
            pixels,
            font,
            last: None,
        }
    }
    pub fn pixels(&self) -> &[u32] {
        self.pixels
    }
    pub fn invalidate(&mut self) {
        self.last = None;
    }
}

/// At most four native edit areas plus old and new cursor bounds. Collapse to
/// a full repaint if a future implementation emits more. Every region is
/// clipped before presentation. Duplicate or nested regions have no effect.
#[derive(Clone, Copy, Default)]
pub struct Damage {
    areas: [Rect; 6],
    count: usize,
}
impl Damage {
    fn full(screen: Rect) -> Self {
        let mut value = Self::default();
        value.areas[0] = screen;
        value.count = 1;
        value
    }
    fn add(&mut self, screen: Rect, area: Rect) {
        let area = area.clip(screen);
        if area.empty() || self.regions().iter().any(|&r| area.clip(r) == area) {
            return;
        }
        let mut i = 0;
        while i < self.count {
            let r = self.areas[i];
            if r.clip(area) == r {
                self.count -= 1;
                self.areas[i] = self.areas[self.count];
            } else {
                i += 1;
            }
        }
        if self.count == self.areas.len() {
            *self = Self::full(screen);
            return;
        }
        self.areas[self.count] = area;
        self.count += 1;
        if self.pixels() >= screen.w * screen.h {
            *self = Self::full(screen);
        }
    }
    pub fn regions(&self) -> &[Rect] {
        &self.areas[..self.count]
    }
    pub fn pixels(&self) -> i32 {
        self.regions().iter().map(|r| r.w * r.h).sum()
    }
}

impl<S: Store, C: Channel> Front<'_, '_, S, C> {
    fn describe(&mut self) -> Result<Last> {
        let selection = if self.page == Page::Application {
            let phase = self.portal.phase();
            let body = if phase != Phase::Foreground {
                Body::Hidden(phase)
            } else {
                // Revalidate even for a stationary cursor or ignored event.
                let picture = self.portal.picture()?;
                if picture.image().is_some() {
                    Body::Bitmap
                } else if picture.packing().is_some() {
                    Body::Checklist
                } else if let Some(state) = picture.state() {
                    Body::Terminal(state)
                } else {
                    Body::Controls
                }
            };
            let w = self.window()?;
            Some(Selection {
                app: self.active.ok_or(Error::Closed)?,
                route: self.portal.selected()?.route,
                body,
                rights: self.grants,
                upgrade: w.upgrade,
                unsaved: w.unsaved,
            })
        } else {
            None
        };
        Ok(Last {
            stamp: self.stamp(),
            page: self.page,
            sequence: self.sequence,
            screen: self.screen(),
            preferences: self.workspace.preferences,
            cursor: self.workspace.cursor,
            focus: self.focus,
            all_apps: self.all_apps,
            selection,
            scroll: self.scroll,
            notice: self.notice.is_some(),
            keys: self.keys,
            edit: self.entry.selection,
            pack: self.pack,
        })
    }
    /// The same service epoch pins the same surface, including all text
    /// and focus. A local caret or selection does not invalidate the
    /// surrounding app. A reveal that scrolls still needs the viewport.
    fn edit_damage(&mut self, old: Last, now: Last) -> Result<Rect> {
        use super::{Layout, Role};
        let w = self.window()?;
        let picture = self.portal.picture()?;
        let layout = Layout::new(w, &picture.controls, self.scroll, self.reveal)?;
        if old.scroll != layout.scroll {
            return Ok(w.viewport);
        }
        let Some(cell) = layout.find(picture.controls.focus) else {
            return Ok(w.viewport);
        };
        let n = layout.node(cell);
        if n.role != Role::Edit {
            return Ok(w.viewport);
        }
        self.reveal = false;
        if old.edit == now.edit {
            return Ok(Rect::default());
        }
        let previous = cell.line(old.edit, n);
        let current = cell.line(now.edit, n);
        Ok(appview::selection_damage(previous, current).clip(w.viewport))
    }
    fn repaint(&mut self, old: Option<Last>, now: Last) -> Result<Damage> {
        let screen = now.screen;
        let full = Damage::full(screen);
        let Some(old) = old else {
            return Ok(full);
        };
        if old.stamp.display != now.stamp.display
            || old.stamp.owner != now.stamp.owner
            || old.stamp.invocation != now.stamp.invocation
            || old.preferences != now.preferences
            || old.screen != screen
            || old.keys.map(|k| k.recipient) != now.keys.map(|k| k.recipient)
            || old.sequence.checked_add(1) != Some(now.sequence)
        {
            return Ok(full);
        }
        let mut areas = Damage::default();
        if old.selection != now.selection {
            let (Some(mut previous), Some(current)) = (old.selection, now.selection) else {
                return Ok(full);
            };
            // A changed checkpoint or upgrade affordance alone affects
            // the trusted badge. Keep the content and pointer rules below.
            previous.unsaved = current.unsaved;
            previous.upgrade = current.upgrade;
            if previous != current || old.page != Page::Application || now.page != Page::Application
            {
                return Ok(full);
            }
            areas.add(screen, self.window()?.badge());
        }
        match (old.page, now.page) {
            (Page::Native, Page::Native) => {
                let Some(pending) = self.native_damage else {
                    return Ok(full);
                };
                for r in pending {
                    areas.add(screen, r);
                }
            }
            (Page::Sheet(before), Page::Sheet(after))
                if before.start.item == after.start.item
                    && before.start.cpu == after.start.cpu
                    && before.update == after.update =>
            {
                if old.focus != now.focus || before != after {
                    areas.add(screen, self.drawer()?.sheet);
                }
            }
            (Page::Library, Page::Library)
                if old.focus == now.focus && old.all_apps == now.all_apps =>
            {
                ()
            }
            (Page::Application, Page::Application) => {
                let w = self.window()?;
                let body = now.selection.ok_or(Error::State)?.body;
                if old.keys != now.keys {
                    areas.add(screen, keyboard::bounds(screen));
                }
                if old.notice || now.notice {
                    areas.add(screen, w.content);
                } else if old.stamp.epoch != now.stamp.epoch {
                    areas.add(screen, w.viewport);
                } else {
                    match body {
                        Body::Checklist
                            if self.edited || old.pack != now.pack || old.edit != now.edit =>
                        {
                            areas.add(screen, w.content);
                        }
                        Body::Controls | Body::Terminal(_) if old.scroll != now.scroll => {
                            areas.add(screen, w.viewport)
                        }
                        Body::Controls if self.reveal || self.edited || old.edit != now.edit => {
                            areas.add(screen, self.edit_damage(old, now)?)
                        }
                        Body::Terminal(State::Input) if self.edited => areas.add(screen, w.field()),
                        _ => (),
                    }
                }
            }
            (Page::Problem(a), Page::Problem(b)) if a == b => (),
            _ => return Ok(full),
        }
        if old.cursor != now.cursor {
            for point in [old.cursor, now.cursor].into_iter().flatten() {
                areas.add(
                    screen,
                    Rect::new(i32::from(point.x) - 4, i32::from(point.y) - 4, 24, 28),
                );
            }
        }
        Ok(areas)
    }

    /// Consume a connector packet on a real output. A device event can
    /// change the seat even if the following callback or epoch check
    /// fails. Scrub both strides and select the new mode before anyone
    /// handles the outcome, including the disconnection path.
    pub fn scan_event(
        &mut self,
        frame: super::Frame<'_>,
        now: u64,
        buffer: &mut Retained<'_>,
        switch: impl FnOnce(&[u32], u16),
    ) -> Result<super::Change> {
        use super::super::services::workspace::EXTERNAL;
        let blank = buffer
            .pixels
            .get_mut(..usize::from(EXTERNAL.width) * usize::from(EXTERNAL.height))
            .ok_or(Error::Bounds)?;
        let before = self.workspace.seat.active();
        let outcome = self.event(frame, now);
        let after = self.workspace.seat.active();
        if before.width != after.width {
            buffer.last = None;
            blank.fill(0);
            switch(blank, after.width);
        }
        outcome
    }

    pub fn refresh(&mut self, buffer: &mut Retained<'_>) -> Result<Damage> {
        // A failed or interrupted paint may have changed any part of the
        // buffer. Publish the next stamp only after the entire draw succeeds.
        self.painted = None;
        let old = buffer.last.take();
        self.validate()?;
        let mut next = self.describe()?;
        let changes = self.repaint(old, next)?;
        for &rect in changes.regions() {
            self.compose(buffer.pixels, buffer.font, rect)?;
        }
        next.scroll = self.scroll;
        buffer.last = Some(next);
        self.painted = Some(next.stamp);
        Ok(changes)
    }
}
