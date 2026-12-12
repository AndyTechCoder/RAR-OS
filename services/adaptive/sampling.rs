//! The trusted shell may lend the measured Lookout activity one fix.
//! No ticket exists while the person is considering the request. A single
//! reading consumes both scopes, including on a provider failure.
#![forbid(unsafe_code)]
use super::{
    super::{
        contract::view::{Answer, LocationList, Question},
        library,
    },
    Catalog, Error, Result, Rights, Scope, Store, mobile_error,
};

const DECISION_TICKS: u64 = 3000;
const READING_TICKS: u64 = 250;
pub(crate) const REQUEST: Question = Question {
    code: 49,
    names: LocationList::CoarseFine,
};

#[derive(Clone, Copy, Default, Eq, PartialEq)]
pub(super) enum Loan {
    #[default]
    Idle,
    Waiting {
        epoch: u64,
        deadline: u64,
    },
    Reading,
}

impl<S: Store> Catalog<S> {
    pub(crate) fn ask_location(&mut self, id: u64, epoch: u64) -> Result<u64> {
        let live = self.visible(id)?;
        if epoch == 0
            || !library::lookout(live.selection)
            || live.ceiling != Rights::VIEW
            || live.loan != Loan::Idle
            || self.pending.is_some()
        {
            return Err(Error::Denied);
        }
        let deadline = live.until.min(self.now.saturating_add(DECISION_TICKS));
        self.focus(id, false)?;
        if self.now >= deadline {
            return Err(Error::Revoked);
        }
        self.live.as_mut().ok_or(Error::Stale)?.loan = Loan::Waiting { epoch, deadline };
        Ok(deadline)
    }

    pub(crate) fn location_waiting(&mut self, id: u64, epoch: u64, deadline: u64) -> Result<()> {
        let live = self.current(id)?;
        if live.loan != (Loan::Waiting { epoch, deadline })
            || live.ceiling != Rights::VIEW
            || self.pending.is_some()
        {
            return Err(Error::Stale);
        }
        Ok(())
    }

    /// Expiry is measured again at the authority, including the last
    /// interval after input and before restoring focus.
    pub(crate) fn answer_location(
        &mut self,
        id: u64,
        epoch: u64,
        deadline: u64,
        answer: Answer,
    ) -> Result<Answer> {
        self.location_waiting(id, epoch, deadline)?;
        if answer == Answer::Current {
            return Err(Error::Denied);
        }
        self.focus(id, true)?;
        let actor = self.visible(id)?;
        if self.now >= deadline {
            return Ok(Answer::Cancel);
        }
        let rights = answer.approved(REQUEST.names)?;
        if rights == Rights::NONE {
            return Ok(answer);
        }
        if !actor.selection.release.request.allows(rights) || !rights.allows(Rights::COARSE) {
            return Err(Error::Denied);
        }
        let until = actor.until.min(self.now.saturating_add(READING_TICKS));
        let mut tickets = actor.tickets;
        // On a partial grant failure retire the whole incarnation. No
        // later request can observe the successfully issued first ticket.
        for (right, scope) in [
            (Rights::COARSE, Scope::Approximate),
            (Rights::PRECISE, Scope::Precise),
        ] {
            if rights.allows(right) {
                match self.broker.consent(self.now, actor.actor, scope, until, 1) {
                    Ok(ticket) => tickets[scope.index()] = Some(ticket),
                    Err(e) => {
                        self.lock();
                        return Err(mobile_error(e));
                    }
                }
            }
        }
        let app = self.live.as_mut().ok_or(Error::Stale)?;
        app.loan = Loan::Reading;
        app.tickets = tickets;
        app.ceiling = app.ceiling.with(rights);
        Ok(answer)
    }

    pub(crate) fn end_reading(&mut self, id: u64) -> Result<()> {
        if self.current(id)?.loan == Loan::Reading {
            self.revoke(id, REQUEST.names.requested())?;
        }
        Ok(())
    }
}
