//! Render-independent semantic controls. Addresses, account values,
//! foreign object references and service tickets have no wire encoding.
#![forbid(unsafe_code)]
use super::types::{Error, Result, Rights, Text};
pub const CONTROLS: usize = 12;

/// The only supported resource qualifier. No raw display identity,
/// physical address or permission is communicated to an application.
#[derive(Clone, Copy, Default, Debug, Eq, PartialEq)]
pub enum Orientation {
    #[default]
    Portrait,
    Landscape,
}
impl Orientation {
    pub fn from_size(width: u16, height: u16) -> Self {
        if width > height {
            Self::Landscape
        } else {
            Self::Portrait
        }
    }
}

/// No caller-supplied labels or unrestricted permission masks cross IPC.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LocationList {
    Coarse,
    CoarseFine,
    FineCoarse,
}
impl LocationList {
    pub fn requested(self) -> Rights {
        match self {
            Self::Coarse => Rights::COARSE,
            Self::CoarseFine | Self::FineCoarse => Rights::COARSE.with(Rights::PRECISE),
        }
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Question {
    pub code: u16,
    pub names: LocationList,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Answer {
    Cancel,
    Deny,
    Approximate,
    Precise,
    /// Report existing rights only, without issuing a ticket.
    Current,
}
impl Answer {
    pub fn approved(self, names: LocationList) -> Result<Rights> {
        let grants = match self {
            Self::Approximate => Rights::COARSE,
            Self::Precise => Rights::COARSE.with(Rights::PRECISE),
            Self::Cancel | Self::Deny | Self::Current => Rights::NONE,
        };
        if names.requested().allows(grants) {
            Ok(grants)
        } else {
            Err(Error::Denied)
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Role {
    Column,
    Row,
    Label,
    Button,
    Edit,
    Progress,
    Busy,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Extent {
    Fill,
    Wrap,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Node {
    pub id: u32,
    pub parent: u32,
    pub role: Role,
    pub text: Text<384>,
    pub hint: Text<128>,
    pub size: u16,
    pub width: Extent,
    pub height: Extent,
    pub enabled: bool,
    pub clickable: bool,
    pub visible: bool,
    pub value: u32,
    pub maximum: u32,
}
impl Node {
    pub const EMPTY: Self = Self {
        id: 0,
        parent: 0,
        role: Role::Label,
        text: Text::EMPTY,
        hint: Text::EMPTY,
        size: 16,
        width: Extent::Fill,
        height: Extent::Wrap,
        enabled: true,
        clickable: false,
        visible: true,
        value: 0,
        maximum: 0,
    };
    /// The private portal and its transcript bind both extents to the
    /// text size. Callers validate the surface before encoding this word.
    pub(crate) fn size_word(&self) -> u16 {
        self.size
            | (u16::from(self.width == Extent::Wrap) << 14)
            | (u16::from(self.height == Extent::Fill) << 15)
    }
    pub fn interactive(self) -> bool {
        self.clickable || self.role == Role::Edit
    }
    pub fn group(&self) -> bool {
        matches!(self.role, Role::Column | Role::Row)
    }
}

/// Per-dispatch diagnostics. Five bits per callback, oldest at the
/// high end. Bit 4 identifies the detail activity. No application data.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Default)]
pub struct Timeline {
    pub callbacks: u64,
    pub pending: Option<u16>,
    pub delivered: Option<(u16, i32)>,
    pub returns: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Phase {
    Starting,
    Foreground,
    Paused,
    Stopped,
    Destroyed,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Input {
    Activate(u32),
    Focus(u32),
    Replace(u32, Text<384>),
    Next,
    Previous,
    Back,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Event {
    pub invocation: u64,
    pub epoch: u64,
    pub input: Input,
}
#[derive(Clone, Eq, PartialEq, Debug)]
pub struct Surface {
    pub invocation: u64,
    pub epoch: u64,
    pub phase: Phase,
    pub title: Text<64>,
    pub focus: u32,
    nodes: [Node; CONTROLS],
    count: usize,
}

pub fn legible(text: &str) -> bool {
    !text.chars().any(|c| {
        c.is_control()
            || matches!(c,'\u{061c}'|'\u{200b}'..='\u{200f}'|
        '\u{2028}'..='\u{202e}'|'\u{2060}'..='\u{206f}'|'\u{feff}')
    })
}

/// The complete outgoing text, without a target identifier or any authority.
/// The private field makes unvalidated text unrepresentable on either side
/// of the optional process boundary. Debug prints the byte count only.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ShareText(Text<256>);
impl ShareText {
    pub fn new(value: &str) -> Result<Self> {
        if value.is_empty() || value.len() > 256 || !value.split('\n').all(legible) {
            return Err(Error::Policy);
        }
        Ok(Self(Text::new(value)?))
    }
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
    pub fn erase(slot: &mut Option<Self>) {
        if let Some(text) = slot {
            text.0.clear();
            core::hint::black_box(text);
        }
        *slot = None;
    }
}

impl Surface {
    pub const EMPTY: Self = Self {
        invocation: 0,
        epoch: 0,
        phase: Phase::Starting,
        title: Text::EMPTY,
        focus: 0,
        nodes: [Node::EMPTY; CONTROLS],
        count: 0,
    };
    pub fn nodes(&self) -> &[Node] {
        &self.nodes[..self.count]
    }
    pub fn find(&self, id: u32) -> Option<&Node> {
        self.nodes().iter().find(|n| n.id == id)
    }
    pub fn focused(&self) -> Option<&Node> {
        self.find(self.focus)
    }
    pub fn available(&self, id: u32) -> bool {
        let Some(node) = self.find(id) else {
            return false;
        };
        if !node.interactive() {
            return false;
        }
        let mut current = node;
        loop {
            if !current.enabled || !current.visible {
                return false;
            }
            if current.parent == 0 {
                return true;
            }
            let Some(p) = self.find(current.parent) else {
                return false;
            };
            current = p;
        }
    }
    pub fn add(&mut self, node: Node) -> Result<()> {
        if self.count == CONTROLS {
            return Err(Error::Budget);
        }
        if node.id == 0
            || self.find(node.id).is_some()
            || !legible(node.text.as_str())
            || !legible(node.hint.as_str())
            || !(1..=512).contains(&node.size)
            || node.value > node.maximum
            || node.role != Role::Progress && node.maximum != 0
            || node.group() && (!node.text.is_empty() || !node.hint.is_empty())
            || (node.parent == 0) != (self.count == 0)
            || node.parent != 0 && !self.find(node.parent).is_some_and(Node::group)
        {
            return Err(Error::InvalidCode);
        }
        self.nodes[self.count] = node;
        self.count += 1;
        Ok(())
    }
    pub fn validate(&self) -> Result<()> {
        if self.epoch == 0
            || self.invocation == 0
            || self.title.as_str().trim().is_empty()
            || !legible(self.title.as_str())
            || self.focus != 0 && !self.available(self.focus)
            || self.phase == Phase::Foreground && self.count == 0
            || self.phase == Phase::Destroyed && self.count != 0
        {
            return Err(Error::State);
        }
        Ok(())
    }
    pub fn select(&mut self, id: u32) -> Result<()> {
        if !self.available(id) {
            return Err(Error::Denied);
        }
        self.focus = id;
        Ok(())
    }
    pub fn advance(&mut self, forward: bool) -> Result<()> {
        if self.count == 0 {
            return Err(Error::State);
        }
        let base = self
            .nodes()
            .iter()
            .position(|n| n.id == self.focus)
            .unwrap_or(if forward { self.count - 1 } else { 0 });
        for i in 1..=self.count {
            let step = if forward { i } else { self.count - i };
            let id = self.nodes[(base + step) % self.count].id;
            if self.available(id) {
                return self.select(id);
            }
        }
        self.focus = 0;
        Ok(())
    }
    pub fn event(&self, input: Input) -> Event {
        Event {
            invocation: self.invocation,
            epoch: self.epoch,
            input,
        }
    }
    pub fn accepts(&self, event: &Event) -> Result<()> {
        if self.phase != Phase::Foreground
            || self.invocation != event.invocation
            || self.epoch != event.epoch
        {
            return Err(Error::Stale);
        }
        let enabled = match &event.input {
            Input::Activate(id) => {
                self.available(*id) && self.find(*id).is_some_and(|n| n.clickable)
            }
            Input::Focus(id) => self.available(*id),
            Input::Replace(id, text) => {
                self.focus == *id
                    && self.available(*id)
                    && legible(text.as_str())
                    && self.find(*id).is_some_and(|n| n.role == Role::Edit)
            }
            _ => true,
        };
        if enabled { Ok(()) } else { Err(Error::Denied) }
    }
}
