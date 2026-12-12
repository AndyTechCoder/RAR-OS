//! Scripted, per-test service double. Real broker tests live separately.
use super::{Error, Result, Rights, bridge::*, storage::Files};
use core::cell::Cell;

pub struct Host<'a> {
    pub ceiling: &'a Cell<Rights>,
    pub revision: u64,
    pub invocation: u64,
    pub files: Files,
    pub opened: Vec<(Release, Route)>,
    pub closed: Vec<u64>,
    pub writes: Vec<(u64, u64)>,
    pub notices: Vec<(u32, String, String)>,
    pub locations: usize,
    pub fault: Option<Result<u64>>,
    pub offline: bool,
    pub deny_after: Option<usize>,
}
impl<'a> Host<'a> {
    pub fn new(ceiling: &'a Cell<Rights>) -> Self {
        Self {
            ceiling,
            revision: 1,
            invocation: 0,
            files: Files::EMPTY,
            opened: vec![],
            closed: vec![],
            writes: vec![],
            locations: 0,
            notices: vec![],
            fault: None,
            offline: false,
            deny_after: None,
        }
    }
}
impl Bridge for Host<'_> {
    fn open(&mut self, app: &Release, route: Route) -> Result<Opening> {
        self.invocation += 1;
        self.opened.push((*app, route));
        let ceiling = self.ceiling.get().intersect(app.request);
        let files = if ceiling.allows(Rights::DOCUMENT) {
            self.files.clone()
        } else {
            Files::EMPTY
        };
        Ok(Opening {
            invocation: self.invocation,
            ceiling,
            revision: self.revision,
            files,
        })
    }
    fn close(&mut self, id: u64) {
        assert!(!self.closed.contains(&id));
        self.closed.push(id);
    }
    fn check(&mut self, id: u64, ask: Rights) -> Result<()> {
        if ask == Rights::VIEW {
            if let Some(n) = &mut self.deny_after {
                if *n == 0 {
                    return Err(Error::Denied);
                }
                *n -= 1;
            }
        }
        if id != self.invocation || self.closed.contains(&id) {
            return Err(Error::Stale);
        }
        if !self.ceiling.get().allows(Rights::VIEW) {
            return Err(Error::Revoked);
        }
        if !self.ceiling.get().allows(ask) {
            return Err(Error::Denied);
        }
        Ok(())
    }
    fn commit(&mut self, id: u64, before: u64, files: &Files) -> Result<u64> {
        self.check(id, Rights::DOCUMENT)?;
        if before != self.revision {
            return Err(Error::Stale);
        }
        self.writes.push((id, before));
        if let Some(result) = self.fault {
            return result;
        }
        self.files = files.clone();
        self.revision += 1;
        Ok(self.revision)
    }
    fn notify(&mut self, id: u64, notice: u32, title: &str, body: &str) -> Result<()> {
        self.check(id, Rights::NOTIFY)?;
        self.notices
            .push((notice, title.to_owned(), body.to_owned()));
        Ok(())
    }
    fn position(&mut self, id: u64, precise: bool) -> Result<Fix> {
        self.check(
            id,
            if precise {
                Rights::PRECISE
            } else {
                Rights::COARSE
            },
        )?;
        self.locations += 1;
        if self.offline {
            return Err(Error::Offline);
        }
        Ok(Fix {
            lat_e7: 521000000,
            lon_e7: 47000000,
            accuracy_m: 20000,
            measured: 25,
        })
    }
}
