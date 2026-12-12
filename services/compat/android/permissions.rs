//! The submitted names are copied to a closed enum. The caller can
//! change or discard its array without changing the pending decision.
#![forbid(unsafe_code)]
use super::{
    super::{
        Error, Result, Rights, Text,
        dex::{INTS_TYPE, STRINGS_TYPE},
        view::{Answer, LocationList, Phase, Question},
    },
    Activity,
    api::Life,
};

const COARSE: &str = "android.permission.ACCESS_COARSE_LOCATION";
const PRECISE: &str = "android.permission.ACCESS_FINE_LOCATION";

fn names(request: LocationList) -> &'static [(&'static str, Rights)] {
    match request {
        LocationList::Coarse => &[(COARSE, Rights::COARSE)],
        LocationList::CoarseFine => &[(COARSE, Rights::COARSE), (PRECISE, Rights::PRECISE)],
        LocationList::FineCoarse => &[(PRECISE, Rights::PRECISE), (COARSE, Rights::COARSE)],
    }
}

impl Activity<'_> {
    pub(super) fn request_location(&mut self, main: i32, handle: i32, code: i32) -> Result<()> {
        self.receiver(main)?;
        if !self.clicking
            || self.question.is_some()
            || self.event.is_some()
            || self.finishing
            || self.nav.outgoing.is_some()
            || self.app.links.detail.is_some()
            || self.screen.phase != Phase::Foreground
        {
            return Err(Error::State);
        }
        let code = u16::try_from(code).map_err(|_| Error::Bounds)?;
        let which = |id| -> Result<Rights> {
            Ok(match self.heap.text(id)?.as_str() {
                COARSE => Rights::COARSE,
                PRECISE => Rights::PRECISE,
                _ => return Err(Error::Denied),
            })
        };
        let list = match *self.heap.array(handle, Some(true))?.entries() {
            [a] if which(a)? == Rights::COARSE => LocationList::Coarse,
            [a, b] => match (which(a)?, which(b)?) {
                (Rights::COARSE, Rights::PRECISE) => LocationList::CoarseFine,
                (Rights::PRECISE, Rights::COARSE) => LocationList::FineCoarse,
                _ => return Err(Error::Denied),
            },
            _ => return Err(Error::Denied),
        };
        if !self.app.release.request.allows(list.requested()) {
            return Err(Error::Denied);
        }
        self.question = Some(Question { code, names: list });
        Ok(())
    }

    /// Available only after the click and pause have successfully returned.
    pub fn question(&self) -> Option<Question> {
        if self.screen.phase == Phase::Paused {
            self.question
        } else {
            None
        }
    }

    pub(super) fn permission_callback(&mut self, request: Question, answer: Answer) -> Result<()> {
        let grants = answer.approved(request.names)?;
        // The caller becomes visible to the broker before the callback.
        // The paused app has no running frame while a decision is pending.
        self.access.mobile_visible(true);
        if grants != Rights::NONE {
            self.access.confirm_location(grants)?;
        }
        let entries = if answer == Answer::Cancel {
            &[][..]
        } else {
            names(request.names)
        };
        let mut keys = [0; 2];
        let mut results = [0; 2];
        for (i, &(name, right)) in entries.iter().enumerate() {
            let allowed = self.access.allowed(right)?;
            if answer != Answer::Current && allowed != grants.allows(right) {
                return Err(Error::Policy);
            }
            keys[i] = self.string(Text::new(name)?, true)?;
            results[i] = if allowed { 0 } else { -1 };
        }
        let n = entries.len();
        let mut array = |descriptor, values: &[i32]| {
            let ty = self
                .app
                .dex
                .find_type(descriptor)
                .ok_or(Error::InvalidCode)?;
            self.heap
                .new_array(&self.app.dex, ty, n as i32, Some(&values[..n]))
        };
        let keys = array(STRINGS_TYPE, &keys)?;
        let results = array(INTS_TYPE, &results)?;
        self.callback(
            Life::Permissions,
            &[self.screen.main, i32::from(request.code), keys, results],
        )
    }
}
