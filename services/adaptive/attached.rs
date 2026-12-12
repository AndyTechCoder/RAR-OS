//! Operation 18 can edit an already approved application body. It cannot
//! operate a trusted sheet or follow an invocation across a mode change.
#![forbid(unsafe_code)]
use super::super::{
    appview::checklist::{Control, Focus},
    catalog::Choice,
    services::{
        desktop::{CAPTURE_TICKS, KeyState, shifted, translate},
        display::{self, Contact, Display, KEYBOARD, POINTER, Point},
        report::*,
        workspace::PANEL,
    },
};
use super::{
    Action, Change, Channel, Error, Event, Frame, Front, Hit, Input, Item, Layout, Page, Phase,
    Result, Rights, Stamp, Start, State, Store,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    Checklist(Focus),
    Console,
    Completed,
    Preview,
    Activity(u32),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Target {
    Checklist(Control),
    Entry,
    Send,
    Widget(u32),
}

struct Held {
    target: Target,
    until: u64,
}

// Internal semantic action only. Connector code 18 in a terminal retains
// its EOF meaning, including its required no-op with a pending draft.
pub(super) const DELETE_FORWARD: u8 = 36;

pub struct AppSeat {
    session: u64,
    display: Display,
    stamp: Stamp,
    start: Start,
    choice: Choice,
    field: Field,
    sequence: u64,
    keys: KeyState,
    at: Point,
    left: bool,
    held: Option<Held>,
    cancelled: u32,
    live: bool,
}

impl AppSeat {
    fn field<S: Store, C: Channel>(ui: &mut Front<'_, '_, S, C>) -> Result<Field> {
        if ui.page != Page::Application
            || ui.portal.phase() != Phase::Foreground
            || ui.owner.is_none()
            || ui.notice.is_some()
            || ui.keys.is_some()
            || ui.access() != Rights::VIEW.with(Rights::DOCUMENT)
        {
            return Err(Error::Denied);
        }
        // No permission requester, upgrade, share sender, network client
        // or general shell. Approve these exact signed releases with touch.
        let item = ui.active.ok_or(Error::Closed)?.item;
        let picture = ui.portal.picture()?;
        match item {
            Item::Packing | Item::PackingUpdate if picture.packing().is_some() => {
                Ok(Field::Checklist(ui.pack))
            }
            Item::Packing | Item::PackingUpdate
                if picture.state() == Some(State::Input) && picture.image().is_none() =>
            {
                Ok(Field::Console)
            }
            Item::Packing | Item::PackingUpdate
                if matches!(picture.state(), Some(State::Exit(_))) =>
            {
                Ok(Field::Completed)
            }
            // The checkpoint validator admits exactly four non-interactive
            // nodes and focus zero on the signed v1 saved-card preview.
            Item::Card
                if picture.state().is_none()
                    && picture.controls.focus == 0
                    && picture.controls.nodes().len() == 4 =>
            {
                Ok(Field::Preview)
            }
            Item::Card if picture.state().is_none() => Ok(Field::Activity(picture.controls.focus)),
            _ => Err(Error::Denied),
        }
    }

    pub fn bind<S: Store, C: Channel>(ui: &mut Front<'_, '_, S, C>, now: u64) -> Result<Self> {
        let display = ui.workspace.seat.active();
        if ui.tick(now)?
            || ui.seat_claimed
            || ui.painted != Some(ui.stamp())
            || ui.workspace.seat.inputs() != (KEYBOARD | POINTER)
            || display.id == PANEL.id
            || ui.workspace.cursor.is_some()
            || ui.exhausted()
        {
            return Err(Error::Stale);
        }
        let field = Self::field(ui)?;
        if field == Field::Completed {
            return Err(Error::Closed);
        }
        ui.seat_claimed = true;
        Ok(Self {
            session: ui.workspace.continuity().session,
            stamp: ui.stamp(),
            start: ui.active.ok_or(Error::Closed)?,
            choice: ui.portal.selected()?,
            sequence: ui.sequence,
            display,
            field,
            keys: KeyState::default(),
            at: Point {
                x: display.width / 2,
                y: display.height / 2,
            },
            left: false,
            held: None,
            cancelled: 0,
            live: true,
        })
    }
    fn cancel(&mut self) {
        if self.held.take().is_some() {
            self.cancelled = self.cancelled.saturating_add(1);
        }
    }
    pub fn cancellations(&self) -> u32 {
        self.cancelled
    }
    fn owns<S: Store, C: Channel>(&self, ui: &Front<'_, '_, S, C>) -> bool {
        self.live
            && self.session == ui.workspace.continuity().session
            && self.stamp.owner == ui.portal.session()
            && self.stamp.display == ui.workspace.seat.epoch()
            && self.display == ui.workspace.seat.active()
            && ui.workspace.seat.inputs() == (KEYBOARD | POINTER)
            && self.stamp.invocation == ui.stamp().invocation
            && ui.active == Some(self.start)
            && ui.portal.selected() == Ok(self.choice)
    }
    pub fn retire<S: Store, C: Channel>(&mut self, ui: &mut Front<'_, '_, S, C>) {
        if self.owns(ui) && self.sequence == ui.sequence {
            ui.workspace.cursor = None;
        }
        self.cancel();
        self.keys = KeyState::default();
        self.left = false;
        self.at = Point { x: 0, y: 0 };
        self.live = false;
    }
    /// Called even when the hardware queue is empty. Never handle a report
    /// against a hidden, superseded, expired or unpainted presentation.
    pub fn tick<S: Store, C: Channel>(
        &mut self,
        ui: &mut Front<'_, '_, S, C>,
        now: u64,
    ) -> Result<()> {
        if !self.owns(ui)
            || self.sequence != ui.sequence
            || ui.painted != Some(self.stamp)
            || ui.stamp() != self.stamp
            || ui.tick(now) != Ok(false)
            || Self::field(ui) != Ok(self.field)
        {
            self.retire(ui);
            return Err(Error::Stale);
        }
        if self.held.as_ref().is_some_and(|held| now >= held.until) {
            self.cancel();
        }
        Ok(())
    }
    fn target<S: Store, C: Channel>(&self, ui: &mut Front<'_, '_, S, C>) -> Result<Option<Target>> {
        let mut seat = ui.workspace.seat;
        let logical = seat
            .contact(Contact {
                display: self.display.id,
                epoch: self.stamp.display,
                device: POINTER,
                slot: 0,
                phase: display::Phase::Move,
                position: self.at,
            })
            .map_err(|_| Error::Stale)?
            .ok_or(Error::Stale)?;
        let (x, y) = (i32::from(logical.x), i32::from(logical.y));
        let w = ui.window()?;
        if w.hit(x, y) != Some(Hit::Body) {
            return Ok(None);
        }
        Ok(match self.field {
            Field::Checklist(focus) => focus.hit(w, x, y).map(Target::Checklist),
            Field::Console if w.send().contains(x, y) => Some(Target::Send),
            Field::Console if w.field().contains(x, y) => Some(Target::Entry),
            Field::Console | Field::Completed | Field::Preview => None,
            Field::Activity(_) => {
                let picture = ui.portal.picture()?;
                let controls = Layout::new(w, &picture.controls, ui.scroll, false)?;
                match controls.hit(x, y) {
                    Some(Hit::Control(c)) => match c.action {
                        Action::Event(Input::Focus(id) | Input::Activate(id)) => {
                            Some(Target::Widget(id))
                        }
                        _ => None,
                    },
                    _ => None,
                }
            }
        })
    }
    fn pointer<S: Store, C: Channel>(
        &mut self,
        ui: &mut Front<'_, '_, S, C>,
        dx: i16,
        dy: i16,
        left: bool,
        now: u64,
    ) -> Result<Option<Event<'static>>> {
        let at = self.at;
        translate(&mut self.at, self.display, dx, dy);
        let was = core::mem::replace(&mut self.left, left);
        let Point { x, y } = self.at;
        if was || left {
            let target = self.target(ui)?;
            if self.held.as_ref().is_some_and(|h| Some(h.target) != target) {
                self.cancel();
            }
            if !was && left {
                self.held = target.map(|target| Held {
                    target,
                    until: now.saturating_add(CAPTURE_TICKS),
                });
            } else if was && !left && self.held.take().is_some() {
                return Ok(Some(Event::Click(x, y)));
            }
        }
        Ok((self.at != at).then_some(Event::Pointer(x, y)))
    }
    fn key(&self, code: u8, shift: bool, ctrl: bool, empty: bool) -> Option<u8> {
        if ctrl {
            return match (code, shift) {
                (b'a', false) => Some(27),
                (b'x', false) => Some(28),
                (b'c', false) => Some(29),
                (b'v', false) => Some(30),
                (LEFT, false) => Some(14),
                (RIGHT, false) => Some(15),
                (LEFT, true) => Some(25),
                (RIGHT, true) => Some(26),
                _ => None,
            };
        }
        match code {
            ENTER => Some(1),
            TAB => Some(if shift { 4 } else { 3 }),
            BACKSPACE => Some(5),
            DELETE if self.field != Field::Console => Some(18),
            DELETE if !empty => Some(DELETE_FORWARD),
            LEFT => Some(if shift { 21 } else { 10 }),
            RIGHT => Some(if shift { 22 } else { 11 }),
            UP => Some(if self.field == Field::Console { 16 } else { 12 }),
            DOWN => Some(if self.field == Field::Console { 17 } else { 13 }),
            _ => None,
        }
    }
    fn dispatch<S: Store, C: Channel>(
        &mut self,
        ui: &mut Front<'_, '_, S, C>,
        word: u64,
        now: u64,
    ) -> Result<Option<Change>> {
        self.tick(ui, now)?;
        let text;
        let report = Report::parse(word).ok_or(Error::Format)?;
        if self.field == Field::Completed {
            return Ok(None);
        }
        let event = match report {
            Report::Key { code, down } => {
                if down {
                    self.cancel();
                }
                let Some((shift, ctrl)) = self.keys.press(code, down) else {
                    return Ok(None);
                };
                if self.field == Field::Preview {
                    if code != ESC || ctrl || shift {
                        return Ok(None);
                    }
                    // Back is only the app callback on this saved preview.
                    Event::Key(2)
                } else if let Some(k) = self.key(code, shift, ctrl, ui.draft.is_empty()) {
                    Event::Key(k)
                } else if !ctrl && (32..=126).contains(&code) {
                    text = [if shift { shifted(code) } else { code }];
                    Event::Text(
                        KEYBOARD,
                        core::str::from_utf8(&text).map_err(|_| Error::Format)?,
                    )
                } else {
                    return Ok(None);
                }
            }
            Report::Pointer { dx, dy, left } => {
                let Some(event) = self.pointer(ui, dx, dy, left, now)? else {
                    return Ok(None);
                };
                event
            }
        };
        let result = ui.event(
            Frame {
                epoch: self.sequence,
                event,
            },
            now,
        )?;
        if result != Change::View || !self.owns(ui) {
            return Err(Error::Stale);
        }
        let field = Self::field(ui)?;
        if field != self.field {
            self.cancel();
            self.keys.fence();
        }
        self.field = field;
        self.stamp = ui.stamp();
        self.sequence = ui.sequence;
        Ok(Some(result))
    }
    pub fn submit<S: Store, C: Channel>(
        &mut self,
        ui: &mut Front<'_, '_, S, C>,
        word: u64,
        now: u64,
    ) -> Result<Option<Change>> {
        let result = self.dispatch(ui, word, now);
        if result.is_err() {
            self.retire(ui);
        }
        result
    }
}
