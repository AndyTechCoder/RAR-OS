//! Activity lifecycle and delivery. Only fully committed callbacks publish
//! a new model. A failed callback disposes its invocation, never replays it.
#![forbid(unsafe_code)]
use super::{
    super::{
        Error, Result, Rights, Text,
        bridge::{Bridge, Preference, Route},
        dex,
        session::Session,
        view::{Event, Input, Phase, Role, Surface},
    },
    Plan, Program,
    api::Life,
    heap::{Body, Heap},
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
}

pub struct Activity<'a> {
    pub(super) app: &'a Program<'a>,
    pub(super) plan: &'a Plan,
    pub(super) access: Session<'a>,
    pub(super) heap: Heap,
    pub(super) preferences: Preferences,
    pub(super) native: &'a mut [u8],
    pub(super) main: i32,
    pub(super) fields: [i32; dex::FIELDS],
    pub(super) root: i32,
    pub(super) library_loaded: bool,
    pub(super) finishing: bool,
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
    phase: Phase,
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
        let preferences = Preferences::new(app.manifest.descriptor.as_str())?;
        let access = Session::begin(bridge, &app.release, route)?;
        let mut active = Self {
            app,
            access,
            native,
            preferences,
            plan,
            heap: Heap::EMPTY,
            main: 0,
            fields: [0; dex::FIELDS],
            root: 0,
            library_loaded: false,
            finishing: false,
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
            phase: Phase::Starting,
            used: 0,
            model: Surface::EMPTY,
            history: 0,
        };
        active.main = active.heap.alloc(app.links.home, Body::Pending)?;
        active.invoke(app.links.init, &[active.main], 0)?;
        if !matches!(active.heap.body(active.main)?, Body::Activity) {
            return Err(Error::Execute);
        }
        active.lifecycle(Life::Create)?;
        if !active.finishing {
            active.enter()?;
        }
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
        self.phase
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
    fn lifecycle(&mut self, life: Life) -> Result<()> {
        self.history = self.history.rotate_left(4) ^ u64::from(life as u8 + 1);
        self.event = Some(life);
        self.called_super = false;
        if let Some(mid) = self.app.links.event(life) {
            let args = [self.main, 0];
            self.invoke(mid, &args[..if life == Life::Create { 2 } else { 1 }], 0)?;
            if life != Life::Back && !self.called_super {
                return Err(Error::Execute);
            }
        } else if life == Life::Back {
            self.finishing = true;
        }
        self.event = None;
        self.collect()
    }
    fn enter(&mut self) -> Result<()> {
        self.access.mobile_visible(true);
        if self.phase == Phase::Stopped {
            self.lifecycle(Life::Restart)?;
        }
        if self.phase != Phase::Paused && !self.finishing {
            self.lifecycle(Life::Start)?;
            self.phase = Phase::Paused;
        }
        if !self.finishing {
            self.lifecycle(Life::Resume)?;
            self.phase = Phase::Foreground;
        }
        Ok(())
    }
    fn leave(&mut self, stop: bool) -> Result<()> {
        self.access.mobile_visible(false);
        if self.phase == Phase::Foreground {
            self.lifecycle(Life::Pause)?;
            self.phase = Phase::Paused;
        }
        if self.phase == Phase::Paused && stop {
            self.lifecycle(Life::Stop)?;
            self.phase = Phase::Stopped;
        }
        Ok(())
    }
    fn collect(&mut self) -> Result<()> {
        self.heap
            .collect(&self.app.dex, self.main, self.root, &self.fields)?;
        self.preferences.gc(&self.heap);
        Ok(())
    }
    fn dispose(&mut self) {
        self.access.close();
        self.phase = Phase::Destroyed;
        self.fields.fill(0);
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
            self.heap.describe(self.root, &mut model)?;
            if model.available(focus) {
                model.select(focus)?;
            } else {
                model.advance(true)?;
            }
            self.access.check(Rights::VIEW)?;
        }
        model.phase = self.phase;
        model.validate()?;
        self.model = model;
        Ok(())
    }
    fn update(&mut self, change: impl FnOnce(&mut Self) -> Result<u32>) -> Result<()> {
        if self.phase == Phase::Destroyed {
            return Err(Error::Closed);
        }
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
            let focus = change(self)?;
            self.publish(focus)
        };
        let result = apply();
        if result.is_err() {
            self.dispose();
        }
        result
    }
    pub fn pause(&mut self) -> Result<()> {
        if self.phase != Phase::Foreground {
            return Err(Error::State);
        }
        self.update(|a| {
            a.leave(false)?;
            Ok(a.model.focus)
        })
    }
    pub fn stop(&mut self) -> Result<()> {
        if !matches!(self.phase, Phase::Foreground | Phase::Paused) {
            return Err(Error::State);
        }
        self.update(|a| {
            a.leave(true)?;
            Ok(a.model.focus)
        })
    }
    pub fn resume(&mut self) -> Result<()> {
        if !matches!(self.phase, Phase::Stopped | Phase::Paused) {
            return Err(Error::State);
        }
        self.update(|a| {
            a.enter()?;
            Ok(a.model.focus)
        })
    }
    pub fn finish(&mut self) -> Result<()> {
        self.update(|a| {
            a.finishing = true;
            Ok(0)
        })
    }
    pub fn resize(&mut self) -> Result<()> {
        self.update(|a| Ok(a.model.focus))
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
                    if listener != a.main {
                        return Err(Error::Execute);
                    }
                    let method = a.app.links.click.ok_or(Error::InvalidCode)?;
                    a.invoke(method, &[listener, view], 0)?;
                    focus = id;
                }
                Input::Replace(id, text) => {
                    let view = a.heap.control(id)?;
                    let w = a.heap.view(view)?;
                    if w.node.role != Role::Edit {
                        return Err(Error::Execute);
                    }
                    w.node.text = text;
                    focus = id;
                }
                Input::Back => a.lifecycle(Life::Back)?,
            }
            Ok(focus)
        })
    }
}
