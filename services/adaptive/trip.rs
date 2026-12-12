//! Constraints for signed Waypoints and Postcard releases. Observe
//! the native view contract and the RAR preference bytes only. There are
//! no package parsers, interpreter calls or source-controlled grants here.
#![forbid(unsafe_code)]
use super::super::contract::{
    protocol::{Action, Message},
    storage::Files,
    types::{Error, Result, Text},
    view::{Input, Phase, Role, Surface, Timeline, legible},
};

// First 20 SHA-256 bytes for Home's RAR namespace, checked below.
const HOME: &str = "prefs-deb9c9840d7ad0eaea9c5ba60e2d06fa5cdef236";
const HEADER: &[u8] = b"RARPREF0\x01\x04stop\x02";
const POST_HOME: &str = "prefs-fe41844152893a5ce337278912c1e4434538eea7";
const POST_HEADER: &[u8] = b"RARPREF0\x01\x04body\x02";
const REQUEST: u16 = 37;

#[derive(Clone, Copy)]
enum Edition {
    Waypoints(u32),
    Postcard(u32),
}
impl Edition {
    fn new(name: &str, version: u32) -> Result<Self> {
        match (name, version) {
            ("org.example.waypoints", 1..=3) => Ok(Self::Waypoints(version)),
            ("org.example.postcard", 1..=2) => Ok(Self::Postcard(version)),
            _ => Err(Error::Integrity),
        }
    }

    fn saved(self, files: &Files) -> Result<&str> {
        match self {
            Self::Waypoints(_) => record(files, HOME, HEADER),
            Self::Postcard(_) => record(files, POST_HOME, POST_HEADER),
        }
    }
}

fn check(satisfied: bool) -> Result<()> {
    if satisfied {
        Ok(())
    } else {
        Err(Error::Integrity)
    }
}
pub(super) fn record<'a>(files: &'a Files, name: &str, header: &[u8]) -> Result<&'a str> {
    check(files.len() == 1)?;
    let f = files.open(0)?;
    check(f.name() == name)?;
    let bytes = f.data().strip_prefix(header).ok_or(Error::Integrity)?;
    check(bytes.len() >= 2)?;
    let length = u16::from_le_bytes([bytes[0], bytes[1]]) as usize;
    check(length <= 384 && bytes.len() == 2 + length)?;
    let value = core::str::from_utf8(&bytes[2..]).map_err(|_| Error::Integrity)?;
    check(legible(value))?;
    Ok(value)
}

#[derive(PartialEq, Eq)]
struct Controls {
    field: u32,
    primary: u32,
    save: u32,
}
impl Controls {
    fn read(s: &Surface, child: bool, edition: Edition) -> Result<(Self, Text<384>)> {
        use Role::*;
        let n = s.nodes();
        let roles: &[Role] = match (child, edition) {
            (false, _) => &[Column, Label, Edit, Button, Button, Label],
            (true, Edition::Waypoints(3)) => &[Column, Label, Edit, Progress, Button, Label],
            (true, Edition::Postcard(2)) => &[Column, Label, Edit, Busy, Button, Label],
            _ => &[Column, Label, Edit, Button, Label],
        };
        check(
            n.len() == roles.len()
                && n.iter().zip(roles).all(|(node, role)| {
                    node.role == *role
                        && node.visible
                        && node.enabled
                        && (node.clickable == (*role == Button))
                }),
        )?;
        let action = if child && roles.len() == 6 { 4 } else { 3 };
        let label = match (child, edition) {
            (false, Edition::Waypoints(_)) => "Edit stop",
            (true, Edition::Waypoints(1)) => "Use this stop",
            (true, Edition::Waypoints(_)) => "Confirm stop",
            (false, Edition::Postcard(_)) => "Preview",
            (true, Edition::Postcard(_)) => "Use changes",
        };
        check(n[action].text.as_str() == label)?;
        let save = if child {
            0
        } else {
            check(
                n[4].text.as_str()
                    == match edition {
                        Edition::Waypoints(_) => "Save trip",
                        Edition::Postcard(_) => "Save draft",
                    },
            )?;
            n[4].id
        };
        check(legible(n[2].text.as_str()))?;
        Ok((
            Self {
                field: n[2].id,
                primary: n[action].id,
                save,
            },
            n[2].text,
        ))
    }
}
fn history(order: &[u64]) -> u64 {
    order.iter().fold(0, |bits, item| (bits << 5) | item)
}
pub(super) struct Editor {
    edition: Edition,
    stored: Text<384>,
    home: Text<384>,
    edit: Text<384>,
    parent: Option<Controls>,
    child: Option<Controls>,
    returns: u32,
}
impl Drop for Editor {
    fn drop(&mut self) {
        self.stored.clear();
        self.home.clear();
        self.edit.clear();
        core::hint::black_box(self);
    }
}
impl Editor {
    pub(super) fn load(name: &str, version: u32, files: &Files) -> Result<Self> {
        let edition = Edition::new(name, version)?;
        let stored = if files.is_empty() {
            Text::EMPTY
        } else {
            Text::new(edition.saved(files)?)?
        };
        Ok(Self {
            edition,
            stored,
            home: stored,
            edit: Text::EMPTY,
            parent: None,
            child: None,
            returns: 0,
        })
    }
    pub(super) fn pending(&self) -> bool {
        self.child.is_some()
    }
    pub(super) fn dirty(&self) -> bool {
        self.home != self.stored || (self.pending() && self.edit != self.home)
    }
    pub(super) fn ready(&self) -> bool {
        self.parent.is_some() && !self.pending() && !self.dirty()
    }
    fn saving(&self, m: &Message<'_>) -> bool {
        let Message::Command(cmd) = m else {
            return false;
        };
        !self.pending()
            && self
                .parent
                .as_ref()
                .is_some_and(|c| cmd.action == Action::Event(Input::Activate(c.save)))
    }
    // Called before passing the request to the grant and volume checks.
    pub(super) fn permits(&self, m: &Message<'_>, files: &Files, count: u32) -> bool {
        count == 1 && self.saving(m) && self.edition.saved(files) == Ok(self.home.as_str())
    }
    pub(super) fn observe(
        &mut self,
        request: &Message<'_>,
        previous: Phase,
        s: &Surface,
        trace: Timeline,
        writes: u32,
    ) -> Result<()> {
        let mut expected = Timeline::default();
        let was_child = self.pending();
        let mut child = was_child;
        let mut destination = if child { self.edit } else { self.home };
        let mut activate = false;
        match request {
            Message::Start(..) => {
                check(self.parent.is_none() && !child)?;
                expected.callbacks = history(&[1, 2, 3]);
            }
            Message::Command(cmd) => {
                let controls = self
                    .child
                    .as_ref()
                    .or(self.parent.as_ref())
                    .ok_or(Error::State)?;
                match &cmd.action {
                    Action::Event(Input::Replace(id, value)) => {
                        check(*id == controls.field)?;
                        destination = *value;
                    }
                    Action::Event(Input::Activate(id)) if *id == controls.primary => {
                        child = !child;
                        activate = true;
                        if !child {
                            expected.delivered = Some((REQUEST, -1));
                            expected.callbacks = history(&[20, 7, 2, 9, 3, 21, 22]);
                        } else {
                            expected.callbacks = history(&[4, 17, 18, 19, 5]);
                        }
                    }
                    Action::Event(Input::Back) if child => {
                        child = false;
                        destination = self.home;
                        expected.delivered = Some((REQUEST, 0));
                        expected.callbacks = history(&[24, 20, 7, 2, 9, 3, 21, 22]);
                    }
                    Action::Event(Input::Activate(_)) if self.saving(request) => (),
                    Action::Resume(_) => {
                        expected.callbacks = match (previous, child) {
                            (Phase::Paused, false) => 3,
                            (Phase::Paused, true) => 19,
                            (Phase::Stopped, false) => history(&[7, 2, 3]),
                            (Phase::Stopped, true) => history(&[23, 18, 19]),
                            _ => return Err(Error::State),
                        };
                    }
                    Action::Resize(_)
                    | Action::Event(Input::Focus(_) | Input::Next | Input::Previous) => (),
                    _ => return Err(Error::State),
                }
            }
            _ => return Err(Error::State),
        }
        expected.pending = child.then_some(REQUEST);
        expected.returns = self
            .returns
            .checked_add(u32::from(expected.delivered.is_some()))
            .ok_or(Error::Budget)?;
        check(trace == expected)?;
        let (controls, value) = Controls::read(s, child, self.edition)?;
        check(value == destination)?;
        if child {
            let parent = self.parent.as_ref().ok_or(Error::State)?;
            check(controls.field != parent.field && writes == 0)?;
            if was_child {
                check(self.child.as_ref() == Some(&controls))?;
            } else {
                check(activate && s.focus == controls.field)?;
                self.child = Some(controls);
            }
            self.edit = value;
        } else {
            if let Some(c) = &self.parent {
                check(*c == controls && (!was_child || s.focus == c.primary))?;
            } else {
                check(s.focus == controls.field && writes == 0)?;
                self.parent = Some(controls);
            }
            if writes != 0 {
                check(writes == 1 && !was_child && self.saving(request))?;
                self.stored = value;
            }
            self.child = None;
            self.edit.clear();
            self.home = value;
        }
        self.returns = expected.returns;
        Ok(())
    }
}

#[cfg(test)]
#[path = "../../tests/compat/trip.rs"]
mod tests;
