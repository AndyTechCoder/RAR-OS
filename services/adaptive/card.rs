//! Checkpoint policy for the measured Pocket card release. The trusted
//! side requires a live field, its own Save action and a durable receipt.
//! A label or a layout change can never acknowledge user data.
#![forbid(unsafe_code)]
use super::super::contract::{
    protocol::{Action, Message},
    storage::Files,
    types::{Error, Result, Text},
    view::{Input, Role, ShareText, Surface},
};
use super::trip::record;

const HOME: &str = "prefs-0c226930c1efca178b2a427ee307decbd8064a4c";
const HEADER: &[u8] = b"RARPREF0\x01\x04card\x02";

fn check(condition: bool) -> Result<()> {
    if condition {
        Ok(())
    } else {
        Err(Error::Integrity)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Targets {
    field: u32,
    save: u32,
}

pub(super) struct Editor {
    stored: Text<384>,
    draft: Text<384>,
    first: Option<Targets>,
    second: bool,
    can_send: bool,
    denied: bool,
}
impl Drop for Editor {
    fn drop(&mut self) {
        self.stored.clear();
        self.draft.clear();
        core::hint::black_box(self);
    }
}

impl Editor {
    pub(super) fn load(files: &Files, version: u32) -> Result<Self> {
        check(matches!(version, 1 | 2))?;
        let stored = if files.is_empty() {
            Text::EMPTY
        } else {
            Text::new(record(files, HOME, HEADER)?)?
        };
        Ok(Self {
            stored,
            draft: stored,
            first: None,
            second: false,
            can_send: version == 2,
            denied: false,
        })
    }
    pub(super) fn dirty(&self) -> bool {
        self.draft != self.stored
    }
    fn saving(&self, request: &Message<'_>) -> bool {
        !self.second
            && matches!(request, Message::Command(c)
            if self.first.is_some_and(|t| c.action == Action::Event(Input::Activate(t.save))))
    }
    pub(super) fn permits(&self, request: &Message<'_>, files: &Files, count: u32) -> bool {
        count == 1 && self.saving(request) && record(files, HOME, HEADER) == Ok(self.draft.as_str())
    }
    // Only this immutable release publishes a tenth control. No text
    // from an editable page is ever a sender identity or a destination.
    fn sharing(&self, action: Action) -> bool {
        self.can_send && self.second && action == Action::Event(Input::Activate(10))
    }
    pub(super) fn invalid_share(&self, action: Action) -> bool {
        self.sharing(action) && ShareText::new(self.stored.as_str()).is_err()
    }
    pub(super) fn observe_offer(
        &mut self,
        request: &Message<'_>,
        s: &Surface,
        writes: u32,
        offer: Option<ShareText>,
    ) -> Result<()> {
        match request {
            Message::Command(c) if self.sharing(c.action) => {
                check(
                    writes == 0
                        && !self.dirty()
                        && !self.denied
                        && offer == Some(ShareText::new(self.stored.as_str())?),
                )?;
            }
            _ => check(offer.is_none())?,
        }
        self.observe(request, s, writes)
    }
    fn observe(&mut self, request: &Message<'_>, s: &Surface, writes: u32) -> Result<()> {
        use Role::*;
        let mut expected = self.draft;
        let mut preview = self.second;
        let mut denied = self.denied;
        check(writes == 0 || (writes == 1 && self.saving(request)))?;
        match request {
            Message::Start(..) => check(self.first.is_none())?,
            Message::Command(c) => {
                let t = self.first.ok_or(Error::State)?;
                match c.action {
                    Action::Event(Input::Replace(id, value)) if !preview && id == t.field => {
                        expected = value;
                    }
                    Action::Event(Input::Activate(_)) if self.saving(request) => {
                        preview = writes == 1;
                        denied = !preview;
                    }
                    action if self.sharing(action) => (),
                    Action::Event(Input::Back) if preview => preview = false,
                    Action::Event(Input::Focus(_) | Input::Next | Input::Previous)
                    | Action::Resize(_)
                    | Action::Resume(_) => (),
                    _ => return Err(Error::State),
                }
            }
            _ => return Err(Error::State),
        }
        let n = s.nodes();
        let roles: &[Role] = if preview && self.can_send {
            &[Column, Label, Label, Label, Button]
        } else if preview {
            &[Column, Label, Label, Label]
        } else {
            &[Column, Label, Edit, Button, Label]
        };
        check(
            n.len() == roles.len()
                && n.iter().zip(roles).all(|(node, role)| {
                    node.role == *role
                        && node.enabled
                        && node.visible
                        && node.clickable == (*role == Button)
                        && (node.parent == 0 || node.parent == n[0].id)
                }),
        )?;
        check(s.title.as_str() == "Pocket card" && n[2].text == expected)?;
        if self.can_send {
            let first = if preview { 6 } else { 1 };
            check(
                n.iter()
                    .enumerate()
                    .all(|(i, node)| node.id == first + i as u32),
            )?;
        }
        if preview {
            check(
                n[1].text.as_str() == "Saved card"
                    && n[3].text.as_str() == "Back to edit"
                    && if self.can_send {
                        s.focus == 10 && n[4].text.as_str() == "Share card"
                    } else {
                        s.focus == 0
                    },
            )?;
        } else {
            let status = if denied {
                "Storage is off"
            } else {
                "Private to this app"
            };
            let targets = Targets {
                field: n[2].id,
                save: n[3].id,
            };
            check(
                n[1].text.as_str() == "One thing to remember"
                    && n[3].text.as_str() == "Save card"
                    && n[4].text.as_str() == status
                    && n[2].hint.as_str() == "Write your card",
            )?;
            if let Some(old) = self.first {
                check(old == targets && (s.focus == old.field || s.focus == old.save))?;
            } else {
                check(s.focus == targets.field)?;
                self.first = Some(targets);
            }
        }
        if writes == 1 {
            self.stored = expected;
        }
        self.draft = expected;
        self.second = preview;
        self.denied = denied;
        Ok(())
    }
}

#[cfg(test)]
#[path = "../../tests/compat/card.rs"]
mod tests;
