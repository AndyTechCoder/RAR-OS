//! Trusted Notes action. The invitation is local UI state and never an
//! adapter grant. It stays with this one workspace until use or expiry.
#![forbid(unsafe_code)]
use super::{
    super::{
        sha256::sha256,
        share::{self, CopyOf, Review},
    },
    App, Failure, Life, Resulting, Tree, Workspace,
};

pub(super) struct Invitation {
    session: u64,
    instance: u64,
    epoch: u64,
    document: u32,
    version: u32,
    copy: CopyOf,
    last: u64,
    until: u64,
    requested: bool,
}

impl<'a> Workspace<'a> {
    fn candidate(&self) -> bool {
        self.app == App::Notes
            && self.instance(App::Notes).status == Life::Foreground
            && self.dialog.is_none()
            && !self.keyboard
            && !self.has_copy()
            && self.note.position().selection().is_empty()
            && !self.app_library
            && self.note_available()
            && !self.readonly
            && !self.dirty()
            && self.save_error.is_none()
    }
    /// The trusted native shell advertises the action for a saved note.
    /// Merely loading the Notes app, or an app-supplied text share, cannot.
    pub fn offer_nearby(&mut self, now: u64) -> Result<(), Failure> {
        if self.outgoing.is_some() || !self.candidate() {
            return Err(Failure::Busy);
        }
        let item = self.docs.get(self.note.document())?;
        if !share::valid_note(item.data) || item.data != self.note.text().as_bytes() {
            return Err(Failure::Unsupported);
        }
        let digest = sha256(item.data).map_err(|_| Failure::Exhausted)?;
        self.outgoing = Some(Invitation {
            session: self.session,
            instance: self.instance(App::Notes).id,
            epoch: self.seat.epoch(),
            document: item.id,
            version: item.version,
            copy: CopyOf::new(item.data.len() as u32, digest).map_err(|_| Failure::Unsupported)?,
            last: now,
            until: now.checked_add(500).ok_or(Failure::Exhausted)?,
            requested: false,
        });
        Ok(())
    }
    fn current_offer(&self, proposed: &Invitation) -> bool {
        self.session == proposed.session
            && self.instance(App::Notes).id == proposed.instance
            && self.seat.epoch() == proposed.epoch
            && self.note.document() == proposed.document
            && self.note.version() == proposed.version
            && self.candidate()
    }
    pub fn share_available(&self) -> bool {
        self.outgoing
            .as_ref()
            .is_some_and(|p| !p.requested && self.current_offer(p))
    }
    fn consume(&mut self, requested: bool, now: u64) -> Result<Invitation, Failure> {
        let choice = self.outgoing.take().ok_or(Failure::Unsupported)?;
        if choice.requested != requested
            || now < choice.last
            || now >= choice.until
            || !self.current_offer(&choice)
        {
            return Err(Failure::Busy);
        }
        let data = self.docs.get(choice.document)?.data;
        if self.note.text().as_bytes() != data || !choice.copy.matches(data) {
            return Err(Failure::Busy);
        }
        Ok(choice)
    }
    pub(super) fn request_share(&mut self, now: u64) -> Result<Resulting, Failure> {
        let mut offered = self.consume(false, now)?;
        offered.requested = true;
        offered.last = now;
        self.outgoing = Some(offered);
        Ok(Resulting::Nearby)
    }
    /// Complete an explicit Notes action and end this short-lived shell.
    /// On any failure return the workspace intact with no live invitation.
    /// A successful review is still awaiting a separate human decision.
    pub fn take_nearby(mut self, now: u64) -> Result<(Review, Tree<'a>, u32), Self> {
        let Ok(choice) = self.consume(true, now) else {
            return Err(self);
        };
        self.leave_surface();
        let Ok(review) = Review::from_notes(
            self.preferences,
            self.note.text().as_bytes(),
            self.seat,
            now,
        ) else {
            return Err(self);
        };
        Ok((review, self.docs, choice.document))
    }
}
