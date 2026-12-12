//! A trusted, one-document pairing review. The presenter has read-only
//! access to a projection. No label, destination or action comes from a peer.
#![forbid(unsafe_code)]
use super::{
    connector::{Event, Frame},
    display::{Change, Display, KEYBOARD, POINTER, Seat, TOUCH},
    sha256::sha256,
    ui::{Preferences, Rect},
    workspace::{EXTERNAL, PANEL},
};

const MAX: usize = 16 * 1024;

/// One note, never a path or a launch command. Repeat at the receiver.
pub fn valid_note(data: &[u8]) -> bool {
    (1..=MAX).contains(&data.len()) && core::str::from_utf8(data).is_ok_and(|s| {
        !s.chars().any(|c| c.is_control() && c!='\n'
            || matches!(c,'\u{061c}'|'\u{200e}'|'\u{200f}'|'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
    })
}

const INPUTS: u8 = 24;
const REVIEW_TICKS: u64 = 600;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    Clock,
    Malformed,
    Order,
    Denied,
    Binding,
}
type Result<T> = core::result::Result<T, Error>;

pub(super) struct CopyOf {
    size: u32,
    digest: [u8; 32],
}
impl CopyOf {
    pub(super) fn new(size: u32, digest: [u8; 32]) -> Result<Self> {
        if !(1..=MAX).contains(&(size as usize)) {
            return Err(Error::Malformed);
        }
        Ok(Self { size, digest })
    }
    pub(super) fn matches(&self, value: &[u8]) -> bool {
        if self.size as usize != value.len() {
            return false;
        }
        let Ok(actual) = sha256(value) else {
            return false;
        };
        actual
            .iter()
            .zip(&self.digest)
            .fold(0u8, |v, (a, b)| v | (a ^ b))
            == 0
    }
}
impl Drop for CopyOf {
    fn drop(&mut self) {
        self.digest.fill(0);
        core::hint::black_box(&self.digest);
    }
}

enum State {
    Outbound(CopyOf),
    Listen,
    Requested(Option<CopyOf>),
    Connected,
    Proposal(CopyOf),
    Approved(CopyOf),
    Writing,
    Stored,
    Cancelled,
    Offline,
    Closed,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Page {
    Share(u32),
    Current(u32),
    Listen,
    Review(u32),
    Connecting,
    Sending,
    Receiving,
    Waiting,
    Offline,
    Declined,
    Stopped,
    CheckPeer,
    CheckJournal,
    SavedHere,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Feedback {
    Stale,
    Draw,
    Answer(bool),
}

/// Semantic state with no authority, peer-provided content, or digest.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Scene {
    pub display: Display,
    pub page: Page,
    pub prefs: Preferences,
    pub primary: bool,
    pub pointer: Option<(i32, i32)>,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Layout {
    pub screen: Rect,
    pub panel: Rect,
    pub negative: Rect,
    pub positive: Rect,
}
impl Scene {
    pub fn layout(self) -> Option<Layout> {
        let screen = super::scanout::Grid::new(self.display)?.logical;
        if screen.w < 256 || screen.h < 384 {
            return None;
        }
        let w = (screen.w - 20).min(390);
        let h = (screen.h - 16).min(388);
        let panel = Rect::new((screen.w - w) / 2, (screen.h - h) / 2, w, h);
        let width = (w - 36) / 2;
        let negative = Rect::new(panel.x + 14, panel.bottom() - 62, width, 46);
        let positive = Rect::new(panel.right() - 14 - width, negative.y, width, 46);
        Some(Layout {
            screen,
            panel,
            negative,
            positive,
        })
    }
    pub fn actions(self) -> Option<(&'static str, &'static str)> {
        Some(match self.page {
            Page::Share(_) | Page::Current(_) => ("Cancel", "Share"),
            Page::Listen => ("Cancel", "Connect"),
            Page::Review(_) => ("Decline", "Save"),
            _ => return None,
        })
    }
}

/// Each instance has one private shell owner and no copying, restoring or
/// external deserialization operation. Display and prompt changes share
/// one increasing input sequence. Per-review deadlines never extend it.
pub struct Review {
    state: State,
    seat: Seat,
    view: Scene,
    sequence: u64,
    remaining: u8,
    last: u64,
    until: u64,
    lease: u64,
    sender: bool,
}
impl Review {
    pub fn new(prefs: Preferences, source: Option<&[u8]>, now: u64) -> Result<Self> {
        let (state, page) = if let Some(data) = source {
            if !valid_note(data) {
                return Err(Error::Malformed);
            }
            let size = data.len() as u32;
            let digest = sha256(data).map_err(|_| Error::Binding)?;
            (
                State::Outbound(CopyOf::new(size, digest)?),
                Page::Share(size),
            )
        } else {
            (State::Listen, Page::Listen)
        };
        Ok(Self {
            state,
            seat: Seat::new(PANEL, TOUCH).map_err(|_| Error::Malformed)?,
            view: Scene {
                display: PANEL,
                page,
                prefs,
                primary: false,
                pointer: None,
            },
            sequence: 1,
            remaining: INPUTS,
            last: now,
            until: now.checked_add(REVIEW_TICKS).ok_or(Error::Clock)?,
            lease: 0,
            sender: source.is_some(),
        })
    }
    /// Transition from the actual Notes seat. No captured gesture or
    /// previous seat generation can choose the positive action.
    pub(super) fn from_notes(
        prefs: Preferences,
        source: &[u8],
        mut seat: Seat,
        now: u64,
    ) -> Result<Self> {
        let mut review = Self::new(prefs, Some(source), now)?;
        seat.cancel_contacts();
        review.sequence = seat
            .epoch()
            .checked_add(1)
            .filter(|&n| n <= super::connector::GENERATION_MAX - u64::from(INPUTS))
            .ok_or(Error::Clock)?;
        review.view.display = seat.active();
        review.view.page = Page::Current(source.len() as u32);
        review.view.layout().ok_or(Error::Malformed)?;
        review.seat = seat;
        Ok(review)
    }
    pub fn scene(&self) -> Scene {
        self.view
    }
    pub fn epoch(&self) -> u64 {
        self.sequence
    }
    pub fn deadline(&self) -> u64 {
        self.until
    }
    fn stop<T>(&mut self, e: Error) -> Result<T> {
        self.state = State::Closed;
        self.set_page(Page::Stopped);
        Err(e)
    }
    fn check(&mut self, now: u64) -> Result<()> {
        if now < self.last || now >= self.until {
            return self.stop(Error::Clock);
        }
        self.last = now;
        Ok(())
    }
    fn set_page(&mut self, p: Page) {
        self.view.page = p;
        self.view.pointer = None;
        self.view.primary = false;
    }
    pub fn frame(&mut self, input: Frame<'_>, now: u64) -> Result<Feedback> {
        self.check(now)?;
        if self.view.actions().is_none() {
            return self.stop(Error::Order);
        }
        if self.remaining == 0 {
            return self.stop(Error::Denied);
        }
        self.remaining -= 1;
        if input.epoch < self.sequence {
            return Ok(Feedback::Stale);
        }
        if input.epoch != self.sequence {
            return self.stop(Error::Malformed);
        }
        self.sequence += 1;
        let display = self.seat.active();
        let change = match input.event {
            Event::Change(Change::Dock(d, m)) if d == EXTERNAL && m == POINTER | KEYBOARD => {
                Some(Change::Dock(d, m))
            }
            Event::Change(Change::Undock(id, TOUCH)) if id == EXTERNAL.id => {
                Some(Change::Undock(id, TOUCH))
            }
            Event::Scale(v @ (100 | 110 | 125)) => Some(Change::Mode(Display {
                scale: v,
                ..display
            })),
            _ => None,
        };
        if let Some(new) = change {
            if self.seat.change(self.seat.epoch(), new).is_err() {
                return self.stop(Error::Malformed);
            }
            self.view.display = self.seat.active();
            self.view.pointer = None;
            self.view.primary = false;
            return Ok(Feedback::Draw);
        }
        let mask = self.seat.inputs();
        let to_logical = |x: u16| i32::from(x) * 100 / i32::from(display.scale);
        let clicked = match input.event {
            Event::Key(1) if mask & KEYBOARD != 0 => Some(self.view.primary),
            Event::Key(2) if mask & KEYBOARD != 0 => Some(false),
            Event::Key(3 | 4) if mask & KEYBOARD != 0 => {
                self.view.primary = !self.view.primary;
                self.view.pointer = None;
                return Ok(Feedback::Draw);
            }
            Event::Stop => Some(false),
            Event::Pointer(x, y)
                if mask & POINTER != 0 && x < display.width && y < display.height =>
            {
                self.view.pointer = Some((to_logical(x), to_logical(y)));
                return Ok(Feedback::Draw);
            }
            Event::Touch(x, y) | Event::Click(x, y)
                if x < display.width
                    && y < display.height
                    && (matches!(input.event, Event::Touch(..)) && mask & TOUCH != 0
                        || matches!(input.event, Event::Click(..)) && mask & POINTER != 0) =>
            {
                let Some(g) = self.view.layout() else {
                    return self.stop(Error::Malformed);
                };
                let (x, y) = (to_logical(x), to_logical(y));
                if g.negative.contains(x, y) {
                    Some(false)
                } else if g.positive.contains(x, y) {
                    Some(true)
                } else {
                    None
                }
            }
            _ => return self.stop(Error::Malformed),
        };
        let Some(yes) = clicked else {
            return Ok(Feedback::Draw);
        };
        let (next, page) = match (core::mem::replace(&mut self.state, State::Closed), yes) {
            (State::Listen, true) => (State::Requested(None), Page::Connecting),
            (State::Outbound(data), true) => (State::Requested(Some(data)), Page::Connecting),
            (State::Listen | State::Outbound(_), false) => (State::Offline, Page::Offline),
            (State::Proposal(data), true) => (State::Approved(data), Page::Receiving),
            (State::Proposal(_), false) => (State::Cancelled, Page::Waiting),
            _ => return self.stop(Error::Order),
        };
        if matches!(next, State::Approved(_)) {
            // A positive prompt is short lived even on a long-lived
            // kernel lease. The service has its own shorter write window.
            self.until = self.lease.min(now.saturating_add(1700));
        }
        self.state = next;
        self.set_page(page);
        Ok(Feedback::Answer(yes))
    }

    /// Check the immutable snapshot once more just before publishing it.
    /// The caller opens the adapter only if this consumes the local answer.
    pub fn activate(&mut self, snapshot: Option<&[u8]>, now: u64) -> Result<u64> {
        self.check(now)?;
        match (&self.state, snapshot) {
            (State::Requested(None), None) if !self.sender => {}
            (State::Requested(Some(copy)), Some(data)) if self.sender && copy.matches(data) => {}
            _ => return self.stop(Error::Binding),
        }
        let Some(end) = now.checked_add(6000) else {
            return self.stop(Error::Clock);
        };
        self.state = State::Connected;
        self.until = end;
        self.lease = end;
        Ok(end)
    }
    pub fn offer(&mut self, n: u32, digest: [u8; 32], until: u64, now: u64) -> Result<()> {
        self.check(now)?;
        if !matches!(self.state, State::Connected) || self.sender {
            return self.stop(Error::Order);
        }
        let Ok(document) = CopyOf::new(n, digest) else {
            return self.stop(Error::Malformed);
        };
        if until > self.until || until <= now {
            return self.stop(Error::Clock);
        }
        self.state = State::Proposal(document);
        self.set_page(Page::Review(n));
        self.sequence += 1;
        self.until = until.min(now.saturating_add(REVIEW_TICKS));
        Ok(())
    }
    pub fn start_copy(&mut self, document: &[u8], cutoff: u64, now: u64) -> Result<()> {
        if self.sender || !matches!(&self.state,State::Approved(p) if p.matches(document)) {
            return self.stop(Error::Binding);
        }
        self.check(now)?;
        if !valid_note(document) {
            return self.stop(Error::Malformed);
        }
        if cutoff > self.lease || cutoff <= now {
            return self.stop(Error::Clock);
        }
        self.until = self.until.min(cutoff);
        self.state = State::Writing;
        Ok(())
    }
    pub fn committed(&mut self, now: u64) -> Result<()> {
        if !matches!(self.state, State::Writing) {
            return self.stop(Error::Order);
        }
        self.check(now)?;
        self.state = State::Stored;
        Ok(())
    }
    pub fn cancellation(&mut self) -> Result<()> {
        if !matches!(self.state, State::Cancelled)
            && !(self.sender && matches!(self.state, State::Connected))
        {
            return self.stop(Error::Order);
        }
        self.state = State::Closed;
        self.set_page(Page::Declined);
        Ok(())
    }
    pub fn complete(&mut self) -> Result<()> {
        if !(self.sender && matches!(self.state, State::Connected)
            || !self.sender && matches!(self.state, State::Stored))
        {
            return self.stop(Error::Order);
        }
        self.state = State::Closed;
        self.set_page(Page::Waiting);
        Ok(())
    }
    /// A cancelled local question never opened an adapter. During the
    /// second question the body is still withheld. Only a possible write
    /// or an already released sender may have a delivery to check.
    pub fn interrupted(&mut self, active: bool, possible: bool) {
        if !active {
            self.state = State::Closed;
            self.set_page(Page::Offline);
        } else {
            self.failed(possible);
        }
    }
    pub fn failed(&mut self, uncertain: bool) {
        let page = if self.sender && uncertain {
            Page::CheckPeer
        } else if matches!(self.state, State::Stored) {
            Page::SavedHere
        } else if matches!(self.state, State::Writing) || uncertain {
            Page::CheckJournal
        } else {
            Page::Stopped
        };
        self.state = State::Closed;
        self.set_page(page);
    }
}
