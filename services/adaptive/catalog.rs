//! Trusted app catalog and transactional bridge. The optional worker
//! never owns this state or receives an Actor, account or Ticket.
#![forbid(unsafe_code)]
use super::{
    connected::{
        broker::{Actor, Broker, Delivered, Origin as Family, Package},
        keys::digest,
        mobile::{self, Mobile, Notice, Position, Scope, Ticket},
    },
    contract::{
        bridge::{Bridge, Fix, Opening, Release, Route, Unsupported},
        storage::{Files, SNAPSHOT},
        types::{Digest, Error, Origin, Result, Rights},
    },
};

#[path = "sampling.rs"]
mod sampling;
use sampling::Loan;
pub(crate) use sampling::REQUEST;

pub const MAX_RECORD: usize = 128 + SNAPSHOT;

pub trait Store {
    /// The borrowed record is immutable until the next exclusive publish.
    fn record(&self, key: &Digest) -> Result<Option<&[u8]>>;
    /// Compare complete record identity before the write. A failed publish
    /// with any chance of having reached storage returns Uncertain.
    fn publish(&mut self, key: &Digest, old: Option<Digest>, new: &[u8]) -> Result<()>;
}

fn mobile_error(value: mobile::Error) -> Error {
    use mobile::Error::*;
    match value {
        Denied | Exhausted | Expired => Error::Denied,
        Offline | Unavailable => Error::Offline,
        Background | Stale | Locked | Clock | Cancelled => Error::Revoked,
        Capacity | Busy => Error::Budget,
        Invalid => Error::Format,
        Authentication => Error::Signature,
    }
}

fn identity(release: &Release) -> Result<Package> {
    release.validate()?;
    let (kind, allowed) = match release.origin {
        Origin::Linux => (
            Family::Linux,
            Rights::VIEW.with(Rights::PROCESS).with(Rights::DOCUMENT),
        ),
        Origin::Android => (
            Family::Android,
            Rights::VIEW
                .with(Rights::DOCUMENT)
                .with(Rights::COARSE)
                .with(Rights::PRECISE)
                .with(Rights::NOTIFY),
        ),
        Origin::Native => return Err(Error::Policy),
    };
    if !allowed.allows(release.request) {
        return Err(Error::Policy);
    }
    Package::new(kind, &release.issuer, release.name.as_str()).map_err(mobile_error)
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub struct Choice {
    pub release: Release,
    pub route: Route,
}

impl Choice {
    fn validate(self) -> Result<Package> {
        let kind = self.release.origin;
        match self.route {
            Route::Direct | Route::Adapted => (),
            Route::Fallback(Unsupported::DeviceControl) if kind == Origin::Linux => (),
            Route::Fallback(Unsupported::ProgressIndicator) if kind == Origin::Android => (),
            _ => return Err(Error::Policy),
        }
        identity(&self.release)
    }
}

#[derive(Clone, Copy)]
pub enum Selection<Native> {
    Native(Native),
    Worker(Choice),
}

/// Avoid parsing foreign bytes, preparing plans or touching storage when
/// the trusted resolver already has a matching local app.
pub fn select<N>(
    native: Option<N>,
    permitted: bool,
    foreign: impl FnOnce() -> Result<Choice>,
) -> Result<Selection<N>> {
    if let Some(handler) = native {
        return Ok(Selection::Native(handler));
    }
    if !permitted {
        return Err(Error::Denied);
    }
    let choice = foreign()?;
    choice.validate()?;
    Ok(Selection::Worker(choice))
}

struct Stored {
    version: u32,
    request: Rights,
    source: Digest,
    revision: u64,
    files: Files,
}
impl Stored {
    fn parse(raw: &[u8], key: &Digest, package: Package, origin: Origin) -> Result<Self> {
        if raw.len() < 130
            || raw.len() > MAX_RECORD
            || &raw[..8] != b"RARAPP00"
            || &raw[8..40] != key
            || raw[40..72] != package.digest()
            || raw[110] != origin.tag()
            || raw[111] != 0
            || raw[124..128] != [0; 4]
            || u32::from_le_bytes(raw[120..124].try_into().unwrap()) as usize != raw.len() - 128
        {
            return Err(Error::Integrity);
        }
        let request = Rights::parse(u16::from_le_bytes(raw[108..110].try_into().unwrap()))?;
        let version = u32::from_le_bytes(raw[104..108].try_into().unwrap());
        let revision = u64::from_le_bytes(raw[112..120].try_into().unwrap());
        let source = raw[72..104].try_into().unwrap();
        if version == 0 || revision == 0 || !request.allows(Rights::VIEW) || source == [0; 32] {
            return Err(Error::Integrity);
        }
        Ok(Self {
            version,
            request,
            source,
            revision,
            files: Files::decode(&raw[128..])?,
        })
    }
    fn verify(&self, release: &Release) -> Result<()> {
        if self.version > release.version {
            return Err(Error::Rollback);
        }
        if self.version == release.version
            && (self.request != release.request || self.source != release.source)
        {
            return Err(Error::Integrity);
        }
        Ok(())
    }
}
fn save(
    storage: &mut impl Store,
    app: &Release,
    key: &Digest,
    package: Package,
    old: Option<Digest>,
    revision: u64,
    files: &Files,
) -> Result<Digest> {
    let mut out = [0; MAX_RECORD];
    let n = files.encode(&mut out[128..])?;
    out[..8].copy_from_slice(b"RARAPP00");
    out[8..40].copy_from_slice(key);
    out[40..72].copy_from_slice(&package.digest());
    out[72..104].copy_from_slice(&app.source);
    out[104..108].copy_from_slice(&app.version.to_le_bytes());
    out[108..110].copy_from_slice(&app.request.bits().to_le_bytes());
    out[110] = app.origin.tag();
    out[112..120].copy_from_slice(&revision.to_le_bytes());
    out[120..124].copy_from_slice(&(n as u32).to_le_bytes());
    let record = &out[..128 + n];
    let result = storage.publish(key, old, record).map(|_| digest(&[record]));
    out.fill(0);
    core::hint::black_box(&out);
    result
}

#[derive(Clone, Copy)]
pub enum Consent {
    Launch {
        rights: Rights,
        until: u64,
        uses: u32,
    },
    Update {
        current: u64,
        retain: Rights,
    },
}

#[derive(Clone, Copy)]
struct Pending {
    selection: Choice,
    consent: Consent,
    key: Digest,
    package: Package,
}

#[derive(Clone, Copy)]
struct Active {
    id: u64,
    selection: Choice,
    actor: Actor,
    key: Digest,
    package: Package,
    record: Digest,
    ceiling: Rights,
    until: u64,
    revision: u64,
    tickets: [Option<Ticket>; 5],
    writes: u16,
    loan: Loan,
}
const MOBILE: [(Rights, Scope); 3] = [
    (Rights::COARSE, Scope::Approximate),
    (Rights::PRECISE, Scope::Precise),
    (Rights::NOTIFY, Scope::Notify),
];

// There is one trusted workspace image per boot. Its writable data lives
// across account locks, volume remounts and replacement Catalog values.
// Only the number is shared. No application data uses this atomic as a lock.
static NEXT: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(1);
fn reserve() -> Result<u64> {
    use core::sync::atomic::Ordering::Relaxed;
    let mut n = NEXT.load(Relaxed);
    loop {
        let next = n.checked_add(1).ok_or(Error::Budget)?;
        match NEXT.compare_exchange_weak(n, next, Relaxed, Relaxed) {
            Ok(_) => return Ok(n),
            Err(actual) => n = actual,
        }
    }
}

pub struct Catalog<S> {
    store: S,
    broker: Broker,
    now: u64,
    clock: Option<fn() -> u64>,
    live: Option<Active>,
    pending: Option<Pending>,
    frozen: bool,
}

impl<S: Store> Catalog<S> {
    pub fn new(store: S, broker: Broker, now: u64) -> Self {
        Self {
            store,
            broker,
            now,
            clock: None,
            live: None,
            pending: None,
            frozen: false,
        }
    }
    /// Board composition samples trusted ticks again after any durable write.
    pub fn with_clock(mut self, clock: fn() -> u64) -> Self {
        self.clock = Some(clock);
        self
    }
    pub fn frozen(&self) -> bool {
        self.frozen
    }
    pub fn store(&self) -> &S {
        &self.store
    }
    pub fn into_store(mut self) -> S {
        self.lock();
        self.store
    }
    pub fn invocation(&self) -> Option<u64> {
        self.live.map(|v| v.id)
    }
    pub fn time(&mut self, now: u64) -> Result<()> {
        if now < self.now {
            self.freeze();
            return Err(Error::Revoked);
        }
        if self.frozen {
            return Err(Error::Uncertain);
        }
        self.now = now;
        if let Some(live) = self.live.filter(|app| now >= app.until) {
            self.close(live.id);
        }
        if self.pending.is_some_and(|p| match p.consent {
            Consent::Launch { until, .. } => now >= until,
            Consent::Update { current, .. } => self.invocation() != Some(current),
        }) {
            self.cancel();
        }
        Ok(())
    }
    pub fn lock(&mut self) {
        self.pending = None;
        self.live = None;
        self.broker.lock();
    }
    fn freeze(&mut self) {
        self.lock();
        self.frozen = true;
    }
    fn ready(&mut self) -> Result<()> {
        self.time(self.clock.map_or(self.now, |clock| clock()))
    }
    pub fn session(&self) -> Option<(usize, u64)> {
        self.broker.session()
    }
    pub fn account(&mut self, slot: usize) -> Result<()> {
        self.ready()?;
        self.lock();
        self.broker.activate(self.now, slot).map_err(mobile_error)
    }
    pub fn fix(&mut self, position: Option<Position>) -> Result<()> {
        self.ready()?;
        self.broker
            .set_fix(self.now, position)
            .map_err(mobile_error)
    }
    fn current(&mut self, id: u64) -> Result<Active> {
        self.ready()?;
        self.live.filter(|a| a.id == id).ok_or(Error::Stale)
    }
    // A background lease permits private cleanup and lifecycle delivery.
    // Display, activation, mobile and notice delivery require separate focus.
    pub fn consented(&mut self, id: u64) -> Result<Rights> {
        Ok(self.current(id)?.ceiling)
    }
    pub fn focus(&mut self, id: u64, visible: bool) -> Result<()> {
        if self
            .live
            .is_some_and(|a| a.id == id && a.loan == Loan::Reading)
        {
            self.end_reading(id)?;
        }
        let app = self.current(id)?;
        self.live.as_mut().ok_or(Error::Stale)?.loan = Loan::Idle;
        self.broker
            .focus(self.now, visible.then_some(app.actor))
            .map_err(mobile_error)?;
        if !visible {
            self.cancel();
        }
        Ok(())
    }
    fn visible(&mut self, id: u64) -> Result<Active> {
        let app = self.current(id)?;
        self.broker
            .require_foreground(self.now, app.actor)
            .map_err(mobile_error)?;
        Ok(app)
    }
    /// Only the trusted launcher may look up an installed version. Bind
    /// the read to the current account and the verified publisher. A fresh
    /// launch will verify the exact release again, including its digest.
    pub fn installed(&mut self, selection: Choice) -> Result<Option<u32>> {
        self.ready()?;
        let package = selection.validate()?;
        let key = self
            .broker
            .storage_key(self.now, package)
            .map_err(mobile_error)?;
        let version = self
            .store
            .record(&key)?
            .map(|record| {
                Stored::parse(record, &key, package, selection.release.origin).map(|s| s.version)
            })
            .transpose()?;
        self.ready()?;
        Ok(version)
    }
    pub fn approve(&mut self, selection: Choice, consent: Consent) -> Result<()> {
        self.ready()?;
        if self.pending.is_some() {
            return Err(Error::State);
        }
        let package = selection.validate()?;
        if super::library::lookout(selection)
            && !matches!(
                consent,
                Consent::Launch {
                    rights: Rights::VIEW,
                    ..
                }
            )
        {
            return Err(Error::Denied);
        }
        let key = self
            .broker
            .storage_key(self.now, package)
            .map_err(mobile_error)?;
        let rights = match consent {
            Consent::Launch {
                rights,
                until,
                uses,
            } => {
                if self.live.is_some() {
                    return Err(Error::State);
                }
                if until <= self.now || until - self.now > 8640000 || !(1..=65535).contains(&uses) {
                    return Err(Error::Policy);
                }
                rights
            }
            Consent::Update { current, retain } => {
                let old = self.visible(current)?;
                if old.key != key || old.package != package {
                    return Err(Error::Signature);
                }
                if old.selection.release.version >= selection.release.version {
                    return Err(Error::Rollback);
                }
                if !old.ceiling.allows(retain) {
                    return Err(Error::Denied);
                }
                retain
            }
        };
        if !selection.release.request.allows(rights) || !rights.allows(Rights::VIEW) {
            return Err(Error::Denied);
        }
        self.pending = Some(Pending {
            selection,
            consent,
            key,
            package,
        });
        Ok(())
    }
    pub fn cancel(&mut self) {
        self.pending = None;
    }
    pub fn revoke(&mut self, id: u64, rights: Rights) -> Result<()> {
        let app = self.current(id)?;
        // External withdrawal also invalidates a still-unanswered
        // request. A one-reading loan cannot survive a partial revoke.
        let rights = if app.loan == Loan::Reading {
            rights.with(REQUEST.names.requested())
        } else {
            rights
        };
        // A worker may already hold plaintext from its private snapshot.
        // Retire the lease on withdrawal, including when suspended. Merely
        // denying subsequent file calls would leave cached output visible.
        if rights.allows(Rights::VIEW)
            || rights.allows(Rights::DOCUMENT) && app.ceiling.allows(Rights::DOCUMENT)
        {
            self.close(id);
            return Ok(());
        }
        for (right, scope) in MOBILE {
            if rights.allows(right) {
                self.broker
                    .revoke(self.now, app.actor, scope)
                    .map_err(mobile_error)?;
            }
        }
        let live = self.live.as_mut().ok_or(Error::Stale)?;
        for (right, scope) in MOBILE {
            if rights.allows(right) {
                live.tickets[scope.index()] = None;
            }
        }
        live.loan = Loan::Idle;
        live.ceiling = live.ceiling.without(rights);
        Ok(())
    }
    pub fn notice(&mut self, id: u64) -> Result<Option<Delivered>> {
        let live = self.visible(id)?;
        let next = self.broker.deliver(self.now).map_err(mobile_error)?;
        if next.as_ref().is_some_and(|n| n.actor != live.actor) {
            return Err(Error::Stale);
        }
        Ok(next)
    }
}

impl<S: Store> Catalog<S> {
    /// A trusted shell may validate its registered document schema against
    /// the actual record before advancing the installation floor. The callback
    /// runs locally, never in the guest program or across the mailbox.
    pub(crate) fn open_checked(
        &mut self,
        release: &Release,
        route: Route,
        prepare: impl FnOnce(Choice, &Files, Rights) -> Result<()>,
    ) -> Result<Opening> {
        self.ready()?;
        let pending = self.pending.take().ok_or(Error::Denied)?;
        if *release != pending.selection.release || route != pending.selection.route {
            return Err(Error::Policy);
        }
        let Pending {
            selection,
            consent,
            key,
            package,
        } = pending;
        let app = selection.release;
        if self
            .broker
            .storage_key(self.now, package)
            .map_err(mobile_error)?
            != key
        {
            return Err(Error::Stale);
        }
        let counter = reserve()?;
        let previous = self.store.record(&key)?;
        let hash = previous.map(|r| digest(&[r]));
        let (version, revision, mut files) = if let Some(raw) = previous {
            let stored = Stored::parse(raw, &key, package, app.origin)?;
            stored.verify(&app)?;
            (stored.version, stored.revision, stored.files)
        } else {
            (0, 0, Files::EMPTY)
        };
        // Revalidate at use. Cancellation, writes and permission changes
        // can intervene between proposal and authenticated worker open.
        // A slow authenticated read or decode may outlast the proposal.
        // Re-sample before returning a snapshot or starting an install.
        self.ready()?;
        let (prior, rights, until) = match consent {
            Consent::Launch { rights, until, .. } => {
                if self.live.is_some() || self.now >= until {
                    return Err(Error::Stale);
                }
                (None, rights, until)
            }
            Consent::Update { current, retain } => {
                let old = self.visible(current)?;
                if old.key != key
                    || old.package != package
                    || !old.ceiling.allows(retain)
                    || Some(old.record) != hash
                    || old.revision != revision
                    || old.selection.release.version != version
                    || app.version <= version
                {
                    return Err(Error::Stale);
                }
                (Some(old), retain, old.until)
            }
        };
        prepare(selection, &files, rights)?;
        self.ready()?;
        if self.now >= until {
            return Err(Error::Revoked);
        }
        let (revision, record) = if app.version == version {
            (revision, hash.ok_or(Error::Integrity)?)
        } else {
            let next = revision.checked_add(1).ok_or(Error::Budget)?;
            let published = save(&mut self.store, &app, &key, package, hash, next, &files);
            if published == Err(Error::Uncertain) {
                self.freeze();
            }
            let receipt = published?;
            // The persisted version is authoritative even if a slow commit
            // outlasted consent. Never install or restore the older actor.
            self.ready()?;
            if self.now >= until {
                return Err(Error::Revoked);
            }
            (next, receipt)
        };
        let mut install = || -> Result<(Actor, [Option<Ticket>; 5])> {
            if let Some(old) = prior {
                let mut keep = [false; 5];
                for (right, scope) in MOBILE {
                    keep[scope.index()] = rights.allows(right);
                }
                return self
                    .broker
                    .activate_update(self.now, old.actor, package, app.version.into(), keep)
                    .map_err(mobile_error);
            }
            let Consent::Launch { uses, .. } = consent else {
                return Err(Error::Policy);
            };
            let actor = self
                .broker
                .launch(self.now, package, app.version.into())
                .map_err(mobile_error)?;
            self.broker
                .focus(self.now, Some(actor))
                .map_err(mobile_error)?;
            let mut tickets = [None; 5];
            for (right, scope) in MOBILE {
                if rights.allows(right) {
                    tickets[scope.index()] = Some(
                        self.broker
                            .consent(self.now, actor, scope, until, uses)
                            .map_err(mobile_error)?,
                    );
                }
            }
            Ok((actor, tickets))
        };
        let (actor, tickets) = match install() {
            Ok(value) => value,
            Err(e) => {
                self.lock();
                return Err(e);
            }
        };
        let mut ceiling = rights;
        for (right, scope) in MOBILE {
            if tickets[scope.index()].is_none() {
                ceiling = ceiling.without(right);
            }
        }
        self.live = Some(Active {
            id: counter,
            actor,
            selection,
            key,
            package,
            record,
            ceiling,
            until,
            revision,
            tickets,
            writes: 0,
            loan: Loan::Idle,
        });
        self.ready()?;
        if self.invocation() != Some(counter) {
            return Err(Error::Revoked);
        }
        if !ceiling.allows(Rights::DOCUMENT) {
            files.clear();
        }
        Ok(Opening {
            invocation: counter,
            revision,
            ceiling,
            files,
        })
    }
    pub fn can_display(&mut self, id: u64, route: Route) -> Result<()> {
        let app = self.visible(id)?;
        if app.selection.route != route {
            return Err(Error::Policy);
        }
        Ok(())
    }
}

impl<S: Store> Bridge for Catalog<S> {
    fn open(&mut self, release: &Release, route: Route) -> Result<Opening> {
        self.open_checked(release, route, |_, _, _| Ok(()))
    }
    fn check(&mut self, id: u64, rights: Rights) -> Result<()> {
        let app = self.current(id)?;
        if !app.ceiling.allows(rights) {
            return Err(Error::Denied);
        }
        for (right, scope) in MOBILE {
            if rights.allows(right) {
                let ticket = app.tickets[scope.index()].ok_or(Error::Denied)?;
                self.broker
                    .available(self.now, app.actor, scope, ticket)
                    .map_err(|failure| match failure {
                        mobile::Error::Background => Error::Denied,
                        other => mobile_error(other),
                    })?;
            }
        }
        Ok(())
    }
    fn commit(&mut self, id: u64, before: u64, files: &Files) -> Result<u64> {
        self.check(id, Rights::DOCUMENT)?;
        let app = self.current(id)?;
        if before != app.revision {
            return Err(Error::Stale);
        }
        if app.writes >= 512 {
            self.close(id);
            return Err(Error::Budget);
        }
        self.live.as_mut().ok_or(Error::Stale)?.writes += 1;
        let next = before.checked_add(1).ok_or(Error::Budget)?;
        let saved = save(
            &mut self.store,
            &app.selection.release,
            &app.key,
            app.package,
            Some(app.record),
            next,
            files,
        );
        if saved == Err(Error::Uncertain) {
            self.freeze();
        }
        let record = saved?;
        self.ready()?;
        // Expiry during the write suppresses the receipt. No retry is safe.
        let live = self
            .live
            .as_mut()
            .filter(|a| a.id == id)
            .ok_or(Error::Revoked)?;
        live.revision = next;
        live.record = record;
        Ok(next)
    }
    fn position(&mut self, id: u64, precise: bool) -> Result<Fix> {
        let (right, scope) = if precise {
            (Rights::PRECISE, Scope::Precise)
        } else {
            (Rights::COARSE, Scope::Approximate)
        };
        self.check(id, right)?;
        let app = self.current(id)?;
        let ticket = app.tickets[scope.index()].ok_or(Error::Denied)?;
        let result = self
            .broker
            .view(self.now, app.actor)
            .and_then(|view| view.position(ticket, precise))
            .map_err(mobile_error);
        if app.loan == Loan::Reading {
            self.end_reading(id)?;
        }
        let p = result?;
        Ok(Fix {
            lat_e7: p.lat_e7,
            lon_e7: p.lon_e7,
            accuracy_m: p.accuracy_m,
            measured: p.measured,
        })
    }
    fn notify(&mut self, id: u64, notice: u32, title: &str, body: &str) -> Result<()> {
        self.check(id, Rights::NOTIFY)?;
        let app = self.current(id)?;
        let ticket = app.tickets[Scope::Notify.index()].ok_or(Error::Denied)?;
        let item = Notice {
            id: notice,
            title,
            body,
            at: self.now,
            until: self.now.saturating_add(3000).min(app.until),
        };
        self.broker
            .view(self.now, app.actor)
            .map_err(mobile_error)?
            .notify(ticket, item)
            .map_err(mobile_error)
    }
    fn close(&mut self, id: u64) {
        if let Some(app) = self.live.filter(|a| a.id == id) {
            self.live = None;
            self.pending = None;
            if self.broker.retire(self.now, app.actor).is_err() {
                self.lock();
            }
        }
    }
}
