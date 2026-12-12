//! A local, invocation-scoped cursor, copy and drag. An edited activity
//! value still goes through the normal foreground Replace command.
#![forbid(unsafe_code)]
use super::super::surface::{Selection, Span};
use super::{
    Action, Channel, Contact, Error, Event, Front, Input, Layout, Page, Phase, Recipient, Result,
    Role, State, Store, Text, display, legible,
};

#[derive(Clone, Copy)]
enum Mode {
    Select {
        field: u32,
        anchor: usize,
    },
    Scroll {
        y: i32,
        from: i32,
        max: i32,
        tail: bool,
    },
}
#[derive(Clone, Copy)]
struct Capture {
    owner: (u8, u8),
    mode: Mode,
}

pub(super) struct Entry {
    pub(super) selection: Option<Selection>,
    copied: Text<512>,
    held: Option<Capture>,
}
impl Entry {
    pub(super) const EMPTY: Self = Self {
        selection: None,
        copied: Text::EMPTY,
        held: None,
    };
    pub(super) fn clear(&mut self) {
        self.selection = None;
        self.held = None;
        self.copied.clear();
        core::hint::black_box(self);
    }
}
impl Drop for Entry {
    fn drop(&mut self) {
        self.clear();
    }
}
impl Recipient {
    fn number(self) -> u32 {
        match self {
            Self::Field(id) => id,
            Self::Line => 0,
        }
    }
}

#[derive(Clone, Copy)]
enum Edit<'a> {
    Insert(&'a str),
    Key(u8),
}

impl<S: Store, C: Channel> Front<'_, '_, S, C> {
    pub(super) fn text(&mut self, data: Option<&str>) -> Result<()> {
        self.edit_inline(data.map_or(Edit::Key(5), Edit::Insert))
    }
    pub(super) fn edit_key(&mut self, key: u8) -> Result<()> {
        self.edit_inline(Edit::Key(key))
    }
    fn current(&mut self) -> Result<Option<(Recipient, Text<512>)>> {
        if self.page != Page::Application
            || self.portal.phase() != Phase::Foreground
            || self.notice.is_some()
        {
            return Ok(None);
        }
        let picture = self.portal.picture()?;
        Ok(match picture.state() {
            _ if picture.packing().is_some() && !self.pack.field() => None,
            Some(State::Input) if picture.image().is_none() => Some((Recipient::Line, self.draft)),
            None => {
                let Some(n) = picture
                    .controls
                    .focused()
                    .filter(|n| n.role == Role::Edit && picture.controls.available(n.id))
                else {
                    return Ok(None);
                };
                Some((Recipient::Field(n.id), Text::new(n.text.as_str())?))
            }
            _ => None,
        })
    }
    fn set_span(&mut self, field: u32, span: Span) {
        let next = Some(Selection { field, span });
        if self.entry.selection != next {
            self.entry.selection = next;
            self.edited = true;
        }
    }
    fn edit_inline(&mut self, edit: Edit<'_>) -> Result<()> {
        if self.portal.phase() != Phase::Foreground {
            return Ok(());
        }
        if let Edit::Insert(s) = edit
            && self.portal.picture()?.image().is_some()
            && self.portal.waiting_for_line()
        {
            return self.invoke(Action::Keys(Text::new(s)?));
        }
        let Some((who, source)) = self.current()? else {
            return Ok(());
        };
        let text = source.as_str();
        let field = who.number();
        let span = Selection::resolve(self.entry.selection, field, text);
        let mut range = span.range();
        let insertion = match edit {
            Edit::Insert(s) => s,
            Edit::Key(key @ (10 | 11 | 14 | 15 | 21 | 22 | 25 | 26 | 27)) => {
                self.set_span(field, span.advance(text, key));
                self.reveal = true;
                return Ok(());
            }
            Edit::Key(key @ (5 | 18)) => {
                range = span.deletion(text, key == 5);
                ""
            }
            Edit::Key(key @ (28 | 29)) => {
                if range.is_empty() {
                    return Ok(());
                }
                self.entry.copied.clear();
                self.entry.copied.push(&text[range.clone()])?;
                if key == 29 {
                    return Ok(());
                }
                ""
            }
            Edit::Key(30) if !self.entry.copied.is_empty() => self.entry.copied.as_str(),
            _ => return Ok(()),
        };
        let limit = if self.pack.field() {
            32usize
        } else if who == Recipient::Line {
            511
        } else {
            384
        };
        if !legible(insertion)
            || insertion.len() > limit.saturating_sub(text.len() - range.len())
            || insertion.is_empty() && range.is_empty()
        {
            return Ok(());
        }
        let mut next = Text::<512>::new(&text[..range.start])?;
        next.push(insertion)?;
        let pos = next.len();
        next.push(&text[range.end..])?;
        self.set_span(field, Span::at(pos).normalize(next.as_str()));
        match who {
            Recipient::Line => {
                self.draft = next;
                self.edited = true;
                Ok(())
            }
            Recipient::Field(id) => {
                self.invoke(Action::Event(Input::Replace(id, Text::new(next.as_str())?)))
            }
        }
    }
    // Capture the pixel-to-byte mapping *before* a Focus event can
    // change the visible prefix or scroll the caret into view.
    pub(super) fn hit_caret(
        &mut self,
        who: Recipient,
        x: i32,
    ) -> Result<Option<(usize, Text<512>)>> {
        let w = self.window()?;
        match who {
            Recipient::Line => {
                let line = w.line(self.draft.as_str());
                Ok(Some((line.hit(self.draft.as_str(), x), self.draft)))
            }
            Recipient::Field(id) => {
                let picture = self.portal.picture()?;
                let layout = Layout::new(w, &picture.controls, self.scroll, false)?;
                let Some(cell) = layout.find(id) else {
                    return Ok(None);
                };
                let node = layout.node(cell);
                let text = node.text.as_str();
                let at = if id == picture.controls.focus {
                    cell.line(self.entry.selection, node).hit(text, x)
                } else {
                    cell.face.hit(text, x.saturating_sub(cell.area.x + 12))
                };
                Ok(Some((at, Text::new(text)?)))
            }
        }
    }
    pub(super) fn position_caret(
        &mut self,
        who: Recipient,
        at: usize,
        text: Text<512>,
    ) -> Result<()> {
        if self.current()? == Some((who, text)) {
            self.set_span(who.number(), Span::at(at));
        }
        Ok(())
    }
    pub(super) fn end_drag(&mut self) {
        if self.entry.held.take().is_some() {
            self.workspace.seat.cancel_contacts();
        }
    }
    fn drag_start(&mut self, x: i32, y: i32) -> Result<Option<Mode>> {
        let w = self.window()?;
        if !w.viewport.contains(x, y) {
            return Ok(None);
        }
        let picture = self.portal.picture()?;
        match picture.state() {
            Some(State::Input)
                if picture.image().is_none()
                    && (picture.packing().is_none() || self.pack.field())
                    && w.field().contains(x, y)
                    && !w.send().contains(x, y) =>
            {
                let line = w.line(self.draft.as_str());
                Ok(Some(Mode::Select {
                    field: 0,
                    anchor: line.hit(self.draft.as_str(), x),
                }))
            }
            None => {
                let layout = Layout::new(w, &picture.controls, self.scroll, false)?;
                if let Some(cell) = layout.find(picture.controls.focus)
                    && cell.available
                    && cell.area.contains(x, y)
                {
                    let node = layout.node(cell);
                    if node.role == Role::Edit {
                        let line = cell.line(self.entry.selection, node);
                        return Ok(Some(Mode::Select {
                            field: node.id,
                            anchor: line.hit(node.text.as_str(), x),
                        }));
                    }
                }
                Ok((layout.max_scroll > 0).then_some(Mode::Scroll {
                    y,
                    from: layout.scroll,
                    max: layout.max_scroll,
                    tail: false,
                }))
            }
            Some(state)
                if picture.image().is_none()
                    && picture.packing().is_none()
                    && (state != State::Input || y < w.field().y) =>
            {
                let max =
                    super::appview::console_limit(w, state, picture.stdout(), picture.stderr());
                Ok((max > 0).then_some(Mode::Scroll {
                    y,
                    from: self.scroll.min(max),
                    max,
                    tail: true,
                }))
            }
            _ => Ok(None),
        }
    }
    // Raw contacts never activate a control or cross an action sheet.
    // Restrict to one device and one captured field or viewport at a time.
    pub(super) fn drag(&mut self, event: Event<'_>) -> Result<bool> {
        use display::Phase::*;
        let Event::Contact {
            device,
            slot,
            phase,
            position,
        } = event
        else {
            return Err(Error::State);
        };
        if self.page != Page::Application
            || self.notice.is_some()
            || self.portal.phase() != Phase::Foreground
        {
            self.end_drag();
            return Ok(false);
        }
        let owner = (device, slot);
        if self.entry.held.is_some_and(|h| h.owner != owner)
            || (phase != Down && self.entry.held.is_none())
        {
            self.end_drag();
            return Ok(false);
        }
        let seat = &mut self.workspace.seat;
        let Ok(Some(point)) = seat.contact(Contact {
            display: seat.active().id,
            epoch: seat.epoch(),
            device,
            slot,
            phase,
            position,
        }) else {
            seat.cancel_contacts();
            self.entry.held = None;
            return Ok(false);
        };
        let (x, y) = (i32::from(point.x), i32::from(point.y));
        if phase == Down {
            let Some(mode) = self.drag_start(x, y)? else {
                self.workspace.seat.cancel_contacts();
                return Ok(false);
            };
            self.entry.held = Some(Capture { owner, mode });
        }
        let capture = self.entry.held.ok_or(Error::State)?;
        if phase == Up {
            self.entry.held = None;
        }
        match capture.mode {
            Mode::Select { field, anchor } => {
                let Some(who) = self.recipient()? else {
                    self.end_drag();
                    return Ok(false);
                };
                if who.number() != field {
                    self.end_drag();
                    return Ok(false);
                }
                let Some((caret, current)) = self.hit_caret(who, x)? else {
                    self.end_drag();
                    return Ok(false);
                };
                self.set_span(field, Span { anchor, caret }.normalize(current.as_str()));
            }
            Mode::Scroll {
                y: start,
                from,
                max,
                tail,
            } => {
                self.reveal = false;
                let delta = if tail { y - start } else { start - y };
                self.scroll = (from + delta).clamp(0, max);
            }
        }
        self.workspace.cursor = (device == display::POINTER).then_some(point);
        Ok(true)
    }
}
