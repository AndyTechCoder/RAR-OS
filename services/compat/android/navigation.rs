//! One opaque local child and one pending result. The two instances
//! share an invocation, its budgets and the fixed heap. They have
//! separate fields, view trees, preference names and lifecycle states.
#![forbid(unsafe_code)]
use super::{
    super::{
        Error, Result, Rights, Text, dex,
        view::{Phase, ShareText},
    },
    Activity,
    api::{self, Api, Life},
    bind::Component,
    heap::{Body, Intent},
    preferences::Preferences,
};

fn require(ok: bool) -> Result<()> {
    if ok { Ok(()) } else { Err(Error::Execute) }
}

pub(super) struct Instance {
    pub main: i32,
    pub root: i32,
    pub layout: Option<super::inflation::Tree>,
    pub intent: i32,
    pub fields: [i32; dex::FIELDS],
    pub link: Component,
    pub phase: Phase,
    pub namespace: Text<48>,
    focus: u32,
}
impl Instance {
    pub fn new(link: Component, descriptor: &str) -> Result<Self> {
        Ok(Self {
            main: 0,
            root: 0,
            layout: None,
            intent: 0,
            fields: [0; dex::FIELDS],
            link,
            namespace: Preferences::namespace(descriptor)?,
            phase: Phase::Starting,
            focus: 0,
        })
    }
    pub fn clear(&mut self) {
        self.main = 0;
        self.root = 0;
        self.layout = None;
        self.intent = 0;
        self.fields.fill(0);
        self.phase = Phase::Destroyed;
        self.focus = 0;
    }
}

pub use super::super::view::Timeline;
impl Timeline {
    pub(super) fn record(&mut self, child: bool, life: Life) -> u64 {
        let code = u64::from(life as u8 + 1) | (u64::from(child) << 4);
        self.callbacks = (self.callbacks << 5) | code;
        code
    }
    pub(super) fn reset(&mut self) {
        self.callbacks = 0;
        self.delivered = None;
    }
}

pub(super) struct Navigation {
    pub other: Option<Instance>,
    pub closing: bool,
    pub outgoing: Option<ShareText>,
    pub timeline: Timeline,
    opening: Option<(u16, Intent)>,
    result: Option<Intent>,
    switching: bool,
}
impl Navigation {
    pub const EMPTY: Self = Self {
        other: None,
        closing: false,
        outgoing: None,
        switching: false,
        opening: None,
        result: None,
        timeline: Timeline {
            callbacks: 0,
            pending: None,
            delivered: None,
            returns: 0,
        },
    };
    pub fn clear(&mut self) {
        if let Some(other) = self.other.as_mut() {
            other.clear();
        }
        self.other = None;
        self.outgoing = None;
        self.opening = None;
        self.result = None;
        self.timeline.pending = None;
        core::hint::black_box(&self);
    }
}

impl Activity<'_> {
    pub(super) fn create(&mut self) -> Result<()> {
        let link = self.screen.link;
        self.screen.main = self.heap.alloc(link.class, Body::Pending)?;
        self.invoke(link.init, &[self.screen.main], 0)?;
        require(matches!(self.heap.body(self.screen.main)?, Body::Activity))?;
        self.lifecycle(Life::Create)?;
        if !self.finishing {
            self.enter()?;
        }
        Ok(())
    }
    fn detail(&self) -> Result<Component> {
        self.app.links.detail.ok_or(Error::InvalidCode)
    }
    pub(super) fn class_literal(&mut self, ty: u16) -> Result<i32> {
        require(ty == self.detail()?.class && self.screen.link.class == self.app.links.home.class)?;
        let class_type = self
            .app
            .dex
            .find_type(api::CLASS)
            .ok_or(Error::InvalidCode)?;
        self.heap.class(class_type, ty)
    }
    fn intent(&self, handle: i32) -> Result<Intent> {
        match self.heap.body(handle)? {
            Body::Intent(m) => Ok(*m),
            _ => Err(Error::Execute),
        }
    }
    fn extra_key(&self, handle: i32) -> Result<Text<64>> {
        let value = self.literal_text(handle)?;
        require(!value.is_empty())?;
        Text::new(value.as_str())
    }
    /// A CharSequence argument is supported only when its runtime
    /// object is a String. Editable views have mutable backing storage.
    fn literal_text(&self, handle: i32) -> Result<Text<384>> {
        match self.heap.body(handle)? {
            Body::Text(value, _) => Ok(*value),
            _ => Err(Error::Unsupported),
        }
    }
    fn check_action(&self) -> Result<()> {
        require(
            !self.nav.switching
                && self.nav.opening.is_none()
                && self.nav.outgoing.is_none()
                && !self.nav.closing
                && !self.finishing
                && self.event.is_none()
                && self.screen.phase == Phase::Foreground,
        )
    }
    pub(super) fn request_finish(&mut self) -> Result<()> {
        require(
            !self.nav.switching
                && self.nav.opening.is_none()
                && self.nav.outgoing.is_none()
                && !self.finishing,
        )?;
        if self.nav.other.is_some() {
            require(
                self.screen.phase == Phase::Foreground
                    && matches!(self.event, None | Some(Life::Back)),
            )?;
            if self.event == Some(Life::Back) {
                self.nav.result = None;
            }
        }
        self.finishing = true;
        Ok(())
    }
    #[inline(never)]
    pub(super) fn intent_service(&mut self, action: Api, args: &[i32]) -> Result<i32> {
        const SEND: &str = "android.intent.action.SEND";
        match (action, args) {
            (Api::LocalIntent, &[handle, caller, class]) => {
                self.receiver(caller)?;
                let child = self.detail()?;
                require(
                    self.screen.link.class == self.app.links.home.class
                        && matches!(self.heap.body(class)?,Body::Class(ty) if *ty==child.class),
                )?;
                let intent = Intent {
                    target: Some(child.class),
                    ..Intent::EMPTY
                };
                self.heap.construct(handle, Body::Intent(intent))?;
            }
            (Api::Intent, &[handle]) => {
                self.heap.construct(handle, Body::Intent(Intent::EMPTY))?;
            }
            (Api::ActionIntent, &[handle, name]) => {
                require(self.literal_text(name)?.as_str() == SEND)?;
                self.heap.construct(
                    handle,
                    Body::Intent(Intent {
                        send: true,
                        ..Intent::EMPTY
                    }),
                )?;
            }
            (Api::Mime | Api::Action, &[handle, arg]) => {
                let value = self.literal_text(arg)?;
                let Body::Intent(message) = self.heap.edit(handle)? else {
                    return Err(Error::Execute);
                };
                require(message.target.is_none())?;
                match (action, value.as_str()) {
                    (Api::Action, SEND) => message.send = true,
                    (Api::Mime, "text/plain") => message.plain = true,
                    _ => return Err(Error::Unsupported),
                }
                return Ok(handle);
            }
            (Api::Chooser, &[handle, title]) => {
                require(self.intent(handle)?.target.is_none())?;
                if title != 0 {
                    self.literal_text(title)?;
                }
                // The wrapper refers to the live inner object. No title
                // or other caller-supplied chrome crosses into the picker.
                return self.object(api::INTENT, Body::Chooser(handle));
            }
            (Api::Send, &[caller, handle]) => {
                self.receiver(caller)?;
                self.check_action()?;
                require(self.clicking && self.nav.result.is_none())?;
                let source = match self.heap.body(handle)? {
                    Body::Chooser(inner) => *inner,
                    _ => handle,
                };
                let message = self.intent(source)?;
                require(
                    message.target.is_none()
                        && message.send
                        && message.plain
                        && message.key.as_str() == "android.intent.extra.TEXT",
                )?;
                // A single value copy at dispatch. The remainder of the
                // click may mutate or free either object before publishing.
                self.nav.outgoing = Some(ShareText::new(message.value.as_str())?);
            }
            (Api::GetIntent, &[receiver]) => {
                self.receiver(receiver)?;
                require(self.screen.intent != 0)?;
                return Ok(self.screen.intent);
            }
            (Api::PutExtra, &[handle, key, value]) => {
                let key = self.extra_key(key)?;
                let value = self.literal_text(value)?;
                let Body::Intent(message) = self.heap.edit(handle)? else {
                    return Err(Error::Execute);
                };
                if !message.key.is_empty() && message.key != key {
                    return Err(Error::Budget);
                }
                message.key = key;
                message.value = value;
                return Ok(handle);
            }
            (Api::GetExtra, &[handle, key]) => {
                let key = self.extra_key(key)?;
                let data = self.intent(handle)?;
                return if data.key == key {
                    self.string(data.value, false)
                } else {
                    Ok(0)
                };
            }
            (Api::Open, &[caller, handle, request]) => {
                self.receiver(caller)?;
                self.check_action()?;
                let code = u16::try_from(request).map_err(|_| Error::Bounds)?;
                let message = self.intent(handle)?;
                require(
                    self.nav.other.is_none()
                        && self.nav.timeline.pending.is_none()
                        && self.screen.link.class == self.app.links.home.class
                        && message.target == Some(self.detail()?.class),
                )?;
                // Copy on enqueue. Later mutations by the same callback
                // cannot alter the value delivered to the child.
                self.nav.opening = Some((code, message));
            }
            (Api::SetResult, &[child, result, handle]) => {
                self.receiver(child)?;
                self.check_action()?;
                let data = self.intent(handle)?;
                require(
                    self.nav.other.is_some()
                        && self.nav.timeline.pending.is_some()
                        && self.screen.link.class == self.detail()?.class
                        && self.nav.result.is_none()
                        && result == -1
                        && data.target.is_none()
                        && !data.send
                        && !data.plain,
                )?;
                self.nav.result = Some(data);
            }
            _ => return Err(Error::InvalidCode),
        }
        Ok(0)
    }

    fn switch(&mut self) -> Result<()> {
        let other = self.nav.other.as_mut().ok_or(Error::State)?;
        core::mem::swap(&mut self.screen, other);
        self.preferences.select(self.screen.namespace);
        self.access
            .mobile_visible(self.screen.phase == Phase::Foreground);
        Ok(())
    }
    // No re-entry. The original onClick/onBackPressed frame has returned
    // and its local references are dead before the other screen runs.
    pub(super) fn transition(&mut self, focus: u32) -> Result<u32> {
        if self.nav.closing {
            return Ok(0);
        }
        if let Some((code, message)) = self.nav.opening.take() {
            require(!self.finishing && self.nav.other.is_none())?;
            self.nav.switching = true;
            self.access.check(Rights::VIEW)?;
            self.screen.focus = focus;
            self.leave(false)?;
            let descriptor = self.app.manifest.detail.as_ref().ok_or(Error::State)?;
            let mut instance = Instance::new(self.detail()?, descriptor.as_str())?;
            instance.intent = self.object(api::INTENT, Body::Intent(message))?;
            self.nav.other = Some(instance);
            self.nav.timeline.pending = Some(code);
            self.switch()?;
            self.access.mobile_visible(true);
            self.create()?;
            self.switch()?;
            self.leave(true)?;
            self.switch()?;
            self.nav.switching = false;
            return Ok(0);
        }
        if !self.finishing || self.nav.other.is_none() {
            return Ok(focus);
        }
        self.nav.switching = true;
        self.finishing = false;
        self.access.check(Rights::VIEW)?;
        self.leave(false)?;
        self.switch()?;
        require(
            self.screen.phase == Phase::Stopped
                && self.screen.link.class == self.app.links.home.class,
        )?;
        self.access.mobile_visible(true);
        self.lifecycle(Life::Restart)?;
        self.lifecycle(Life::Start)?;
        self.screen.phase = Phase::Paused;
        self.access.check(Rights::VIEW)?;
        let code = self.nav.timeline.pending.take().ok_or(Error::State)?;
        let (result, data) = match self.nav.result.take() {
            Some(message) => (-1, self.object(api::INTENT, Body::Intent(message))?),
            None => (0, 0),
        };
        self.callback(
            Life::Result,
            &[self.screen.main, i32::from(code), result, data],
        )?;
        self.nav.timeline.delivered = Some((code, result));
        self.nav.timeline.returns += 1;
        self.lifecycle(Life::Resume)?;
        self.screen.phase = Phase::Foreground;
        self.switch()?;
        self.leave(true)?;
        self.lifecycle(Life::Destroy)?;
        self.screen.clear();
        self.switch()?;
        self.nav.other = None;
        self.nav.switching = false;
        Ok(self.screen.focus)
    }
}
