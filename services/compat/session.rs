//! A single application invocation. Route selection is a pure operation
//! over a fully verified input. Nothing at the effect boundary can replan.
#![forbid(unsafe_code)]
use super::{
    Error, Result, Rights,
    bridge::{Bridge, Fix, Opening, Preference, Release, Route, Unsupported},
    storage::Files,
};

pub fn choose(
    native_available: bool,
    approved: bool,
    preference: Preference,
    unsupported: Option<Unsupported>,
) -> Result<Route> {
    if !approved {
        return Err(Error::Denied);
    }
    if native_available {
        return Ok(Route::Native);
    }
    match (preference, unsupported) {
        (Preference::Direct, _) => Ok(Route::Direct),
        (_, None) => Ok(Route::Adapted),
        (Preference::Automatic, Some(reason)) => Ok(Route::Fallback(reason)),
        (Preference::RequireAdaptation, Some(_)) => Err(Error::Unsupported),
    }
}

pub struct Session<'a> {
    bridge: &'a mut dyn Bridge,
    lease: Opening,
    declared: Rights,
    route: Route,
    open: bool,
    dirty: bool,
    mobile_visible: bool,
    writes: u32,
    batch_writes: u32,
}
impl Drop for Session<'_> {
    fn drop(&mut self) {
        self.close();
    }
}
impl<'a> Session<'a> {
    pub(crate) fn begin(
        bridge: &'a mut dyn Bridge,
        release: &Release,
        route: Route,
    ) -> Result<Self> {
        release.validate()?;
        if route == Route::Native {
            return Err(Error::Policy);
        }
        let lease = bridge.open(release, route)?;
        let mut value = Self {
            bridge,
            lease,
            declared: release.request,
            route,
            open: true,
            dirty: false,
            mobile_visible: true,
            writes: 0,
            batch_writes: 0,
        };
        let active = value.lease.ceiling;
        if value.lease.invocation == 0
            || value.lease.revision == 0
            || !release.request.allows(active)
            || !active.allows(Rights::DOCUMENT) && !value.lease.files.is_empty()
        {
            return Err(Error::Policy);
        }
        value.check(Rights::VIEW)?;
        Ok(value)
    }
    pub fn route(&self) -> Route {
        self.route
    }
    pub fn revision(&self) -> u64 {
        self.lease.revision
    }
    pub fn invocation(&self) -> u64 {
        self.lease.invocation
    }
    pub fn close(&mut self) {
        if self.open {
            self.open = false;
            self.dirty = false;
            self.lease.files.clear();
            self.bridge.close(self.lease.invocation);
            self.lease.ceiling = Rights::NONE;
        }
    }
    pub(crate) fn batch(&mut self) {
        self.batch_writes = 0;
    }
    pub(crate) fn writes(&self) -> u32 {
        self.writes
    }
    // A worker may further restrict authority. Only trusted focus can grant it.
    pub(crate) fn mobile_visible(&mut self, visible: bool) {
        self.mobile_visible = visible;
    }
    pub fn active(&self) -> bool {
        self.open
    }
    pub fn check(&mut self, requested: Rights) -> Result<()> {
        if !self.open {
            return Err(Error::Closed);
        }
        let mobile = Rights::NOTIFY
            .with(Rights::COARSE)
            .with(Rights::PRECISE)
            .with(Rights::IDENTITY);
        if !self.lease.ceiling.allows(requested)
            || !self.mobile_visible && requested.intersect(mobile) != Rights::NONE
        {
            return Err(Error::Denied);
        }
        let result = self.bridge.check(self.lease.invocation, requested);
        if matches!(result,Err(e) if requested==Rights::VIEW||e!=Error::Denied) {
            self.close();
        }
        result
    }
    // A user response is only a claim until the trusted broker confirms
    // the exact invocation and both scopes. Never refresh other rights.
    pub(crate) fn confirm_location(&mut self, rights: Rights) -> Result<()> {
        if !self.open
            || !self.mobile_visible
            || !self.declared.allows(rights)
            || !rights.allows(Rights::COARSE)
            || !Rights::COARSE.with(Rights::PRECISE).allows(rights)
        {
            return Err(Error::Denied);
        }
        self.bridge.check(self.lease.invocation, rights)?;
        self.lease.ceiling = self.lease.ceiling.with(rights);
        Ok(())
    }
    pub fn allowed(&mut self, right: Rights) -> Result<bool> {
        match self.check(right) {
            Ok(()) => Ok(true),
            Err(Error::Denied) if self.open => Ok(false),
            Err(e) => Err(e),
        }
    }
    pub(crate) fn files(&self) -> &Files {
        &self.lease.files
    }
    pub(crate) fn change(&mut self) -> &mut Files {
        self.dirty = true;
        &mut self.lease.files
    }
    pub fn flush(&mut self) -> Result<()> {
        if !self.open {
            return Err(Error::Closed);
        }
        if !self.dirty {
            return Ok(());
        }
        if self.batch_writes >= 2 || self.writes >= 512 {
            self.close();
            return Err(Error::Budget);
        }
        self.batch_writes += 1;
        self.writes += 1;
        self.check(Rights::DOCUMENT)?;
        let before = self.lease.revision;
        let next = before.checked_add(1).ok_or(Error::Budget)?;
        match self
            .bridge
            .commit(self.lease.invocation, before, &self.lease.files)
        {
            Ok(value) if value == next => {
                self.lease.revision = next;
                self.dirty = false;
                Ok(())
            }
            other => {
                self.close();
                Err(other.err().unwrap_or(Error::Uncertain))
            }
        }
    }
    pub fn position(&mut self, precise: bool) -> Result<Fix> {
        self.check(if precise {
            Rights::PRECISE
        } else {
            Rights::COARSE
        })?;
        let value = self.bridge.position(self.lease.invocation, precise);
        if matches!(value,Err(e) if !matches!(e,Error::Denied|Error::Offline)) {
            self.close();
        }
        value
    }
    pub fn notify(&mut self, id: u32, title: &str, body: &str) -> Result<()> {
        self.check(Rights::NOTIFY)?;
        if id == 0 || title.trim().is_empty() || title.len() > 64 || body.len() > 192 {
            return Err(Error::Bounds);
        }
        let value = self.bridge.notify(self.lease.invocation, id, title, body);
        if matches!(value,Err(e) if !matches!(e,Error::Denied|Error::Offline)) {
            self.close();
        }
        value
    }
}
