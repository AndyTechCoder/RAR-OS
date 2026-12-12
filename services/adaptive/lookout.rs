//! Verify the measured activity's public control model on the trusted side.
//! The trusted shell can account for each claimed accuracy without keeping
//! a coordinate, timestamp, grant or provider handle.
#![forbid(unsafe_code)]
use super::{
    super::contract::{
        bridge::Fix,
        types::Text,
        view::{Node, Role},
    },
    Answer, Error, Expect, Result, Surface,
};
use core::fmt::Write;

pub(super) const BUTTON: u32 = 4;

pub(super) struct Observer {
    status: Text<48>,
    sampled: bool,
}
impl Observer {
    pub(super) fn new() -> Result<Self> {
        Ok(Self {
            status: Text::new("No fix requested")?,
            sampled: false,
        })
    }

    pub(super) fn position(
        &mut self,
        expected: Expect,
        precise: bool,
        action: impl FnOnce() -> Result<Fix>,
    ) -> Result<Fix> {
        let scope = match (expected, precise) {
            (Expect::Answer(Answer::Approximate), false) => "Area",
            (Expect::Answer(Answer::Precise), true) => "Precise",
            _ => return Err(Error::Denied),
        };
        if self.sampled {
            return Err(Error::Denied);
        }
        let result = action();
        self.status = match result {
            Ok(p) => {
                let mut text = Text::EMPTY;
                write!(&mut text, "{scope} · {} m", p.accuracy_m).map_err(|_| Error::Bounds)?;
                text
            }
            Err(Error::Offline) => Text::new("No recent fix")?,
            Err(e) => return Err(e),
        };
        self.sampled = true;
        result
    }

    pub(super) fn observe(&mut self, expected: Expect, s: &Surface) -> Result<()> {
        match expected {
            Expect::Answer(Answer::Cancel) => self.status = Text::new("Request cancelled")?,
            Expect::Answer(Answer::Deny) => self.status = Text::new("Location declined")?,
            Expect::Answer(Answer::Approximate | Answer::Precise) if self.sampled => (),
            Expect::Opening | Expect::View if !self.sampled => (),
            _ => return Err(Error::State),
        }
        self.sampled = false;
        if s.title.as_str() != "Lookout" || s.focus != BUTTON || s.nodes().len() != 5 {
            return Err(Error::Policy);
        }
        let rows = [
            (Role::Column, ""),
            (Role::Label, "Location accuracy"),
            (Role::Label, self.status.as_str()),
            (Role::Button, "Check location"),
            (Role::Label, "Nothing saved or sent"),
        ];
        for (i, ((role, text), node)) in rows.into_iter().zip(s.nodes()).enumerate() {
            let expected = Node {
                id: i as u32 + 1,
                parent: u32::from(i != 0),
                role,
                text: Text::new(text)?,
                clickable: role == Role::Button,
                ..Node::EMPTY
            };
            if *node != expected {
                return Err(Error::Policy);
            }
        }
        Ok(())
    }
}
