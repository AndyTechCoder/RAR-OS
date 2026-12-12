//! Activity lifecycle and delivery. Only fully committed callbacks publish
//! a new model. A failed callback disposes its invocation, never replays it.
#![forbid(unsafe_code)]
use super::{
    super::{
        Error, Result, Rights, Text,
        bridge::{Bridge, Preference, Route},
        session::Session,
        view::{Answer, Event, Input, Orientation, Phase, Question, Role, ShareText, Surface},
    },
    Plan, Program,
    api::Life,
    heap::Heap,
    navigation::{Instance, Navigation, Timeline},
    preferences::Preferences,
};

const CHANNELS: usize = 4;
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Limits {
    pub instructions: u64,
    pub per_event: u64,
    pub events: u32,
}
impl Limits {
    pub const MAX: Self = Self {
        instructions: 2_000_000,
        per_event: 32768,
        events: 8192,
    };
    fn validate(self) -> Result<()> {
        if self.instructions == 0
            || self.instructions > Self::MAX.instructions
            || self.per_event == 0
            || self.per_event > Self::MAX.per_event
            || self.events == 0
            || self.events > Self::MAX.events
        {
            return Err(Error::Budget);
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Costs {
    pub instructions: u64,
    pub native_instructions: u64,
    pub services: u64,
    pub native_calls: u32,
    pub native_bytes: usize,
    pub writes: u32,
    pub events: u32,
    pub live_objects: usize,
    pub peak_objects: usize,
    pub allocations: usize,
    pub frames: usize,
    pub plan_operations: usize,
    pub lifecycle: u64,
    pub timeline: Timeline,
}

pub struct Activity<'a> {
    pub(super) app: &'a Program<'a>,
    pub(super) plan: &'a Plan,
    pub(super) access: Session<'a>,
    pub(super) heap: Heap,
    pub(super) preferences: Preferences,
    pub(super) native: &'a mut [u8],
    pub(super) screen: Instance,
    pub(super) orientation: Orientation,
    pub(super) nav: Navigation,
    pub(super) library_loaded: bool,
    pub(super) finishing: bool,
    pub(super) clicking: bool,
    pub(super) question: Option<Question>,
    pub(super) event: Option<Life>,
    pub(super) called_super: bool,
    pub(super) channels: [(Text<64>, i32); CHANNELS],
    pub(super) fuel: u64,
    pub(super) services: u64,
    pub(super) event_services: u32,
    native_calls: u32,
    event_calls: u32,
    native_bytes: usize,
    event_bytes: usize,
    pub(super) native_cost: u64,
    pub(super) frames: usize,
    pub(super) limit: Limits,
    pub(super) left: u64,
    used: u32,
    model: Surface,
    history: u64,
}
impl Drop for Activity<'_> {
    fn drop(&mut self) {
        self.dispose();
    }
}
impl<'a> Activity<'a> {
    pub(super) fn start(
        app: &'a Program<'a>,
        pref: Preference,
        bridge: &'a mut dyn Bridge,
        native: &'a mut [u8],
        plan: &'a mut Plan,
        limit: Limits,
        orientation: Orientation,
    ) -> Result<Self> {
        limit.validate()?;
        let route = app.route(pref)?;
        if !route.original() {
            plan.prepare(app)?;
        }
        if let Some(image) = app.library() {
            if image.mapped_bytes() + super::super::cpu::memory::STACK_BYTES > native.len() {
                return Err(Error::Memory);
            }
        }
        let screen = Instance::new(app.links.home, app.manifest.descriptor.as_str())?;
        let preferences = Preferences::new(screen.namespace);
        let access = Session::begin(bridge, &app.release, route)?;
        let mut active = Self {
            app,
            access,
            native,
            preferences,
            plan,
            heap: Heap::EMPTY,
            screen,
            orientation,
            nav: Navigation::EMPTY,
            library_loaded: false,
            finishing: false,
            clicking: false,
            question: None,
            event: None,
            called_super: false,
            channels: [(Text::EMPTY, 0); CHANNELS],
            limit,
            left: limit.instructions,
            fuel: limit.per_event,
            services: 0,
            event_services: 0,
            native_calls: 0,
            event_calls: 0,
            native_bytes: 0,
            event_bytes: 0,
            frames: 0,
            native_cost: 0,
            used: 0,
            model: Surface::EMPTY,
            history: 0,
        };
        active.create()?;
        active.publish(0)?;
        Ok(active)
    }
    pub fn route(&self) -> Route {
        self.access.route()
    }
    pub fn invocation(&self) -> u64 {
        self.access.invocation()
    }
    pub fn revision(&self) -> u64 {
        self.access.revision()
    }
    pub fn view(&self) -> &Surface {
        &self.model
    }
    pub fn phase(&self) -> Phase {
        self.screen.phase
    }
    pub fn costs(&self) -> Costs {
        Costs {
            instructions: self.limit.instructions - self.left,
            native_instructions: self.native_cost,
            services: self.services,
            native_calls: self.native_calls,
            native_bytes: self.native_bytes,
            writes: self.access.writes(),
            events: self.used,
            live_objects: self.heap.count(),
            peak_objects: self.heap.high(),
            allocations: self.heap.allocated(),
            frames: self.frames,
            lifecycle: self.history,
            timeline: self.nav.timeline,
            plan_operations: if self.route().original() {
                0
            } else {
                self.plan.operations()
            },
        }
    }
    pub(super) fn charge(&mut self, n: u64) -> Result<()> {
        // A fused call and result reserves both units before invoking
        // the service. Consume the available prefix just as direct code
        // does, even when the reservation fails on its second unit.
        let charged = n.min(self.left).min(self.fuel);
        self.left -= charged;
        self.fuel -= charged;
        if charged == n {
            Ok(())
        } else {
            Err(Error::Budget)
        }
    }
    /// Charge reset, segment copies and destruction even if the call traps.
    pub(super) fn reserve_native(&mut self, mapped: usize) -> Result<()> {
        let traffic = mapped.checked_mul(3).ok_or(Error::Budget)?;
        if self.event_calls >= 8
            || self.native_calls >= 512
            || traffic > (4 << 20) - self.event_bytes
            || traffic > (128 << 20) - self.native_bytes
        {
            return Err(Error::Budget);
        }
        self.event_calls += 1;
        self.native_calls += 1;
        self.event_bytes += traffic;
        self.native_bytes += traffic;
        Ok(())
    }
    pub(super) fn lifecycle(&mut self, life: Life) -> Result<()> {
        let args = [self.screen.main, 0];
        self.callback(life, &args[..if life == Life::Create { 2 } else { 1 }])
    }
    pub(super) fn callback(&mut self, life: Life, args: &[i32]) -> Result<()> {
        let event = self
            .nav
            .timeline
            .record(self.screen.link.class != self.app.links.home.class, life);
        self.history = self.history.rotate_left(5) ^ event;
        self.event = Some(life);
        self.called_super = false;
        if let Some(mid) = self.screen.link.event(life) {
            self.invoke(mid, args, 0)?;
            if !matches!(life, Life::Back | Life::Permissions) && !self.called_super {
                return Err(Error::Execute);
            }
        } else if life == Life::Back {
            self.request_finish()?;
        }
        self.event = None;
        self.collect()
    }
    pub(super) fn enter(&mut self) -> Result<()> {
        self.access.mobile_visible(true);
        if self.screen.phase == Phase::Stopped {
            self.lifecycle(Life::Restart)?;
        }
        if self.screen.phase != Phase::Paused && !self.finishing {
            self.lifecycle(Life::Start)?;
            self.screen.phase = Phase::Paused;
        }
        if !self.finishing {
            self.lifecycle(Life::Resume)?;
            self.screen.phase = Phase::Foreground;
        }
        Ok(())
    }
    pub(super) fn leave(&mut self, stop: bool) -> Result<()> {
        self.access.mobile_visible(false);
        if self.screen.phase == Phase::Foreground {
            self.lifecycle(Life::Pause)?;
            self.screen.phase = Phase::Paused;
        }
        if self.screen.phase == Phase::Paused && stop {
            self.lifecycle(Life::Stop)?;
            self.screen.phase = Phase::Stopped;
        }
        Ok(())
    }
    pub(super) fn collect(&mut self) -> Result<()> {
        self.heap
            .collect(&self.app.dex, &self.screen, self.nav.other.as_ref())?;
        self.preferences.gc(&self.heap);
        Ok(())
    }
    fn dispose(&mut self) {
        self.access.close();
        self.screen.phase = Phase::Destroyed;
        self.screen.clear();
        self.nav.clear();
        self.clicking = false;
        self.question = None;
        self.heap.clear();
        self.channels.fill((Text::EMPTY, 0));
        self.preferences.clear();
        self.native.fill(0);
        self.model = Surface::EMPTY;
        self.model.phase = Phase::Destroyed;
    }
    fn publish(&mut self, focus: u32) -> Result<()> {
        let mut model = Surface::EMPTY;
        model.epoch = self.model.epoch.checked_add(1).ok_or(Error::Budget)?;
        model.invocation = self.invocation();
        model.title = Text::new(self.app.manifest.label.as_str())?;
        if self.finishing {
            self.leave(true)?;
            self.lifecycle(Life::Destroy)?;
            self.dispose();
        } else {
            self.collect()?;
            self.heap.describe(self.screen.root, &mut model)?;
            if model.available(focus) {
                model.select(focus)?;
            } else {
                model.advance(true)?;
            }
            self.access.check(Rights::VIEW)?;
        }
        model.phase = self.screen.phase;
        model.validate()?;
        self.model = model;
        Ok(())
    }
    fn update(&mut self, change: impl FnOnce(&mut Self) -> Result<u32>) -> Result<()> {
        if self.screen.phase == Phase::Destroyed {
            return Err(Error::Closed);
        }
        if self.nav.outgoing.is_some() || self.question.is_some() {
            return Err(Error::State);
        }
        let committed = self.nav.timeline.returns;
        let published = self.history;
        let apply = || -> Result<()> {
            self.access.check(Rights::VIEW)?;
            if self.used == self.limit.events {
                return Err(Error::Budget);
            }
            self.used += 1;
            self.fuel = self.limit.per_event;
            self.event_calls = 0;
            self.event_bytes = 0;
            self.event_services = 0;
            self.access.batch();
            self.nav.timeline.reset();
            let focus = change(self)?;
            let focus = self.transition(focus)?;
            self.publish(focus)
        };
        let result = apply();
        if result.is_err() {
            // An earlier callback can succeed before a later lifecycle
            // or final lease check fails. Publish no partial result.
            self.nav.timeline.reset();
            self.nav.timeline.returns = committed;
            self.history = published;
            self.dispose();
        }
        result
    }
    /// Consume once, after a successfully published click. The broker
    /// controls the decision and must revalidate the source independently.
    pub fn take_share(&mut self) -> Result<Option<ShareText>> {
        let Some(value) = self.nav.outgoing.take() else {
            return Ok(None);
        };
        if let Err(error) = self.access.check(Rights::VIEW) {
            self.dispose();
            return Err(error);
        }
        Ok(Some(value))
    }
    /// The owning channel separately stamps invocation and view epoch.
    /// An obsolete answer cannot consume a later question.
    pub fn answer(
        &mut self,
        question: Question,
        answer: Answer,
        orientation: Orientation,
    ) -> Result<()> {
        if self.question() != Some(question) {
            return Err(Error::Stale);
        }
        self.question = None;
        self.update(|a| {
            a.reflow(orientation)?;
            a.permission_callback(question, answer)?;
            a.enter()?;
            Ok(a.model.focus)
        })
    }
    pub fn pause(&mut self) -> Result<()> {
        if self.screen.phase != Phase::Foreground {
            return Err(Error::State);
        }
        self.update(|a| {
            a.leave(false)?;
            Ok(a.model.focus)
        })
    }
    pub fn stop(&mut self) -> Result<()> {
        if !matches!(self.screen.phase, Phase::Foreground | Phase::Paused) {
            return Err(Error::State);
        }
        self.update(|a| {
            a.leave(true)?;
            Ok(a.model.focus)
        })
    }
    pub fn resume(&mut self) -> Result<()> {
        self.resume_on(self.orientation)
    }
    pub fn resume_on(&mut self, orientation: Orientation) -> Result<()> {
        if !matches!(self.screen.phase, Phase::Stopped | Phase::Paused) {
            return Err(Error::State);
        }
        self.update(|a| {
            a.reflow(orientation)?;
            a.enter()?;
            Ok(a.model.focus)
        })
    }
    pub fn finish(&mut self) -> Result<()> {
        self.question = None;
        self.update(|a| {
            // A trusted close retires the entire stack. Only Back or
            // the app's finish() may ever publish a child result.
            a.nav.closing = true;
            a.finishing = true;
            Ok(0)
        })
    }
    pub fn resize(&mut self) -> Result<()> {
        self.resize_to(self.orientation)
    }
    pub fn orientation(&self) -> Orientation {
        self.orientation
    }
    pub fn resize_to(&mut self, orientation: Orientation) -> Result<()> {
        self.update(|a| {
            a.reflow(orientation)?;
            Ok(a.model.focus)
        })
    }
    pub fn deliver(&mut self, event: Event) -> Result<()> {
        self.model.accepts(&event)?;
        self.update(|a| {
            let mut focus = a.model.focus;
            match event.input {
                Input::Next | Input::Previous => {
                    a.model.advance(event.input == Input::Next)?;
                    focus = a.model.focus;
                }
                Input::Focus(id) => focus = id,
                Input::Activate(id) => {
                    let view = a.heap.control(id)?;
                    let listener = a.heap.widget(view)?.listener;
                    if listener != a.screen.main {
                        return Err(Error::Execute);
                    }
                    let method = a.screen.link.click.ok_or(Error::InvalidCode)?;
                    a.clicking = true;
                    a.invoke(method, &[listener, view], 0)?;
                    a.clicking = false;
                    if a.question.is_some() {
                        if a.finishing || a.nav.outgoing.is_some() {
                            return Err(Error::State);
                        }
                        a.leave(false)?;
                        if a.finishing {
                            return Err(Error::State);
                        }
                    }
                    focus = id;
                }
                Input::Replace(id, text) => {
                    let view = a.heap.control(id)?;
                    let w = a.heap.view(view)?;
                    if w.node.role != Role::Edit {
                        return Err(Error::Execute);
                    }
                    w.node.text = text;
                    w.bind_text = false;
                    focus = id;
                }
                Input::Back => a.lifecycle(Life::Back)?,
            }
            Ok(focus)
        })
    }
}
