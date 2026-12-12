//! Shell-owned destination picker and independent new-note review.
//! Only the body of the preview comes from an application. A stored
//! offer is useful for one stopped invocation in one account.
#![forbid(unsafe_code)]
use super::super::{
    contract::{protocol::Command, view::ShareText},
    services::ui::{App, Ink},
    surface::wrapped,
};
use super::{
    Action, Canvas, Channel, Error, Face, Failure, FileError, Front, Item, Page, Phase, Rect,
    Result, Start, Store, Style, Text, Tree, appview, art,
};
use core::fmt::Write;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum State {
    Picker,
    Review,
    Pending(u64),
    Saved(u32),
    TextLimit,
    Busy,
    ReadOnly,
    Full,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Target {
    Cancel,
    Next,
    Earlier,
    Later,
}

pub(super) struct Offer {
    account: (usize, u64),
    source: Start,
    stopped: Command,
    text: Option<ShareText>,
    state: State,
    offset: usize,
    focus: Option<Target>,
}
impl Drop for Offer {
    fn drop(&mut self) {
        self.clear();
    }
}

struct Layout {
    screen: Rect,
    panel: Rect,
    preview: Rect,
    cancel: Rect,
    primary: Rect,
    earlier: Rect,
    later: Rect,
    rows: usize,
    count: usize,
    offset: usize,
    style: Style,
}

impl Layout {
    fn new(screen: Rect, style: Style, offer: &Offer) -> Result<Self> {
        if screen.w < 256 || screen.h < 340 {
            return Err(Error::Bounds);
        }
        let width = (screen.w - 24).min(392);
        let height = (screen.h - 24).min(392);
        let panel = Rect::new(
            (screen.w - width) / 2,
            (screen.h - height) / 2,
            width,
            height,
        );
        let x = panel.x + 16;
        let w = width - 32;
        let base = panel.bottom() - 60;
        // Separate rows for selection and approval. A second tap in
        // place must not save, including one stamped for the new frame.
        let (cancel, primary) = if offer.state == State::Picker {
            (Rect::new(x, base, w, 46), Rect::new(x, base - 54, w, 46))
        } else {
            let cancel = Rect::new(x, base, (w - 8) / 2, 46);
            (
                cancel,
                Rect::new(cancel.right() + 8, base, w - cancel.w - 8, 46),
            )
        };
        let earlier = Rect::new(x, primary.y - 50, 56, 44);
        let later = Rect::new(x + w - 56, earlier.y, 56, 44);
        let top = panel.y
            + if offer.state == State::Review {
                120
            } else {
                94
            };
        let preview = Rect::new(x, top, w, earlier.y - top - 4);
        let content = preview.inset(12, 10);
        let rows = (content.h / style.body.line()) as usize;
        if rows == 0 {
            return Err(Error::Bounds);
        }
        let count = offer.text.as_ref().map_or(0, |text| {
            wrapped(text.as_str(), style.body, content.w).count()
        });
        let offset = offer.offset.min(count.saturating_sub(1) / rows * rows);
        Ok(Self {
            screen,
            panel,
            preview,
            cancel,
            primary,
            earlier,
            later,
            rows,
            count,
            offset,
            style,
        })
    }
    fn hit(&self, choice: bool, x: i32, y: i32) -> Option<Target> {
        if !choice {
            return self.cancel_all().contains(x, y).then_some(Target::Cancel);
        }
        if self.cancel.contains(x, y) {
            Some(Target::Cancel)
        } else if self.primary.contains(x, y) {
            Some(Target::Next)
        } else if self.offset > 0 && self.earlier.contains(x, y) {
            Some(Target::Earlier)
        } else if self.offset + self.rows < self.count && self.later.contains(x, y) {
            Some(Target::Later)
        } else {
            None
        }
    }
    fn cancel_all(&self) -> Rect {
        Rect {
            w: self.primary.right() - self.cancel.x,
            ..self.cancel
        }
    }
    fn cycle(&self, old: Option<Target>, forward: bool) -> Target {
        let choices = [
            Some(Target::Cancel),
            Some(Target::Next),
            (self.offset > 0).then_some(Target::Earlier),
            (self.offset + self.rows < self.count).then_some(Target::Later),
        ];
        let Some(mut i) = choices.iter().position(|v| v.is_some() && *v == old) else {
            return Target::Cancel;
        };
        for _ in 0..choices.len() {
            i = (i + if forward { 1 } else { choices.len() - 1 }) % choices.len();
            if let Some(target) = choices[i] {
                return target;
            }
        }
        Target::Cancel
    }
    fn label(
        &self,
        c: &mut Canvas<'_>,
        r: Rect,
        value: &str,
        mut face: Face,
        ink: Ink,
        center: bool,
    ) -> Result<()> {
        while face.measure(value) + 2 > r.w {
            if face.height() <= 12 {
                return Err(Error::Bounds);
            }
            face = Face::regular((face.height() - 1) as u8);
        }
        if face.height() + 2 > r.h || r.clip(self.screen) != r {
            return Err(Error::Bounds);
        }
        c.label(r, value, face, ink, center);
        Ok(())
    }
    fn button(
        &self,
        c: &mut Canvas<'_>,
        r: Rect,
        caption: &str,
        target: Target,
        focus: Option<Target>,
    ) -> Result<()> {
        let st = self.style;
        let p = st.color;
        let primary = target == Target::Next;
        if focus == Some(target) {
            c.rounded(r.inset(-3, -3), st.item_corner + 3, p.ink);
            c.rounded(r.inset(-1, -1), st.item_corner + 1, p.paper);
        }
        c.rounded(
            r,
            st.item_corner,
            if primary { p.accent } else { p.selected },
        );
        self.label(
            c,
            r.inset(4, 0),
            caption,
            st.label,
            if primary { p.on_accent } else { p.accent },
            true,
        )
    }
}

impl Offer {
    fn deciding(&self) -> bool {
        matches!(self.state, State::Picker | State::Review)
    }
    fn clear(&mut self) {
        ShareText::erase(&mut self.text);
        self.offset = 0;
        self.focus = None;
    }
    fn finish(&mut self, state: State) {
        self.clear();
        self.state = state;
    }
    fn draw(&self, c: &mut Canvas<'_>, g: &Layout, tree: &Tree<'_>) -> Result<()> {
        let b = g.panel;
        let st = g.style;
        let p = st.color;
        art::behind(c, g.screen, b, st.corner, st.high_contrast);
        c.rounded(b, st.corner, p.paper);
        let area = |top, h| Rect::new(b.x + 16, b.y + top, b.w - 32, h);
        let (title, caption) = match self.state {
            State::Picker => ("Share with", "From Pocket card"),
            State::Review => ("New note", "From Pocket card"),
            State::Saved(_) => ("Note saved", "On this device"),
            State::Pending(_) => ("Saving", "On this device"),
            State::TextLimit | State::Busy | State::ReadOnly | State::Full => {
                ("Can't share", "Pocket card")
            }
        };
        g.label(c, area(10, 38), title, st.title, p.ink, false)?;
        let row = area(48, 40);
        if matches!(self.state, State::Saved(_) | State::Pending(_)) {
            art::icon(c, App::Notes, Rect::new(row.x, row.y + 4, 32, 32));
        } else {
            appview::icon(c, Item::CardSend, Rect::new(row.x, row.y + 4, 32, 32));
        }
        let byline = Rect {
            x: row.x + 42,
            w: row.w - 42,
            ..row
        };
        g.label(c, byline, caption, st.meta, p.muted, false)?;
        if self.state == State::Review {
            g.label(
                c,
                area(88, 26),
                "Both profiles can read it",
                st.label,
                p.ink,
                false,
            )?;
        }
        let r = g.preview;
        c.rounded(r, st.item_corner, p.rule);
        c.rounded(r.inset(1, 1), st.item_corner - 1, p.pane);
        if self.deciding() {
            let text = self.text.as_ref().ok_or(Error::State)?.as_str();
            let inner = r.inset(12, 10);
            c.clip(inner, |c| {
                for (i, line) in wrapped(text, st.body, inner.w)
                    .skip(g.offset)
                    .take(g.rows)
                    .enumerate()
                {
                    c.text(
                        inner.x,
                        inner.y + st.body.line() * i as i32 + 1,
                        line,
                        st.body,
                        p.ink,
                    );
                }
            });
            let mut meta = Text::<40>::EMPTY;
            let nav = Rect::new(r.x, g.earlier.y, r.w, 44);
            if g.count > g.rows {
                write!(
                    meta,
                    "{} / {}",
                    g.offset / g.rows + 1,
                    g.count.div_ceil(g.rows)
                )
                .map_err(|_| Error::Bounds)?;
                g.label(c, nav.inset(58, 0), meta.as_str(), st.meta, p.muted, true)?;
                if g.offset > 0 {
                    g.button(c, g.earlier, "Prev", Target::Earlier, self.focus)?;
                }
                if g.offset + g.rows < g.count {
                    g.button(c, g.later, "Next", Target::Later, self.focus)?;
                }
            } else {
                if self.state == State::Picker {
                    write!(
                        meta,
                        "{} byte{}",
                        text.len(),
                        if text.len() == 1 { "" } else { "s" }
                    )
                    .map_err(|_| Error::Bounds)?;
                } else {
                    meta.push("Save a separate copy")?;
                }
                g.label(c, nav, meta.as_str(), st.meta, p.muted, true)?;
            }
            g.button(c, g.cancel, "Cancel", Target::Cancel, self.focus)?;
            if self.state == State::Picker {
                let a = g.primary;
                g.button(c, a, "", Target::Next, self.focus)?;
                let off = a.x + (a.w - st.label.measure("Notes") - 40) / 2;
                art::icon(c, App::Notes, Rect::new(off, a.y + 7, 32, 32));
                let label = Rect::new(off + 40, a.y, a.right() - off - 40, a.h);
                g.label(c, label, "Notes", st.label, p.on_accent, false)?;
            } else {
                g.button(c, g.primary, "Save", Target::Next, self.focus)?;
            }
        } else {
            let (first, second) = match self.state {
                State::Saved(id) => (
                    tree.get(id).map_err(|_| Error::State)?.name,
                    "Open it in Files",
                ),
                State::TextLimit => ("Use 1 to 256 bytes", "Edit the saved card"),
                State::Busy => ("Notes has changes", "Save them first"),
                State::ReadOnly => ("Storage is locked", "No note was added"),
                State::Full => ("No room in Notes", "Free some space"),
                State::Pending(_) => ("Saving a copy", "In Notes"),
                _ => return Err(Error::State),
            };
            let (_, y) = r.center();
            let line = |y| Rect::new(r.x + 6, y, r.w - 12, 30);
            g.label(c, line(y - 31), first, st.heading, p.ink, true)?;
            g.label(c, line(y + 1), second, st.meta, p.muted, true)?;
            if !matches!(self.state, State::Pending(_)) {
                g.button(
                    c,
                    g.cancel_all(),
                    "Back to card",
                    Target::Cancel,
                    self.focus,
                )?;
            }
        }
        Ok(())
    }
}

impl<S: Store, C: Channel> Front<'_, '_, S, C> {
    pub(super) fn begin_offer(&mut self, text: Option<ShareText>) -> Result<()> {
        let source = self.active.ok_or(Error::State)?;
        if self.page != Page::Application
            || source.item != Item::CardSend
            || self.offer.is_some()
            || self.unsaved()
            || self.portal.phase() != Phase::Foreground
            || self.portal.selected()? != super::library::review(source)?
        {
            return Err(Error::Integrity);
        }
        let account = self.portal.session().ok_or(Error::Revoked)?;
        if self.portal.act(Action::Stop)? != super::Delivery::Hidden(Phase::Stopped) {
            return Err(Error::State);
        }
        self.entry.clear();
        self.show(Page::Send);
        self.offer = Some(Offer {
            account,
            source,
            stopped: self.portal.command(Action::Stop),
            text,
            state: if text.is_some() {
                State::Picker
            } else {
                State::TextLimit
            },
            offset: 0,
            focus: None,
        });
        self.validate()
    }
    pub(super) fn validate_offer(&self) -> Result<()> {
        let offer = self.offer.as_ref().ok_or(Error::State)?;
        if Some(offer.account) != self.portal.session()
            || Some(offer.source) != self.active
            || offer.stopped != self.portal.command(Action::Stop)
            || self.portal.selected()? != super::library::review(offer.source)?
            || !self.portal.sender_live()
        {
            return Err(Error::Revoked);
        }
        Ok(())
    }
    fn offer_layout(&self) -> Result<Layout> {
        Layout::new(
            self.screen(),
            Style::from(self.workspace.preferences),
            self.offer.as_ref().ok_or(Error::State)?,
        )
    }
    pub(super) fn paint_offer(&self, c: &mut Canvas<'_>) -> Result<()> {
        let g = self.offer_layout()?;
        self.offer
            .as_ref()
            .ok_or(Error::State)?
            .draw(c, &g, self.workspace.docs())
    }
    pub(super) fn reflow_offer(&mut self) {
        if let Some(offer) = self.offer.as_mut() {
            // The previous page count and focus may no longer be valid.
            offer.offset = 0;
            offer.focus = None;
        }
    }
    pub(super) fn tap_offer(&mut self, x: i32, y: i32, now: u64) -> Result<()> {
        let g = self.offer_layout()?;
        let offer = self.offer.as_ref().ok_or(Error::State)?;
        self.choose(g.hit(offer.deciding(), x, y), &g, now)
    }
    pub(super) fn key_offer(&mut self, key: u8, now: u64) -> Result<()> {
        let g = self.offer_layout()?;
        let offer = self.offer.as_mut().ok_or(Error::State)?;
        let target = match key {
            1 if !offer.deciding() => Some(Target::Cancel),
            1 => offer.focus,
            2 => Some(Target::Cancel),
            3 | 4 | 10..=13 => {
                offer.focus = Some(if offer.deciding() {
                    g.cycle(offer.focus, matches!(key, 3 | 11 | 13))
                } else {
                    Target::Cancel
                });
                None
            }
            16 => Some(Target::Earlier),
            17 => Some(Target::Later),
            _ => None,
        };
        self.choose(target, &g, now)
    }
    fn choose(&mut self, target: Option<Target>, g: &Layout, now: u64) -> Result<()> {
        let offer = self.offer.as_mut().ok_or(Error::State)?;
        match target {
            Some(Target::Cancel) if !matches!(offer.state, State::Pending(_)) => {
                self.show(Page::Application);
                self.invoke(Action::Resume(self.orientation()))?;
            }
            Some(Target::Next) if offer.state == State::Picker => {
                offer.state = State::Review;
                offer.focus = None;
                offer.offset = 0;
            }
            Some(Target::Next) if offer.state == State::Review => {
                offer.state = State::Pending(now);
                offer.focus = None;
            }
            Some(Target::Earlier) if offer.deciding() && g.offset > 0 => {
                offer.offset = g.offset.saturating_sub(g.rows);
                offer.focus = None;
            }
            Some(Target::Later) if offer.deciding() && g.offset + g.rows < g.count => {
                offer.offset = g.offset + g.rows;
                offer.focus = None;
            }
            _ => (),
        }
        Ok(())
    }
    pub(super) fn pending_offer(&self) -> bool {
        matches!(
            self.offer.as_ref().map(|o| o.state),
            Some(State::Pending(_))
        )
    }
    /// Consume the decision before calling storage. Failure cannot
    /// re-enter this branch or dispatch anything to the sender.
    pub(super) fn commit_offer(
        &mut self,
        commit: impl FnOnce(&Tree<'_>) -> core::result::Result<(), FileError>,
    ) -> core::result::Result<(), Failure> {
        self.painted = None;
        if let Err(error) = self.validate() {
            self.problem(error);
            return Err(Failure::Busy);
        }
        let Some(offer) = self.offer.as_mut() else {
            return Err(Failure::Busy);
        };
        let State::Pending(now) = offer.state else {
            return Err(Failure::Busy);
        };
        let Some(text) = &offer.text else {
            return Err(Failure::Unsupported);
        };
        let result = self.workspace.store_note_copy(text.as_str(), now);
        offer.finish(State::Busy);
        match result {
            Ok(id) => {
                // No failed handoff is retryable, even if a sink reports
                // a definite error. Preserve the approved in-memory copy
                // and apply the workspace's sticky write quarantine.
                if let Err(error) = self
                    .workspace
                    .save(|docs| commit(docs).map_err(|_| FileError::Uncertain))
                {
                    self.problem(Error::Uncertain);
                    self.show(Page::Native);
                    return Err(error);
                }
                offer.state = State::Saved(id);
            }
            Err(Failure::ReadOnly | Failure::Offline) => offer.state = State::ReadOnly,
            Err(Failure::File(FileError::Full) | Failure::Exhausted) => offer.state = State::Full,
            Err(Failure::Unsupported) => offer.state = State::TextLimit,
            Err(_) => (),
        }
        Ok(())
    }
    /// For synthetic lab digests. No application can read this projection.
    pub(crate) fn approved_document(&self) -> Option<u32> {
        match self.offer.as_ref()?.state {
            State::Saved(id) => Some(id),
            _ => None,
        }
    }
    pub(crate) fn offer_status(&self) -> Result<(u8, u16, u8, &[u8])> {
        self.validate_offer()?;
        let offer = self.offer.as_ref().ok_or(Error::State)?;
        let marker = match offer.state {
            State::Picker => b'[',
            State::Review => b']',
            State::Saved(_) => b'+',
            State::Pending(_) => return Err(Error::State),
            State::Busy => b'~',
            State::ReadOnly => b'#',
            State::Full => b'!',
            State::TextLimit => b'=',
        };
        let value = match offer.state {
            State::Saved(id) => {
                self.workspace
                    .docs()
                    .get(id)
                    .map_err(|_| Error::Integrity)?
                    .data
            }
            _ => offer
                .text
                .as_ref()
                .map_or(&[][..], |text| text.as_str().as_bytes()),
        };
        let focused = offer.focus.map_or(0, |t| t as u8 + 1);
        Ok((marker, offer.offset as u16, focused, value))
    }
}
