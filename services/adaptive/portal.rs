//! Native shell side of the optional service. Only this endpoint chooses a
//! package, approves authority, changes focus or grants a presentation slot.
#![forbid(unsafe_code)]
use super::{
    catalog::{Catalog, Choice, Consent, REQUEST, Store},
    contract::{
        bridge::{Bridge, Route},
        protocol::{
            Action, Channel, Command, Console, Item, Message, SCREEN_BYTES, Start, State, Stats,
        },
        types::{Error, Origin, Result, Rights},
        view::{Answer, Event, Input, Orientation, Phase, ShareText, Surface},
    },
    library,
};

const EXCHANGES: usize = 512;

#[path = "card.rs"]
mod card;
#[path = "lookout.rs"]
mod lookout;
#[path = "packing.rs"]
pub mod packing;
#[path = "trip.rs"]
mod trip;

// Retain one bounded guard for the lifetime of its invocation. The
// catalog authenticates the complete release before any lease is sent.
enum Checkpoint {
    Trip(trip::Editor),
    Card(card::Editor),
    Lookout(lookout::Observer),
    Packing(packing::Monitor),
}
impl Checkpoint {
    fn prepare(
        choice: Choice,
        files: &super::contract::storage::Files,
        rights: Rights,
    ) -> Result<Option<Self>> {
        if !rights.allows(Rights::DOCUMENT) && !files.is_empty() {
            // Check the private shape locally even on a view-only upgrade.
            // Never retain its data in the denied invocation's monitor.
            drop(Self::load(choice, files, choice.release.request)?);
            return Self::load(choice, &super::contract::storage::Files::EMPTY, rights);
        }
        Self::load(choice, files, rights)
    }
    fn load(
        choice: Choice,
        files: &super::contract::storage::Files,
        ceiling: Rights,
    ) -> Result<Option<Self>> {
        let r = choice.release;
        if library::packing(choice) {
            Ok(Some(Self::Packing(packing::Monitor::load(
                r.version,
                ceiling.allows(Rights::DOCUMENT),
                files,
            )?)))
        } else if library::lookout(choice) {
            Ok(Some(Self::Lookout(lookout::Observer::new()?)))
        } else if library::multiple(choice) {
            Ok(Some(Self::Trip(trip::Editor::load(
                r.name.as_str(),
                r.version,
                files,
            )?)))
        } else if r.origin == Origin::Android && r.name.as_str() == "org.example.card" {
            Ok(Some(Self::Card(card::Editor::load(files, r.version)?)))
        } else {
            Ok(None)
        }
    }
    fn dirty(&self) -> bool {
        match self {
            Self::Trip(editor) => editor.dirty(),
            Self::Card(editor) => editor.dirty(),
            Self::Packing(_) => false,
            Self::Lookout(_) => false,
        }
    }
    fn permits(
        &self,
        request: &Message<'_>,
        files: &super::contract::storage::Files,
        count: u32,
    ) -> bool {
        match self {
            Self::Trip(editor) => editor.permits(request, files, count),
            Self::Card(editor) => editor.permits(request, files, count),
            Self::Packing(e) => e.permits(request, files, count),
            Self::Lookout(_) => false,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Delivery {
    Visible,
    Hidden(Phase),
    Offer(Option<ShareText>),
    Prompt(u64),
    Finished,
    Refused(Error),
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Expect {
    Opening,
    View,
    Question,
    Answer(Answer),
    Hidden(Phase),
    Finish,
    Quiesce,
    Examine,
}

pub struct Picture {
    pub controls: Surface,
    pub stats: Stats,
    state: Option<State>,
    list: Option<packing::List>,
    output: [u8; 2048],
    errors: [u8; 1024],
    out: usize,
    err: usize,
    image: [u8; SCREEN_BYTES],
    frame: u64,
}
impl Picture {
    pub const EMPTY: Self = Self {
        controls: Surface::EMPTY,
        stats: Stats {
            instructions: 0,
            native: 0,
            calls: 0,
            translated: 0,
            peak: 0,
            revision: 0,
            timeline: None,
        },
        state: None,
        list: None,
        output: [0; 2048],
        errors: [0; 1024],
        out: 0,
        err: 0,
        image: [0; SCREEN_BYTES],
        frame: 0,
    };
    fn clear(&mut self) {
        self.output[..self.out].fill(0);
        self.errors[..self.err].fill(0);
        if self.frame > 0 {
            self.image.fill(0);
        }
        self.out = 0;
        self.err = 0;
        self.frame = 0;
        self.state = None;
        if let Some(list) = &mut self.list {
            for row in &mut list.rows {
                row.label.clear();
                row.checked = false;
            }
            core::hint::black_box(list);
        }
        self.list = None;
        self.controls = Surface::EMPTY;
        self.stats = Stats::default();
        core::hint::black_box(self);
    }
    fn terminal(&mut self, c: Console<'_>, stats: Stats) -> Result<()> {
        if c.stdout.len() > self.output.len()
            || c.stderr.len() > self.errors.len()
            || c.screen.is_some_and(|s| s.len() != SCREEN_BYTES)
            || (c.frame == 0) != c.screen.is_none()
        {
            return Err(Error::Bounds);
        }
        self.output[..c.stdout.len()].copy_from_slice(c.stdout);
        self.errors[..c.stderr.len()].copy_from_slice(c.stderr);
        self.out = c.stdout.len();
        self.err = c.stderr.len();
        self.frame = c.frame;
        if let Some(image) = c.screen {
            self.image.copy_from_slice(image);
        }
        self.state = Some(c.state);
        self.stats = stats;
        Ok(())
    }
    pub fn packing(&self) -> Option<&packing::List> {
        self.list.as_ref()
    }
    pub fn state(&self) -> Option<State> {
        self.state
    }
    pub fn stdout(&self) -> &[u8] {
        &self.output[..self.out]
    }
    pub fn stderr(&self) -> &[u8] {
        &self.errors[..self.err]
    }
    pub fn image(&self) -> Option<&[u8]> {
        (self.frame > 0).then_some(&self.image)
    }
    pub fn frame(&self) -> u64 {
        self.frame
    }
}
impl Drop for Picture {
    fn drop(&mut self) {
        self.clear();
    }
}

pub struct Portal<S, C> {
    gate: Catalog<S>,
    channel: C,
    current: Option<Choice>,
    id: u64,
    epoch: u64,
    revision: u64,
    phase: Phase,
    picture: Picture,
    checkpoint: Option<Checkpoint>,
    decision: Option<u64>,
    failed: bool,
    retired: bool,
    exchanges: u64,
}
impl<S: Store, C: Channel> Portal<S, C> {
    pub fn new(gate: Catalog<S>, channel: C) -> Self {
        Self {
            gate,
            channel,
            current: None,
            id: 0,
            epoch: 0,
            revision: 0,
            phase: Phase::Destroyed,
            picture: Picture::EMPTY,
            checkpoint: None,
            decision: None,
            failed: false,
            retired: false,
            exchanges: 0,
        }
    }
    pub fn catalog(&mut self) -> &mut Catalog<S> {
        &mut self.gate
    }
    pub fn session(&self) -> Option<(usize, u64)> {
        self.gate.session()
    }
    pub fn exchanges(&self) -> u64 {
        self.exchanges
    }
    pub fn failed(&self) -> bool {
        self.failed
    }
    pub fn selected(&self) -> Result<Choice> {
        self.current.ok_or(Error::Closed)
    }
    pub fn phase(&self) -> Phase {
        self.phase
    }
    pub fn command(&self, action: Action) -> Command {
        Command {
            invocation: self.id,
            epoch: self.epoch,
            action,
        }
    }
    // A layout hint only. Reading pixels and committing an upgrade still
    // require the live foreground grant through picture().
    pub(crate) fn waiting_for_line(&self) -> bool {
        self.phase == Phase::Foreground && self.picture.state == Some(State::Input)
    }
    pub(crate) fn sender_live(&self) -> bool {
        self.phase == Phase::Stopped && !self.failed && !self.retired && self.channel.peer_alive()
    }
    pub fn awaiting_location(&mut self, deadline: u64) -> Result<()> {
        if self.failed
            || self.retired
            || self.phase != Phase::Paused
            || !self.channel.peer_alive()
            || self.decision != Some(deadline)
            || !matches!(self.checkpoint, Some(Checkpoint::Lookout(_)))
        {
            return Err(Error::Stale);
        }
        self.gate.location_waiting(self.id, self.epoch, deadline)
    }
    pub(crate) fn editor_ready(&self) -> bool {
        self.phase == Phase::Foreground
            && matches!(&self.checkpoint, Some(Checkpoint::Trip(e)) if e.ready())
    }
    pub(crate) fn editor_dirty(&self) -> bool {
        self.checkpoint.as_ref().is_some_and(Checkpoint::dirty)
    }
    pub(crate) fn detail(&self) -> bool {
        matches!(&self.checkpoint, Some(Checkpoint::Trip(e)) if e.pending())
    }
    /// Cached pixels and retained local drafts cease to be a presentation
    /// as soon as the owning worker is gone, even between two idle polls.
    pub(crate) fn check_worker(&self) -> Result<()> {
        if self.phase == Phase::Foreground
            && (self.failed || self.retired || !self.channel.peer_alive())
        {
            return Err(Error::Closed);
        }
        Ok(())
    }
    pub fn picture(&mut self) -> Result<&Picture> {
        self.check_worker()?;
        if self.phase != Phase::Foreground {
            return Err(Error::State);
        }
        self.gate.can_display(self.id, self.selected()?.route)?;
        Ok(&self.picture)
    }
    /// Called while waiting for trusted input, including during suspension.
    /// An expired actor is disconnected without asking it to run cleanup.
    pub fn tick(&mut self, now: u64) -> Result<bool> {
        let state = self.gate.time(now);
        if let Err(error) = self.check_worker() {
            // No quiesce or application callback to a lost peer. Close
            // the lease, clear every stale picture and poison the link.
            self.channel.forget();
            self.fail();
            return Err(error);
        }
        let retired = self.id != 0 && self.gate.invocation() != Some(self.id);
        if retired {
            self.discard()?;
        }
        state.map(|_| retired)
    }
    pub fn discard(&mut self) -> Result<()> {
        if self.id != 0 {
            let cmd = self.command(Action::Quiesce);
            self.gate.close(self.id);
            if self.drive(Message::Command(cmd), Expect::Quiesce)? != Delivery::Finished {
                return Err(Error::State);
            }
        }
        Ok(())
    }
    pub fn start(&mut self, s: Start, rights: Rights, until: u64, uses: u32) -> Result<Delivery> {
        self.start_in(s, rights, until, uses, Orientation::Portrait)
    }
    pub fn start_in(
        &mut self,
        s: Start,
        rights: Rights,
        until: u64,
        uses: u32,
        orientation: Orientation,
    ) -> Result<Delivery> {
        self.idle()?;
        let choice = library::review(s)?;
        self.gate.approve(
            choice,
            Consent::Launch {
                rights,
                until,
                uses,
            },
        )?;
        self.current = Some(choice);
        self.drive(Message::Start(orientation, s), Expect::Opening)
    }
    fn idle(&self) -> Result<()> {
        if self.failed || self.retired {
            return Err(Error::Closed);
        }
        if self.current.is_some() || self.id != 0 || self.gate.invocation().is_some() {
            return Err(Error::State);
        }
        Ok(())
    }
    /// A deliberately invalid publication must fail admission in isolation.
    /// There is no approval and no service request is ever accepted.
    pub fn examine(&mut self, s: Start) -> Result<Delivery> {
        self.idle()?;
        if !matches!(s.item, Item::Denied | Item::Corrupt | Item::Unsupported) {
            return Err(Error::Policy);
        }
        self.drive(Message::Start(Orientation::Portrait, s), Expect::Examine)
    }
    /// Only the trusted supervisor can end service. Never discard a live
    /// invocation. A failed terminal send must not reopen or retry the port.
    pub fn shutdown(&mut self) -> Result<()> {
        self.idle()?;
        self.gate.lock();
        self.retired = true;
        let reply =
            self.channel
                .send(&Message::Shutdown)
                .and_then(|()| match self.channel.receive()? {
                    Message::ShutdownReady => Ok(()),
                    _ => Err(Error::State),
                });
        self.channel.forget();
        reply
            .and_then(|()| self.channel.send(&Message::ShutdownRelease))
            .inspect_err(|_| self.failed = true)
    }
    pub fn retired(&self) -> bool {
        self.retired
    }
    pub fn isolate(mut self) -> Result<()> {
        self.idle()?;
        self.gate.lock();
        self.channel.send(&Message::Isolation)
    }

    pub fn update(&mut self, s: Start, retain: Rights) -> Result<Delivery> {
        self.update_in(s, retain, Orientation::Portrait)
    }
    pub fn update_in(
        &mut self,
        s: Start,
        retain: Rights,
        orientation: Orientation,
    ) -> Result<Delivery> {
        self.picture()?;
        if library::multiple(self.selected()?) && !self.editor_ready() {
            return Err(Error::State);
        }
        let choice = library::review(s)?;
        self.gate.approve(
            choice,
            Consent::Update {
                current: self.id,
                retain,
            },
        )?;
        let cmd = self.command(Action::Quiesce);
        let end = self.drive(Message::Command(cmd), Expect::Quiesce)?;
        if end != Delivery::Finished {
            return Ok(end);
        }
        self.current = Some(choice);
        self.drive(Message::Start(orientation, s), Expect::Opening)
    }

    pub fn deliver(&mut self, cmd: Command) -> Result<Delivery> {
        if self.failed || self.retired {
            return Err(Error::Closed);
        }
        if self.id == 0 || cmd.invocation != self.id || cmd.epoch != self.epoch {
            return Err(Error::Stale);
        }
        let choice = self.selected()?;
        let android = choice.release.origin == Origin::Android;
        let visible = self.phase == Phase::Foreground;
        if visible {
            self.gate.can_display(self.id, choice.route)?;
        }
        if let Some(deadline) = self.decision {
            match cmd.action {
                Action::Answer(q, answer, orientation)
                    if q == REQUEST && answer != Answer::Current =>
                {
                    self.awaiting_location(deadline)?;
                    let answer = self
                        .gate
                        .answer_location(self.id, self.epoch, deadline, answer)?;
                    self.decision = None;
                    let response = self.command(Action::Answer(REQUEST, answer, orientation));
                    return self.drive(Message::Command(response), Expect::Answer(answer));
                }
                Action::Finish => self.decision = None,
                _ => return Err(Error::State),
            }
        }
        let next = match cmd.action {
            Action::Event(input) if visible && android => {
                self.picture.controls.accepts(&Event {
                    invocation: cmd.invocation,
                    epoch: cmd.epoch,
                    input,
                })?;
                // A signed saved card can be longer than the small-text
                // contract. Refuse locally before launching the callback.
                if matches!(&self.checkpoint,Some(Checkpoint::Card(e)) if e.invalid_share(cmd.action))
                {
                    return Ok(Delivery::Offer(None));
                }
                if input == Input::Activate(lookout::BUTTON)
                    && matches!(self.checkpoint, Some(Checkpoint::Lookout(_)))
                {
                    Expect::Question
                } else {
                    Expect::View
                }
            }
            Action::Keys(_) | Action::Eof
                if visible && self.picture.state == Some(State::Input) =>
            {
                if let (Some(Checkpoint::Packing(_)), Action::Keys(text)) =
                    (&self.checkpoint, cmd.action)
                {
                    packing::Monitor::line(text.as_str())?;
                }
                Expect::View
            }
            Action::Drain if visible && self.picture.state == Some(State::Output) => Expect::View,
            Action::Resize(_) if visible => Expect::View,
            Action::Resume(_) if matches!(self.phase, Phase::Paused | Phase::Stopped) => {
                self.gate.focus(self.id, true)?;
                Expect::View
            }
            Action::Pause
                if visible
                    && (android
                        || matches!(self.picture.state, Some(State::Input | State::Output))) =>
            {
                self.gate.focus(self.id, false)?;
                Expect::Hidden(Phase::Paused)
            }
            Action::Stop if android && matches!(self.phase, Phase::Paused | Phase::Foreground) => {
                self.gate.focus(self.id, false)?;
                Expect::Hidden(Phase::Stopped)
            }
            Action::Finish => {
                self.gate.focus(self.id, false)?;
                Expect::Finish
            }
            _ => return Err(Error::State),
        };
        self.drive(Message::Command(cmd), next)
    }
    pub fn act(&mut self, action: Action) -> Result<Delivery> {
        self.deliver(self.command(action))
    }

    fn clear(&mut self, retain: bool) {
        if !retain {
            self.gate.cancel();
            if let Some(id) = self.gate.invocation() {
                self.gate.close(id);
            }
        }
        self.current = None;
        self.epoch = 0;
        self.id = 0;
        self.revision = 0;
        self.phase = Phase::Destroyed;
        self.checkpoint = None;
        self.decision = None;
        self.picture.clear();
    }
    fn fail(&mut self) {
        self.failed = true;
        self.clear(false);
        self.gate.lock();
    }
    fn drive(&mut self, request: Message<'_>, expected: Expect) -> Result<Delivery> {
        self.picture.clear();
        let outcome = self.exchange(&request, expected);
        self.channel.forget();
        match outcome {
            Ok(Delivery::Finished) => self.clear(expected == Expect::Quiesce),
            Ok(Delivery::Refused(_)) => self.clear(false),
            Err(_) => self.fail(),
            _ => (),
        }
        outcome
    }

    /// All results must correspond to one exact operation in this turn.
    /// The trusted side never repeats a request following a transport error.
    #[inline(never)]
    fn exchange(&mut self, request: &Message<'_>, expected: Expect) -> Result<Delivery> {
        self.channel.send(request)?;
        let mut opening = expected == Expect::Opening;
        let mut closed = false;
        let mut fatal = None;
        let mut writes = 0;
        for _ in 0..EXCHANGES {
            self.exchanges = self.exchanges.checked_add(1).ok_or(Error::Budget)?;
            let msg = self.channel.receive()?;
            if let Message::Done(cause) = msg {
                if self.id != 0 && !closed {
                    return Err(Error::State);
                }
                if let Some(error) = fatal.or(cause) {
                    return Ok(Delivery::Refused(error));
                }
                if !closed || opening {
                    return Err(Error::State);
                }
                return Ok(Delivery::Finished);
            }
            if closed || expected == Expect::Examine {
                return Err(Error::Policy);
            }
            if opening {
                let Message::Open(release, route) = msg else {
                    return Err(Error::State);
                };
                opening = false;
                let mut prepared = None;
                let result = self
                    .gate
                    .open_checked(&release, route, |choice, files, rights| {
                        prepared = Checkpoint::prepare(choice, files, rights)?;
                        Ok(())
                    });
                match result {
                    Ok(lease) => {
                        self.id = lease.invocation;
                        self.revision = lease.revision;
                        self.checkpoint = prepared;
                        self.channel.send(&Message::Lease(lease))?;
                    }
                    Err(e) => {
                        fatal = Some(e);
                        closed = true;
                        self.channel.send(&Message::Rejected(e))?;
                    }
                }
                continue;
            }
            let id = self.id;
            if id == 0 {
                return Err(Error::Closed);
            }
            if let Message::Close(owner) = msg {
                if owner != id {
                    return Err(Error::Stale);
                }
                if expected != Expect::Quiesce {
                    self.gate.close(id);
                }
                closed = true;
                self.channel.send(&Message::Ok)?;
                continue;
            }
            if fatal.is_some() || expected == Expect::Quiesce {
                return Err(Error::State);
            }
            let choice = self.current.ok_or(Error::State)?;
            let next = self.epoch.checked_add(1).ok_or(Error::Budget)?;
            let allowed = matches!(expected, Expect::Opening | Expect::View | Expect::Answer(_));
            let reply = match msg {
                Message::Check(owner, right) if owner == id => {
                    self.gate.check(id, right).map(|_| Message::Ok)
                }
                Message::Position(owner, fine) if owner == id => {
                    if let Some(Checkpoint::Lookout(observer)) = &mut self.checkpoint {
                        let fix =
                            observer.position(expected, fine, || self.gate.position(id, fine));
                        // A missing fix has an explicit surface. Any other
                        // failure invalidates this turn, including a second
                        // request after the first returned a valid reading.
                        if let Err(e) = fix
                            && e != Error::Offline
                        {
                            fatal = Some(e);
                        }
                        fix.map(Message::Location)
                    } else {
                        self.gate.position(id, fine).map(Message::Location)
                    }
                }
                Message::Notify(owner, n, title, body) if owner == id => self
                    .gate
                    .notify(id, n, title.as_str(), body.as_str())
                    .map(|_| Message::Ok),
                Message::Commit(owner, before, files) if owner == id => {
                    writes += 1;
                    let receipt = if self
                        .checkpoint
                        .as_ref()
                        .is_some_and(|e| !e.permits(request, &files, writes))
                    {
                        Err(Error::Policy)
                    } else if writes > 2 {
                        Err(Error::Budget)
                    } else {
                        self.gate.commit(id, before, &files)
                    };
                    match receipt {
                        Ok(revision) => {
                            self.revision = revision;
                            Ok(Message::Receipt(revision))
                        }
                        Err(e) => {
                            fatal = Some(e);
                            Err(e)
                        }
                    }
                }
                Message::Prompt(owner, epoch, q)
                    if expected == Expect::Question
                        && owner == id
                        && epoch == next
                        && q == REQUEST
                        && writes == 0
                        && self.phase == Phase::Foreground
                        && self.decision.is_none()
                        && matches!(self.checkpoint, Some(Checkpoint::Lookout(_))) =>
                {
                    let deadline = self.gate.ask_location(id, epoch)?;
                    self.decision = Some(deadline);
                    self.epoch = next;
                    self.phase = Phase::Paused;
                    return Ok(Delivery::Prompt(deadline));
                }
                Message::Hidden(owner, epoch, phase)
                    if owner == id && epoch == next && expected == Expect::Hidden(phase) =>
                {
                    let display = self.gate.check(id, Rights::VIEW);
                    if expired(display, &self.gate)? {
                        fatal = Some(Error::Revoked);
                        self.channel.send(&discard(id, next))?;
                        continue;
                    }
                    self.epoch = next;
                    self.phase = phase;
                    return Ok(Delivery::Hidden(phase));
                }
                Message::View(s, stats, offer)
                    if allowed
                        && s.invocation == id
                        && s.epoch == next
                        && s.phase == Phase::Foreground
                        && choice.release.origin == Origin::Android
                        && stats.timeline.is_some() == library::multiple(choice) =>
                {
                    s.validate()?;
                    check_stats(stats, self.revision, choice.route)?;
                    let display = self.gate.can_display(id, choice.route);
                    if expired(display, &self.gate)? {
                        fatal = Some(Error::Revoked);
                        self.channel.send(&discard(id, next))?;
                        continue;
                    }
                    match (&mut self.checkpoint, stats.timeline, offer) {
                        (Some(Checkpoint::Trip(e)), Some(t), None) => {
                            e.observe(request, self.phase, &s, t, writes)?;
                        }
                        (Some(Checkpoint::Card(e)), None, offer) => {
                            e.observe_offer(request, &s, writes, offer)?
                        }
                        (Some(Checkpoint::Lookout(o)), None, None) if writes == 0 => {
                            if matches!(expected, Expect::Answer(_)) {
                                self.gate.end_reading(id)?;
                            }
                            o.observe(expected, &s)?;
                        }
                        (None, None, None) => (),
                        _ => return Err(Error::State),
                    }
                    self.picture.controls = s;
                    self.picture.stats = stats;
                    self.phase = Phase::Foreground;
                    self.epoch = next;
                    return Ok(match offer {
                        Some(_) => Delivery::Offer(offer),
                        None => Delivery::Visible,
                    });
                }
                Message::Terminal(c, stats)
                    if allowed
                        && c.invocation == id
                        && c.epoch == next
                        && choice.release.origin == Origin::Linux
                        && stats.timeline.is_none() =>
                {
                    check_stats(stats, self.revision, choice.route)?;
                    let display = self.gate.can_display(id, choice.route);
                    if expired(display, &self.gate)? {
                        fatal = Some(Error::Revoked);
                        self.channel.send(&discard(id, next))?;
                        continue;
                    }
                    if let Some(Checkpoint::Packing(e)) = &mut self.checkpoint {
                        e.observe(request, c, writes)?;
                        if choice.route == Route::Adapted {
                            self.picture.list = e.list();
                        }
                    }
                    self.picture.terminal(c, stats)?;
                    self.phase = Phase::Foreground;
                    self.epoch = next;
                    return Ok(Delivery::Visible);
                }
                _ => return Err(Error::State),
            };
            self.channel
                .send(&reply.unwrap_or_else(Message::Rejected))?;
        }
        Err(Error::Budget)
    }
}
fn check_stats(stats: Stats, revision: u64, route: Route) -> Result<()> {
    if stats.revision != revision || route.original() != (stats.translated == 0) {
        return Err(Error::Stale);
    }
    Ok(())
}

// Validation of origin, epoch and revision has already succeeded. A genuine
// lease can expire in flight. Discard that frame and release the waiting
// worker without treating it as a protocol fault or resending any input.
fn expired<S: Store>(result: Result<()>, gate: &Catalog<S>) -> Result<bool> {
    match result {
        Err(Error::Stale) if gate.invocation().is_none() => Ok(true),
        other => other.map(|_| false),
    }
}
fn discard(id: u64, epoch: u64) -> Message<'static> {
    Message::Command(Command {
        invocation: id,
        epoch,
        action: Action::Quiesce,
    })
}
