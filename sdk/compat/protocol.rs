//! Bounded private encoding for the optional service. Neither endpoint
//! may dispatch until the complete, privately copied message has decoded.
#![forbid(unsafe_code)]
use super::{
    bridge::{Fix, Opening, Preference, Release, Route, Unsupported},
    storage::Files,
    types::{Cpu, Error, Origin, Result, Rights, Text},
    view::{
        Answer, Extent, Input, LocationList, Node, Orientation, Phase, Question, Role, ShareText,
        Surface, Timeline,
    },
};

pub const HEADER: usize = 21;
pub const LIMIT: usize = 65536;
pub const SCREEN_BYTES: usize = 128 * 80 * 4;
const MAGIC: &[u8; 8] = b"RARIPC00";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Item {
    Trail,
    Update,
    Pages,
    Card,
    Journal,
    Family,
    Coast,
    Fault,
    Spin,
    Divide,
    Denied,
    Corrupt,
    Unsupported,
    Sum,
    SumUpdate,
    Waypoints,
    WayUpdate,
    WayProgress,
    Postcard,
    PostPreview,
    CardSend,
    Lookout,
    Packing,
    PackingUpdate,
}
impl Item {
    pub const fn upgrade(self) -> Option<Self> {
        match self {
            Self::Trail => Some(Self::Update),
            Self::Sum => Some(Self::SumUpdate),
            Self::Packing => Some(Self::PackingUpdate),
            Self::Waypoints => Some(Self::WayUpdate),
            Self::WayUpdate => Some(Self::WayProgress),
            Self::Postcard => Some(Self::PostPreview),
            Self::Card => Some(Self::CardSend),
            _ => None,
        }
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Start {
    pub item: Item,
    pub cpu: Cpu,
    pub preference: Preference,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Action {
    Event(Input),
    Keys(Text<512>),
    Eof,
    Resize(Orientation),
    Pause,
    Stop,
    Resume(Orientation),
    Finish,
    Quiesce,
    Drain,
    Answer(Question, Answer, Orientation),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Command {
    pub invocation: u64,
    pub epoch: u64,
    pub action: Action,
}
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Stats {
    pub instructions: u64,
    pub native: u64,
    pub calls: u64,
    pub translated: u32,
    pub peak: u32,
    pub revision: u64,
    pub timeline: Option<Timeline>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Input,
    Output,
    Exit(u8),
    Signal(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Console<'a> {
    pub invocation: u64,
    pub epoch: u64,
    pub state: State,
    pub stdout: &'a [u8],
    pub stderr: &'a [u8],
    pub screen: Option<&'a [u8]>,
    pub frame: u64,
}
impl Console<'_> {
    fn validate(&self) -> Result<()> {
        ensure(
            self.invocation != 0
                && self.epoch != 0
                && self.stdout.len() <= 2048
                && self.stderr.len() <= 1024
                && (self.frame == 0) == self.screen.is_none()
                && self.screen.is_none_or(|data| data.len() == SCREEN_BYTES),
        )
    }
}
pub enum Message<'a> {
    Start(Orientation, Start),
    Command(Command),
    Isolation,
    Shutdown,
    ShutdownReady,
    ShutdownRelease,
    Open(Release, Route),
    Check(u64, Rights),
    Commit(u64, u64, Files),
    Position(u64, bool),
    Notify(u64, u32, Text<64>, Text<192>),
    Close(u64),
    Lease(Opening),
    Ok,
    Receipt(u64),
    Location(Fix),
    Rejected(Error),
    View(Surface, Stats, Option<ShareText>),
    Terminal(Console<'a>, Stats),
    Hidden(u64, u64, Phase),
    Prompt(u64, u64, Question),
    Done(Option<Error>),
}

pub trait Channel {
    /// Independent process liveness is required for foreground pictures,
    /// pending permissions and handoffs while the activity is stopped.
    fn peer_alive(&self) -> bool {
        false
    }
    fn send(&mut self, message: &Message<'_>) -> Result<()>;
    fn receive(&mut self) -> Result<Message<'_>>;
    /// Release any private storage backing the last received message.
    fn forget(&mut self) {}
}

const ITEMS: &[Item] = &[
    Item::Trail,
    Item::Update,
    Item::Pages,
    Item::Card,
    Item::Journal,
    Item::Family,
    Item::Coast,
    Item::Fault,
    Item::Spin,
    Item::Divide,
    Item::Denied,
    Item::Corrupt,
    Item::Unsupported,
    Item::Sum,
    Item::SumUpdate,
    Item::Waypoints,
    Item::WayUpdate,
    Item::WayProgress,
    Item::Postcard,
    Item::PostPreview,
    Item::CardSend,
    Item::Lookout,
    Item::Packing,
    Item::PackingUpdate,
];
const LISTS: &[LocationList] = &[
    LocationList::Coarse,
    LocationList::CoarseFine,
    LocationList::FineCoarse,
];
const DECISIONS: &[Answer] = &[
    Answer::Cancel,
    Answer::Deny,
    Answer::Approximate,
    Answer::Precise,
];
const ORIENTATIONS: &[Orientation] = &[Orientation::Portrait, Orientation::Landscape];
const ROUTES: &[Route] = &[
    Route::Adapted,
    Route::Direct,
    Route::Fallback(Unsupported::DeviceControl),
    Route::Fallback(Unsupported::ProgressIndicator),
];
const PREFERENCES: &[Preference] = &[
    Preference::Automatic,
    Preference::Direct,
    Preference::RequireAdaptation,
];
const ROLES: &[Role] = &[
    Role::Column,
    Role::Row,
    Role::Label,
    Role::Button,
    Role::Edit,
    Role::Progress,
    Role::Busy,
];
const ERRORS: &[Error] = &[
    Error::Bounds,
    Error::Format,
    Error::Unsupported,
    Error::Integrity,
    Error::Signature,
    Error::Policy,
    Error::Rollback,
    Error::Budget,
    Error::Memory,
    Error::Address,
    Error::Execute,
    Error::Instruction,
    Error::InvalidCode,
    Error::Denied,
    Error::State,
    Error::Stale,
    Error::Revoked,
    Error::Uncertain,
    Error::Closed,
    Error::Interrupted,
    Error::Offline,
];
fn ensure(test: bool) -> Result<()> {
    if test { Ok(()) } else { Err(Error::Format) }
}
fn check_timeline(t: Timeline) -> Result<()> {
    ensure(
        t.callbacks >> 40 == 0
            && t.returns <= 8192
            && !(t.pending.is_some() && t.delivered.is_some()),
    )?;
    let mut history = t.callbacks;
    let mut replies = 0;
    while history != 0 {
        let code = history & 31;
        ensure(matches!(code,1..=9|17..=24))?;
        replies += u32::from(code == 9);
        history >>= 5;
    }
    ensure(
        replies == u32::from(t.delivered.is_some())
            && replies <= t.returns
            && t.delivered
                .is_none_or(|(_, status)| matches!(status, -1 | 0)),
    )
}
fn positive(n: u64) -> Result<u64> {
    ensure(n != 0)?;
    Ok(n)
}

struct Writer<'a> {
    data: &'a mut [u8],
    at: usize,
}
impl Writer<'_> {
    fn raw(&mut self, bytes: &[u8]) -> Result<()> {
        let end = self.at.checked_add(bytes.len()).ok_or(Error::Bounds)?;
        self.data
            .get_mut(self.at..end)
            .ok_or(Error::Bounds)?
            .copy_from_slice(bytes);
        self.at = end;
        Ok(())
    }
    fn u8(&mut self, n: u8) -> Result<()> {
        self.raw(&[n])
    }
    fn u16(&mut self, n: u16) -> Result<()> {
        self.raw(&n.to_le_bytes())
    }
    fn u32(&mut self, n: u32) -> Result<()> {
        self.raw(&n.to_le_bytes())
    }
    fn u64(&mut self, n: u64) -> Result<()> {
        self.raw(&n.to_le_bytes())
    }
    fn id(&mut self, n: u64) -> Result<()> {
        self.u64(positive(n)?)
    }
    fn array(&mut self, value: &[u8]) -> Result<()> {
        self.u16(u16::try_from(value.len()).map_err(|_| Error::Bounds)?)?;
        self.raw(value)
    }
    fn text<const N: usize>(&mut self, s: &Text<N>) -> Result<()> {
        self.array(s.as_bytes())
    }
    fn tag<T: PartialEq>(&mut self, allowed: &[T], value: &T) -> Result<()> {
        let n = allowed
            .iter()
            .position(|a| a == value)
            .ok_or(Error::Format)?;
        self.u8(u8::try_from(n).map_err(|_| Error::Bounds)?)
    }
    fn files(&mut self, files: &Files) -> Result<()> {
        self.at += files.encode(&mut self.data[self.at..])?;
        Ok(())
    }
    fn activity(&mut self, t: Timeline) -> Result<()> {
        check_timeline(t)?;
        self.u64(t.callbacks)?;
        self.u32(t.returns)?;
        if let Some(request) = t.pending {
            self.u8(1)?;
            self.u16(request)
        } else if let Some((request, status)) = t.delivered {
            self.u8(if status == 0 { 2 } else { 3 })?;
            self.u16(request)
        } else {
            self.u8(0)
        }
    }
    fn stats(&mut self, s: Stats) -> Result<()> {
        self.u64(s.instructions)?;
        self.u64(s.native)?;
        self.u64(s.calls)?;
        self.u32(s.translated)?;
        self.u32(s.peak)?;
        self.id(s.revision)
    }
    fn question(&mut self, q: Question) -> Result<()> {
        self.u16(q.code)?;
        self.tag(LISTS, &q.names)
    }
    fn command(&mut self, c: &Command) -> Result<()> {
        self.id(c.invocation)?;
        self.id(c.epoch)?;
        match c.action {
            Action::Event(Input::Next) => self.u8(0),
            Action::Event(Input::Previous) => self.u8(1),
            Action::Event(Input::Back) => self.u8(2),
            Action::Event(Input::Focus(id)) => {
                self.u8(3)?;
                self.u32(id)
            }
            Action::Event(Input::Activate(id)) => {
                self.u8(4)?;
                self.u32(id)
            }
            Action::Event(Input::Replace(id, text)) => {
                self.u8(5)?;
                self.u32(id)?;
                self.text(&text)
            }
            Action::Keys(value) => {
                self.u8(6)?;
                self.text(&value)
            }
            Action::Eof => self.u8(7),
            Action::Resize(Orientation::Portrait) => self.u8(8),
            Action::Resize(Orientation::Landscape) => self.u8(15),
            Action::Pause => self.u8(9),
            Action::Stop => self.u8(10),
            Action::Resume(Orientation::Portrait) => self.u8(11),
            Action::Resume(Orientation::Landscape) => self.u8(16),
            Action::Finish => self.u8(12),
            Action::Quiesce => self.u8(13),
            Action::Drain => self.u8(14),
            Action::Answer(q, answer, orientation) => {
                answer.approved(q.names)?;
                self.u8(17)?;
                self.question(q)?;
                self.tag(DECISIONS, &answer)?;
                self.tag(ORIENTATIONS, &orientation)
            }
        }
    }
    fn surface(&mut self, s: &Surface) -> Result<()> {
        s.validate()?;
        ensure(s.phase == Phase::Foreground)?;
        self.id(s.invocation)?;
        self.id(s.epoch)?;
        self.text(&s.title)?;
        self.u32(s.focus)?;
        self.u8(s.nodes().len() as u8)?;
        for n in s.nodes() {
            self.u32(n.id)?;
            self.u32(n.parent)?;
            self.tag(ROLES, &n.role)?;
            self.text(&n.text)?;
            self.text(&n.hint)?;
            self.u16(n.size_word())?;
            self.u8(n.enabled.into())?;
            self.u8(n.clickable.into())?;
            self.u8(n.visible.into())?;
            self.u32(n.value)?;
            self.u32(n.maximum)?;
        }
        Ok(())
    }
    fn console(&mut self, c: &Console<'_>) -> Result<()> {
        c.validate()?;
        self.id(c.invocation)?;
        self.id(c.epoch)?;
        match c.state {
            State::Input => self.u8(0)?,
            State::Output => self.u8(1)?,
            State::Exit(n) => {
                self.u8(2)?;
                self.u8(n)?;
            }
            State::Signal(n) => {
                self.u8(3)?;
                self.u8(n)?;
            }
        }
        self.array(c.stdout)?;
        self.array(c.stderr)?;
        self.u64(c.frame)?;
        if let Some(data) = c.screen {
            self.raw(data)?;
        }
        Ok(())
    }
    fn message(&mut self, m: &Message<'_>) -> Result<()> {
        use Message::*;
        match m {
            Start(orientation, start) => {
                self.u8(match orientation {
                    Orientation::Portrait => 1,
                    Orientation::Landscape => 23,
                })?;
                self.tag(ITEMS, &start.item)?;
                self.u16(start.cpu.machine())?;
                self.tag(PREFERENCES, &start.preference)
            }
            Command(c) => {
                self.u8(2)?;
                self.command(c)
            }
            Isolation => self.u8(3),
            Shutdown => self.u8(19),
            ShutdownReady => self.u8(20),
            ShutdownRelease => self.u8(21),
            Open(app, route) => {
                app.validate()?;
                self.u8(4)?;
                self.u8(app.origin.tag())?;
                self.raw(&app.issuer)?;
                self.text(&app.name)?;
                self.u32(app.version)?;
                self.raw(&app.source)?;
                self.u16(app.request.bits())?;
                self.u16(app.cpu.machine())?;
                self.tag(ROUTES, route)
            }
            Check(id, ask) => {
                self.u8(5)?;
                self.id(*id)?;
                self.u16(ask.bits())
            }
            Commit(id, before, files) => {
                self.u8(6)?;
                self.id(*id)?;
                self.id(*before)?;
                self.files(files)
            }
            Position(id, precise) => {
                self.u8(7)?;
                self.id(*id)?;
                self.u8((*precise).into())
            }
            Notify(id, n, title, body) => {
                self.u8(8)?;
                self.id(*id)?;
                self.u32(*n)?;
                self.text(title)?;
                self.text(body)
            }
            Close(id) => {
                self.u8(9)?;
                self.id(*id)
            }
            Lease(open) => {
                self.u8(10)?;
                self.id(open.invocation)?;
                self.id(open.revision)?;
                self.u16(open.ceiling.bits())?;
                self.files(&open.files)
            }
            Ok => self.u8(11),
            Receipt(n) => {
                self.u8(12)?;
                self.id(*n)
            }
            Location(fix) => {
                self.u8(13)?;
                self.u32(fix.lat_e7 as u32)?;
                self.u32(fix.lon_e7 as u32)?;
                self.u32(fix.accuracy_m)?;
                self.u64(fix.measured)
            }
            Rejected(e) => {
                self.u8(14)?;
                self.tag(ERRORS, e)
            }
            View(s, stats, share) => {
                let tag = match (stats.timeline, share) {
                    (None, None) => 15,
                    (Some(_), None) => 22,
                    (None, Some(_)) => 24,
                    (Some(_), Some(_)) => return Err(Error::Format),
                };
                self.u8(tag)?;
                self.stats(*stats)?;
                if let Some(t) = stats.timeline {
                    self.activity(t)?;
                }
                self.surface(s)?;
                if let Some(text) = share {
                    self.array(text.as_str().as_bytes())?;
                }
                core::result::Result::Ok(())
            }
            Terminal(c, stats) => {
                ensure(stats.timeline.is_none())?;
                self.u8(16)?;
                self.stats(*stats)?;
                self.console(c)
            }
            Prompt(id, epoch, q) => {
                self.u8(25)?;
                self.id(*id)?;
                self.id(*epoch)?;
                self.question(*q)
            }
            Hidden(id, epoch, phase) => {
                self.u8(17)?;
                self.id(*id)?;
                self.id(*epoch)?;
                self.tag(&[Phase::Paused, Phase::Stopped], phase)
            }
            Done(cause) => {
                self.u8(18)?;
                self.u8(cause.is_some().into())?;
                if let Some(e) = cause {
                    self.tag(ERRORS, e)?;
                }
                core::result::Result::Ok(())
            }
        }
    }
}

pub fn encode(turn: u64, m: &Message<'_>, out: &mut [u8]) -> Result<usize> {
    let cap = out.len().min(LIMIT);
    let mut w = Writer {
        data: &mut out[..cap],
        at: 0,
    };
    w.raw(MAGIC)?;
    w.id(turn)?;
    w.u32(0)?;
    w.message(m)?;
    let used = w.at;
    w.data[16..20].copy_from_slice(&(used as u32).to_le_bytes());
    Ok(used)
}

struct Reader<'a> {
    data: &'a [u8],
}
impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let (value, rest) = self.data.split_at_checked(n).ok_or(Error::Bounds)?;
        self.data = rest;
        Ok(value)
    }
    fn fixed<const N: usize>(&mut self) -> Result<[u8; N]> {
        self.take(N)?.try_into().map_err(|_| Error::Bounds)
    }
    fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> Result<u16> {
        Ok(u16::from_le_bytes(self.fixed()?))
    }
    fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.fixed()?))
    }
    fn u64(&mut self) -> Result<u64> {
        Ok(u64::from_le_bytes(self.fixed()?))
    }
    fn id(&mut self) -> Result<u64> {
        positive(self.u64()?)
    }
    fn flag(&mut self) -> Result<bool> {
        match self.u8()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(Error::Format),
        }
    }
    fn tag<T: Copy>(&mut self, options: &[T]) -> Result<T> {
        options
            .get(usize::from(self.u8()?))
            .copied()
            .ok_or(Error::Format)
    }
    fn array(&mut self, cap: usize) -> Result<&'a [u8]> {
        let n = usize::from(self.u16()?);
        if n > cap {
            return Err(Error::Bounds);
        }
        self.take(n)
    }
    fn text<const N: usize>(&mut self) -> Result<Text<N>> {
        Text::new(core::str::from_utf8(self.array(N)?).map_err(|_| Error::Format)?)
    }
    fn files(&mut self) -> Result<Files> {
        Files::decode(self.take(self.data.len())?)
    }
    fn activity(&mut self) -> Result<Timeline> {
        let mut value = Timeline {
            callbacks: self.u64()?,
            returns: self.u32()?,
            ..Timeline::default()
        };
        match self.u8()? {
            0 => (),
            1 => value.pending = Some(self.u16()?),
            2 => value.delivered = Some((self.u16()?, 0)),
            3 => value.delivered = Some((self.u16()?, -1)),
            _ => return Err(Error::Format),
        }
        check_timeline(value)?;
        Ok(value)
    }
    fn stats(&mut self) -> Result<Stats> {
        Ok(Stats {
            timeline: None,
            instructions: self.u64()?,
            native: self.u64()?,
            calls: self.u64()?,
            translated: self.u32()?,
            peak: self.u32()?,
            revision: self.id()?,
        })
    }
    fn question(&mut self) -> Result<Question> {
        Ok(Question {
            code: self.u16()?,
            names: self.tag(LISTS)?,
        })
    }
    fn command(&mut self) -> Result<Command> {
        let invocation = self.id()?;
        let epoch = self.id()?;
        let action = match self.u8()? {
            0 => Action::Event(Input::Next),
            1 => Action::Event(Input::Previous),
            2 => Action::Event(Input::Back),
            3 => Action::Event(Input::Focus(self.u32()?)),
            4 => Action::Event(Input::Activate(self.u32()?)),
            5 => Action::Event(Input::Replace(self.u32()?, self.text()?)),
            6 => Action::Keys(self.text()?),
            7 => Action::Eof,
            8 => Action::Resize(Orientation::Portrait),
            15 => Action::Resize(Orientation::Landscape),
            9 => Action::Pause,
            10 => Action::Stop,
            11 => Action::Resume(Orientation::Portrait),
            16 => Action::Resume(Orientation::Landscape),
            12 => Action::Finish,
            13 => Action::Quiesce,
            14 => Action::Drain,
            17 => {
                let q = self.question()?;
                let answer = self.tag(DECISIONS)?;
                answer.approved(q.names)?;
                Action::Answer(q, answer, self.tag(ORIENTATIONS)?)
            }
            _ => return Err(Error::Format),
        };
        Ok(Command {
            invocation,
            epoch,
            action,
        })
    }
    fn surface(&mut self) -> Result<Surface> {
        let mut s = Surface::EMPTY;
        s.phase = Phase::Foreground;
        s.invocation = self.id()?;
        s.epoch = self.id()?;
        s.title = self.text()?;
        s.focus = self.u32()?;
        for _ in 0..self.u8()? {
            let id = self.u32()?;
            let parent = self.u32()?;
            let role = self.tag(ROLES)?;
            let text = self.text()?;
            let hint = self.text()?;
            let word = self.u16()?;
            s.add(Node {
                id,
                parent,
                role,
                text,
                hint,
                size: word & 0x3fff,
                width: if word & 0x4000 == 0 {
                    Extent::Fill
                } else {
                    Extent::Wrap
                },
                height: if word & 0x8000 == 0 {
                    Extent::Wrap
                } else {
                    Extent::Fill
                },
                enabled: self.flag()?,
                clickable: self.flag()?,
                visible: self.flag()?,
                value: self.u32()?,
                maximum: self.u32()?,
            })?;
        }
        s.validate()?;
        Ok(s)
    }
    fn console(&mut self) -> Result<Console<'a>> {
        let invocation = self.id()?;
        let epoch = self.id()?;
        let state = match self.u8()? {
            0 => State::Input,
            1 => State::Output,
            2 => State::Exit(self.u8()?),
            3 => State::Signal(self.u8()?),
            _ => return Err(Error::Format),
        };
        let stdout = self.array(2048)?;
        let stderr = self.array(1024)?;
        let frame = self.u64()?;
        let screen = if frame == 0 {
            None
        } else {
            Some(self.take(SCREEN_BYTES)?)
        };
        let c = Console {
            invocation,
            epoch,
            state,
            stdout,
            stderr,
            frame,
            screen,
        };
        c.validate()?;
        Ok(c)
    }
    fn message(&mut self) -> Result<Message<'a>> {
        let value = match self.u8()? {
            op @ (1 | 23) => Message::Start(
                if op == 1 {
                    Orientation::Portrait
                } else {
                    Orientation::Landscape
                },
                Start {
                    item: self.tag(ITEMS)?,
                    cpu: Cpu::parse(self.u16()?)?,
                    preference: self.tag(PREFERENCES)?,
                },
            ),
            2 => Message::Command(self.command()?),
            3 => Message::Isolation,
            19 => Message::Shutdown,
            20 => Message::ShutdownReady,
            21 => Message::ShutdownRelease,
            4 => {
                let app = Release {
                    origin: match self.u8()? {
                        1 => Origin::Android,
                        2 => Origin::Linux,
                        _ => return Err(Error::Policy),
                    },
                    issuer: self.fixed()?,
                    name: self.text()?,
                    version: self.u32()?,
                    source: self.fixed()?,
                    request: Rights::parse(self.u16()?)?,
                    cpu: Cpu::parse(self.u16()?)?,
                };
                app.validate()?;
                Message::Open(app, self.tag(ROUTES)?)
            }
            5 => Message::Check(self.id()?, Rights::parse(self.u16()?)?),
            6 => Message::Commit(self.id()?, self.id()?, self.files()?),
            7 => Message::Position(self.id()?, self.flag()?),
            8 => Message::Notify(self.id()?, self.u32()?, self.text()?, self.text()?),
            9 => Message::Close(self.id()?),
            10 => Message::Lease(Opening {
                invocation: self.id()?,
                revision: self.id()?,
                ceiling: Rights::parse(self.u16()?)?,
                files: self.files()?,
            }),
            11 => Message::Ok,
            12 => Message::Receipt(self.id()?),
            13 => {
                let fix = Fix {
                    lat_e7: self.u32()? as i32,
                    lon_e7: self.u32()? as i32,
                    accuracy_m: self.u32()?,
                    measured: self.u64()?,
                };
                ensure(
                    (-900_000_000..=900_000_000).contains(&fix.lat_e7)
                        && (-1_800_000_000..=1_800_000_000).contains(&fix.lon_e7)
                        && (1..=1_000_000).contains(&fix.accuracy_m),
                )?;
                Message::Location(fix)
            }
            14 => Message::Rejected(self.tag(ERRORS)?),
            tag @ (15 | 22 | 24) => {
                let mut stats = self.stats()?;
                if tag == 22 {
                    stats.timeline = Some(self.activity()?);
                }
                let surface = self.surface()?;
                let share = if tag == 24 {
                    let text = core::str::from_utf8(self.array(256)?).map_err(|_| Error::Format)?;
                    Some(ShareText::new(text)?)
                } else {
                    None
                };
                Message::View(surface, stats, share)
            }
            16 => {
                let stats = self.stats()?;
                Message::Terminal(self.console()?, stats)
            }
            25 => Message::Prompt(self.id()?, self.id()?, self.question()?),
            17 => Message::Hidden(
                self.id()?,
                self.id()?,
                self.tag(&[Phase::Paused, Phase::Stopped])?,
            ),
            18 => Message::Done(if self.flag()? {
                Some(self.tag(ERRORS)?)
            } else {
                None
            }),
            _ => return Err(Error::Format),
        };
        ensure(self.data.is_empty())?;
        Ok(value)
    }
}
pub fn decode(data: &[u8], turn: u64) -> Result<Message<'_>> {
    if !(HEADER..=LIMIT).contains(&data.len()) {
        return Err(Error::Bounds);
    }
    let mut reader = Reader { data };
    ensure(reader.take(8)? == MAGIC)?;
    if reader.id()? != turn {
        return Err(Error::Stale);
    }
    ensure(reader.u32()? as usize == data.len())?;
    reader.message()
}

/// A transport exchanges only exact-length owned byte copies. Implementors
/// erase the exchange after receipt even when validation will later fail.
pub trait Port {
    fn peer_alive(&self) -> bool {
        false
    }
    fn put(&mut self, data: &[u8]) -> Result<()>;
    fn get(&mut self, out: &mut [u8]) -> Result<usize>;
}

pub struct Link<'a, P> {
    port: P,
    scratch: &'a mut [u8; LIMIT],
    turn: u64,
    sending: bool,
    used: usize,
}
impl<'a, P: Port> Link<'a, P> {
    pub fn new(port: P, scratch: &'a mut [u8; LIMIT], shell: bool) -> Self {
        Self {
            port,
            scratch,
            turn: 1,
            sending: shell,
            used: 0,
        }
    }
    fn next(&mut self, send: bool) -> Result<u64> {
        self.forget();
        let n = core::mem::take(&mut self.turn);
        if n == 0 || self.sending != send {
            return Err(Error::Closed);
        }
        self.sending = !self.sending;
        Ok(n)
    }
    pub fn closed(&self) -> bool {
        self.turn == 0
    }
}
impl<P> Drop for Link<'_, P> {
    fn drop(&mut self) {
        self.scratch.fill(0);
        core::hint::black_box(&self.scratch);
    }
}
impl<P: Port> Channel for Link<'_, P> {
    fn peer_alive(&self) -> bool {
        !self.closed() && self.port.peer_alive()
    }
    fn send(&mut self, message: &Message<'_>) -> Result<()> {
        let turn = self.next(true)?;
        let result = encode(turn, message, self.scratch);
        self.used = result.unwrap_or(LIMIT);
        let sent = result.and_then(|n| self.port.put(&self.scratch[..n]));
        self.forget();
        sent?;
        self.turn = turn.checked_add(1).ok_or(Error::Budget)?;
        Ok(())
    }
    fn receive(&mut self) -> Result<Message<'_>> {
        let turn = self.next(false)?;
        self.used = LIMIT;
        let n = self.port.get(self.scratch)?;
        self.used = n.min(LIMIT);
        let data = self.scratch.get(..n).ok_or(Error::Bounds)?;
        let message = decode(data, turn)?;
        self.turn = turn.checked_add(1).ok_or(Error::Budget)?;
        Ok(message)
    }
    fn forget(&mut self) {
        let used = core::mem::take(&mut self.used);
        self.scratch[..used].fill(0);
        core::hint::black_box(&self.scratch[..used]);
    }
}
