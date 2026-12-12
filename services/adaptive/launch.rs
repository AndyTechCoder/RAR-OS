//! Presentation controller for the optional lab workspace. Presentation
//! sequence, device generation and service epoch are distinct counters.
//! No handler receives the storage device, UART or framebuffer.
#![forbid(unsafe_code)]
use super::{
    appview::{self, Content},
    catalog::{self, Selection, Store},
    contract::{
        bridge::Preference,
        protocol::{Action, Channel, Item, Start, State},
        types::{Cpu, Error, Result, Rights, Text},
        view::{Input, Orientation, Phase, Role, legible},
    },
    drawer::{Access, Drawer, Panel, Profile, Review, Target},
    library,
    portal::{Delivery, Portal},
    services::{
        art,
        connector::{Event, Frame, GENERATION_MAX},
        display::{self, Contact, KEYBOARD, POINTER, Point, TOUCH},
        font::{Cache, Face},
        input::{self, Dispatch},
        keyboard::{self, Keys, Return},
        paint::Canvas,
        render,
        theme::Style,
        tree::{Error as FileError, Tree},
        ui::{Action as KeyAction, Preferences, Rect},
        workspace::{Failure, Workspace},
    },
    surface::{Hit, Layout, Window},
};

pub const GRANT_TICKS: u64 = 60000;
pub const USES: u32 = 64;
#[path = "entry.rs"]
mod entry;
use entry::Entry;
#[path = "damage.rs"]
mod damage;
#[path = "handoff.rs"]
mod handoff;
#[path = "location.rs"]
mod location;
#[path = "packing_ui.rs"]
mod packing_ui;
pub use damage::{Damage, Retained};
#[cfg(rar_seat)]
#[path = "attached.rs"]
mod attached;
#[cfg(rar_seat)]
pub use attached::AppSeat;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Page {
    Library,
    Native,
    Sheet(Review),
    Profiles,
    Access,
    Discard,
    Send,
    Location,
    Application,
    Problem(Error),
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Change {
    View,
    Mode,
    Save,
    Finish,
    Ignored,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Stamp {
    owner: Option<(usize, u64)>,
    display: u64,
    invocation: u64,
    epoch: u64,
}

/// A page belongs to one live recipient. The editor and the terminal
/// continue to own their respective bytes. Focus changes close entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Recipient {
    Field(u32),
    Line,
}
impl Recipient {
    fn primary(self) -> Return {
        match self {
            Self::Field(_) => Return::Done,
            Self::Line => Return::Send,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Keypad {
    recipient: Recipient,
    page: Keys,
}

pub struct Front<'a, 'b, S, C> {
    pub workspace: &'a mut Workspace<'b>,
    pub portal: &'a mut Portal<S, C>,
    cpu: Cpu,
    focus: Option<Target>,
    all_apps: bool,
    active: Option<Start>,
    offer: Option<handoff::Offer>,
    location: Option<location::Decision>,
    grants: Rights,
    page: Page,
    owner: Option<(usize, u64)>,
    painted: Option<Stamp>,
    sequence: u64,
    #[cfg(rar_seat)]
    seat_claimed: bool,
    native_damage: Option<[Rect; 4]>,
    edited: bool,
    entry: Entry,
    draft: Text<512>,
    pack: appview::checklist::Focus,
    keys: Option<Keypad>,
    scroll: i32,
    reveal: bool,
    notice: Option<(Text<64>, Text<192>)>,
}
impl<'a, 'b, S: Store, C: Channel> Front<'a, 'b, S, C> {
    pub fn new(workspace: &'a mut Workspace<'b>, portal: &'a mut Portal<S, C>, cpu: Cpu) -> Self {
        workspace.app_library = true;
        Self {
            workspace,
            owner: portal.session(),
            portal,
            cpu,
            focus: None,
            all_apps: false,
            active: None,
            offer: None,
            location: None,
            grants: Rights::NONE,
            page: Page::Library,
            painted: None,
            sequence: 1,
            #[cfg(rar_seat)]
            seat_claimed: false,
            native_damage: None,
            edited: false,
            entry: Entry::EMPTY,
            draft: Text::EMPTY,
            pack: appview::checklist::Focus::default(),
            keys: None,
            scroll: 0,
            reveal: true,
            notice: None,
        }
    }
    pub fn page(&self) -> Page {
        self.page
    }
    pub fn scroll_offset(&self) -> i32 {
        self.scroll
    }
    #[cfg(test)]
    pub fn advance_sequence_for_test(&mut self, n: u64) {
        assert!(n > self.sequence && n <= GENERATION_MAX);
        self.sequence = n;
        self.painted = None;
    }
    pub fn sequence(&self) -> u64 {
        self.sequence
    }
    pub fn active(&self) -> Option<Start> {
        self.active
    }
    pub fn access(&self) -> Rights {
        self.grants
    }
    pub fn notice(&self) -> Option<(&str, &str)> {
        self.notice.as_ref().map(|(a, b)| (a.as_str(), b.as_str()))
    }
    pub fn draft(&self) -> &str {
        self.draft.as_str()
    }
    pub fn keyboard(&self) -> Option<(Keys, Return)> {
        self.keys.map(|k| {
            (
                k.page,
                if self.pack.field() {
                    Return::Save
                } else {
                    k.recipient.primary()
                },
            )
        })
    }
    pub fn checklist_focus(&self) -> appview::checklist::Focus {
        self.pack
    }
    fn orientation(&self) -> Orientation {
        let d = self.workspace.seat.layout();
        Orientation::from_size(d.width, d.height)
    }
    pub fn screen(&self) -> Rect {
        let d = self.workspace.seat.layout();
        Rect::new(0, 0, d.width.into(), d.height.into())
    }
    fn unsaved(&self) -> bool {
        !self.draft.is_empty() || self.pack.editing.is_some() || self.portal.editor_dirty()
    }
    pub fn window(&self) -> Result<Window> {
        let start = self.active.ok_or(Error::Closed)?;
        let d = self.workspace.seat.layout();
        let mut w = Window::new(
            d.width,
            d.height,
            self.workspace.preferences,
            start.item,
            self.portal.selected()?.route,
        )?;
        if start.item == Item::Card {
            w.upgrade &= self.keys.is_none() && !self.portal.editor_dirty();
        } else if matches!(start.item, Item::Sum | Item::Packing) {
            w.upgrade = !self.unsaved() && self.portal.waiting_for_line();
        } else if library::multiple(self.portal.selected()?) {
            w.upgrade &= self.keys.is_none() && self.portal.editor_ready();
        }
        w.unsaved = self.unsaved();
        w.selection = self.entry.selection;
        w.history = self.scroll;
        if self.keys.is_some() {
            w.editing()
        } else {
            Ok(w)
        }
    }
    pub fn profile(&self) -> Option<Profile> {
        Profile::session(self.portal.session())
    }
    /// One-based position in the trusted controls. Zero indicates no
    /// keyboard selection. A stale selection cannot name a hidden row.
    pub fn picker(&self) -> Result<(bool, u8)> {
        let d = self.drawer()?;
        let index = match self.focus {
            Some(target) => {
                d.controls()
                    .iter()
                    .position(|c| c.target == target)
                    .ok_or(Error::Stale)?
                    + 1
            }
            None => 0,
        };
        Ok((d.all_apps, u8::try_from(index).map_err(|_| Error::Bounds)?))
    }
    pub fn drawer(&self) -> Result<Drawer> {
        if self.owner != self.portal.session() && self.page != Page::Library {
            return Err(Error::Stale);
        }
        let panel = match self.page {
            Page::Profiles => Some(Panel::Profiles),
            Page::Discard if self.unsaved() => {
                Some(Panel::Discard(self.active.ok_or(Error::Closed)?.item))
            }
            Page::Discard => return Err(Error::Stale),
            Page::Access => {
                let start = self.active.ok_or(Error::Closed)?;
                let choice = self.portal.selected()?;
                if start.cpu != choice.release.cpu || !choice.release.request.allows(self.grants) {
                    return Err(Error::Denied);
                }
                Some(Panel::Access(Access {
                    item: start.item,
                    cpu: choice.release.cpu,
                    version: choice.release.version,
                    route: choice.route,
                    rights: self.grants,
                }))
            }
            _ => None,
        };
        let review = match self.page {
            Page::Library | Page::Access | Page::Profiles | Page::Discard => None,
            Page::Sheet(r) => Some(r),
            _ => return Err(Error::State),
        };
        let d = self.workspace.seat.layout();
        Drawer::new(d.width, d.height, self.workspace.preferences, review)?
            .catalog(self.all_apps && self.page == Page::Library)?
            .bind(self.profile(), panel)
    }
    fn validate(&mut self) -> Result<()> {
        self.portal.check_worker()?;
        if self.page == Page::Send {
            self.validate_offer()?;
        }
        if self.page == Page::Location {
            self.validate_location()?;
        }
        if self.active.is_some() {
            let id = self.portal.command(Action::Finish).invocation;
            if self.portal.catalog().consented(id)? != self.grants {
                return Err(Error::Revoked);
            }
        }
        if self.owner != self.portal.session()
            && !matches!(self.page, Page::Library | Page::Native | Page::Problem(_))
        {
            return Err(Error::Stale);
        }
        Ok(())
    }
    fn stamp(&self) -> Stamp {
        let command = self.portal.command(Action::Finish);
        Stamp {
            owner: self.portal.session(),
            display: self.workspace.seat.epoch(),
            invocation: command.invocation,
            epoch: command.epoch,
        }
    }
    fn show(&mut self, page: Page) {
        self.end_drag();
        self.page = page;
        if page != Page::Send {
            self.offer = None;
        }
        if page != Page::Location {
            self.location = None;
        }
        self.keys = None;
        self.focus = None;
        self.painted = None;
        // Asynchronous storage or lease changes have no input damage.
        self.native_damage = None;
        self.edited = false;
        self.workspace.leave_surface();
        self.scroll = 0;
        self.reveal = true;
        self.notice = None;
    }
    fn retire(&mut self) {
        if self.owner != self.portal.session() {
            self.all_apps = false;
        }
        self.owner = self.portal.session();
        self.active = None;
        self.grants = Rights::NONE;
        self.draft.clear();
        self.pack = appview::checklist::Focus::default();
        self.entry.clear();
        self.show(Page::Library);
    }
    /// Transport faults or uncertain effects revoke the presentation
    /// without sending any application input a second time.
    pub fn problem(&mut self, e: Error) {
        if self.portal.discard().is_err() {
            self.portal.catalog().lock();
        }
        self.retire();
        self.show(Page::Problem(e));
    }
    /// Complete a requested save or close only once native changes are
    /// durable. A failed close must bring back the still-editable workspace.
    pub fn checkpoint(
        &mut self,
        change: Change,
        commit: impl FnOnce(&Tree<'_>) -> core::result::Result<(), FileError>,
    ) -> core::result::Result<(), Failure> {
        if self.pending_offer() {
            if change != Change::Save {
                return Err(Failure::Busy);
            }
            return self.commit_offer(commit);
        }
        if matches!(change, Change::Save | Change::Finish)
            && self.workspace.dirty()
            && let Err(error) = self.workspace.save(commit)
        {
            // A Finish has already retired the app. Save is native-only.
            if self.active.is_none() {
                self.show(Page::Native);
            }
            return Err(error);
        }
        Ok(())
    }

    /// An unconfirmed background write freezes the shared channel. Dismiss
    /// the app and invalidate even a partially received gesture. Preserve the
    /// draft and surface the storage status on the native workspace.
    pub fn autosave(
        &mut self,
        now: u64,
        commit: impl FnOnce(&Tree<'_>) -> core::result::Result<(), FileError>,
    ) -> Result<bool> {
        match self.workspace.autosave(now, commit) {
            Ok(saved) => Ok(saved && self.page == Page::Native),
            Err(_) => {
                if self.active.is_some() {
                    self.problem(Error::Uncertain);
                }
                self.sequence = self.sequence.checked_add(1).ok_or(Error::Budget)?;
                self.show(Page::Native);
                Ok(true)
            }
        }
    }
    /// Called while awaiting input, even when a confirmation is open.
    pub fn tick(&mut self, now: u64) -> Result<bool> {
        // Cancel pending consent even on reactivation of the same account.
        // A profile selected here updates its binding synchronously below.
        if self.owner != self.portal.session() {
            self.sequence = self.sequence.checked_add(1).ok_or(Error::Budget)?;
            self.owner = self.portal.session();
            self.all_apps = false;
            self.workspace.leave_surface();
            self.painted = None;
            self.native_damage = None;
            if !matches!(self.page, Page::Native | Page::Problem(_)) {
                if self.portal.discard().is_err() {
                    self.portal.catalog().lock();
                }
                self.retire();
            }
            // Native drafts and problem text survive, but the old stamp
            // cannot accept input. Always request a fresh presentation.
            return Ok(true);
        }
        if self.active.is_none() {
            return Ok(false);
        }
        let retired = match self.portal.tick(now) {
            Ok(false) if self.validate().is_err() => {
                // Discard cached contents and outstanding actions even if
                // only one right was externally withdrawn.
                if self.portal.discard().is_err() {
                    self.portal.catalog().lock();
                }
                true
            }
            Ok(v) => v,
            Err(e) => {
                self.problem(e);
                true
            }
        };
        if !retired && self.expired_location(now) {
            self.sequence = self.sequence.checked_add(1).ok_or(Error::Budget)?;
            if let Err(e) = self.answer_location(super::contract::view::Answer::Cancel) {
                self.problem(e);
            }
            return Ok(true);
        }
        if !retired {
            return Ok(false);
        }
        self.sequence = self.sequence.checked_add(1).ok_or(Error::Budget)?;
        self.retire();
        Ok(true)
    }
    fn review(&mut self, item: Item, update: bool) -> Result<()> {
        if self.portal.failed() {
            return Err(Error::Closed);
        }
        let mut start = Start {
            item,
            cpu: self.cpu,
            preference: Preference::Automatic,
        };
        let mut choice = match catalog::select::<()>(None, true, || library::review(start))? {
            Selection::Worker(choice) => choice,
            Selection::Native(_) => return Err(Error::Policy),
        };
        if !update
            && item.upgrade().is_some()
            && let Some(installed) = self.portal.catalog().installed(choice)?
        {
            // Selection starts at the first release. Never silently jump
            // ahead of what this profile previously approved.
            while choice.release.version < installed {
                let prior = choice.release;
                start.item = start.item.upgrade().ok_or(Error::Rollback)?;
                choice = library::review(start)?;
                let next = choice.release;
                if next.version <= prior.version
                    || prior.name != next.name
                    || prior.origin != next.origin
                    || prior.issuer != next.issuer
                {
                    return Err(Error::Policy);
                }
            }
            if choice.release.version != installed {
                return Err(Error::Rollback);
            }
        }
        let review = Review::new(
            start,
            choice.route,
            choice.release.request,
            update.then_some(self.grants),
        )?;
        self.show(Page::Sheet(review));
        Ok(())
    }
    fn select(&mut self, target: Target, now: u64) -> Result<()> {
        match (self.page, target) {
            (Page::Library, Target::Native(app)) => {
                let Selection::Native(resolved) =
                    catalog::select(Some(app), !self.portal.failed(), || Err(Error::State))?
                else {
                    return Err(Error::Policy);
                };
                self.workspace.switch(resolved).map_err(|_| Error::State)?;
                self.show(Page::Native);
            }
            (Page::Library, Target::Browse) => {
                self.all_apps = !self.all_apps;
                self.show(Page::Library);
            }
            (Page::Library, Target::Package(item)) => self.review(item, false)?,
            (Page::Library, Target::Profiles)
                if self.profile().is_some() && self.active.is_none() =>
            {
                self.show(Page::Profiles)
            }
            (Page::Profiles, Target::Choose(choice)) => {
                if self.active.is_some() || self.portal.catalog().invocation().is_some() {
                    return Err(Error::State);
                }
                if self.profile().ok_or(Error::Denied)? != choice {
                    self.portal.catalog().account(choice.slot())?;
                    if self.profile() != Some(choice) {
                        self.portal.catalog().lock();
                        return Err(Error::State);
                    }
                }
                self.retire();
            }
            (Page::Profiles, Target::Cancel) => self.show(Page::Library),
            (Page::Access | Page::Discard, Target::Cancel) => self.return_to_app()?,
            (Page::Discard, Target::Discard) if self.unsaved() => self.invoke(Action::Finish)?,
            (Page::Access, Target::EndAccess) => {
                self.portal.discard()?;
                self.retire();
            }
            (Page::Sheet(r), Target::Cancel) if r.update => self.return_to_app()?,
            (Page::Sheet(_), Target::Cancel) => self.show(Page::Library),
            (Page::Sheet(mut r), Target::Toggle(right)) => {
                r.toggle(right)?;
                self.page = Page::Sheet(r);
            }
            (Page::Sheet(mut r), Target::Route) => {
                r.route();
                self.page = Page::Sheet(r);
            }
            (Page::Sheet(r), Target::Confirm) => {
                let choice = library::review(r.start)?;
                if choice.route != r.selected() {
                    return Err(Error::Policy);
                }
                let result = if r.update {
                    self.portal
                        .update_in(r.start, r.rights, self.orientation())?
                } else {
                    self.portal.start_in(
                        r.start,
                        r.rights,
                        now.checked_add(GRANT_TICKS).ok_or(Error::Budget)?,
                        USES,
                        self.orientation(),
                    )?
                };
                self.active = Some(r.start);
                self.grants = if result == Delivery::Visible {
                    let id = self.portal.command(Action::Finish).invocation;
                    let approved = self.portal.catalog().consented(id)?;
                    if !r.rights.allows(approved) {
                        return Err(Error::Denied);
                    }
                    approved
                } else {
                    Rights::NONE
                };
                self.draft.clear();
                self.pack = appview::checklist::Focus::default();
                self.entry.clear();
                self.show(Page::Application);
                self.complete(result)?;
            }
            _ => return Err(Error::Denied),
        }
        Ok(())
    }
    fn return_to_app(&mut self) -> Result<()> {
        self.show(Page::Application);
        self.receive_notice()
    }
    fn receive_notice(&mut self) -> Result<()> {
        // Leave notices with the broker while a trusted decision is
        // visible. The broker checks owner, lease and expiry on delivery.
        if self.page == Page::Application
            && self.portal.phase() == Phase::Foreground
            && self.notice.is_none()
            && self.grants.allows(Rights::NOTIFY)
        {
            let id = self.portal.command(Action::Finish).invocation;
            if let Some(n) = self.portal.catalog().notice(id)? {
                self.notice = Some((Text::new(n.title())?, Text::new(n.body())?));
            }
        }
        Ok(())
    }
    fn complete(&mut self, result: Delivery) -> Result<()> {
        self.reveal = true;
        match result {
            Delivery::Visible => self.receive_notice()?,
            Delivery::Offer(text) => self.begin_offer(text)?,
            Delivery::Prompt(deadline) => self.begin_location(deadline)?,
            Delivery::Hidden(_) => {
                self.keys = None;
                self.notice = None;
            }
            Delivery::Finished => self.retire(),
            Delivery::Refused(e) => {
                self.retire();
                self.show(Page::Problem(e));
            }
        }
        if let Some(keys) = self.keys
            && (self.notice.is_some() || self.recipient()? != Some(keys.recipient))
        {
            self.keys = None;
        }
        Ok(())
    }
    fn invoke(&mut self, action: Action) -> Result<()> {
        let result = self.portal.act(action)?;
        if matches!(action, Action::Keys(_) | Action::Eof | Action::Drain) {
            self.scroll = 0;
        }
        self.complete(result)
    }
    fn press(&mut self, target: Hit, x: i32, y: i32) -> Result<()> {
        let foreground = self.portal.phase() == Phase::Foreground;
        let w = self.window()?;
        match target {
            Hit::Access => {
                self.show(Page::Access);
                Ok(())
            }
            Hit::Close | Hit::Library if w.unsaved => {
                self.show(Page::Discard);
                Ok(())
            }
            Hit::Close | Hit::Library => self.invoke(Action::Finish),
            Hit::Back if self.keys.is_some() => {
                self.dismiss_keys();
                Ok(())
            }
            Hit::Back if w.unsaved && (!foreground || !self.portal.detail()) => {
                self.show(Page::Discard);
                Ok(())
            }
            Hit::Back if !foreground || self.portal.picture()?.state().is_some() => {
                self.invoke(Action::Finish)
            }
            Hit::Back => self.invoke(Action::Event(Input::Back)),
            Hit::Pause if !foreground => self.invoke(Action::Resume(self.orientation())),
            Hit::Pause
                if matches!(
                    self.portal.picture()?.state(),
                    Some(State::Exit(_) | State::Signal(_))
                ) =>
            {
                self.invoke(Action::Finish)
            }
            Hit::Pause => self.invoke(Action::Pause),
            _ if !foreground => Ok(()),
            Hit::Upgrade if w.upgrade => self.review(w.item.upgrade().ok_or(Error::State)?, true),
            Hit::Upgrade => Ok(()),
            Hit::Control(command) => {
                let result = self.portal.deliver(command)?;
                self.complete(result)
            }
            Hit::Body => {
                let picture = self.portal.picture()?;
                match picture.state() {
                    Some(State::Input)
                        if picture.image().is_some() && w.picture().contains(x, y) =>
                    {
                        self.invoke(Action::Keys(Text::new("n")?))
                    }
                    Some(State::Input) if picture.image().is_none() && w.send().contains(x, y) => {
                        self.enter()
                    }
                    Some(State::Output) => self.invoke(Action::Drain),
                    _ => Ok(()),
                }
            }
        }
    }
    fn enter(&mut self) -> Result<()> {
        if self.portal.phase() != Phase::Foreground {
            return Ok(());
        }
        let picture = self.portal.picture()?;
        if picture.packing().is_some() {
            return self.enter_pack();
        }
        match picture.state() {
            Some(State::Input) if picture.image().is_some() => {
                self.invoke(Action::Keys(Text::new("n")?))
            }
            Some(State::Input) => {
                self.dismiss_keys();
                let mut text = self.draft;
                text.push("\n")?;
                self.invoke(Action::Keys(text))?;
                self.draft.clear();
                self.entry.selection = None;
                Ok(())
            }
            Some(State::Output) => self.invoke(Action::Drain),
            None => {
                let Some(node) = picture.controls.focused() else {
                    return Ok(());
                };
                let action = if node.clickable {
                    Input::Activate(node.id)
                } else {
                    Input::Next
                };
                self.invoke(Action::Event(action))
            }
            _ => self.invoke(Action::Finish),
        }
    }
    fn recipient(&mut self) -> Result<Option<Recipient>> {
        if self.page != Page::Application || self.portal.phase() != Phase::Foreground {
            return Ok(None);
        }
        let picture = self.portal.picture()?;
        Ok(match picture.state() {
            _ if picture.packing().is_some() => self.pack.field().then_some(Recipient::Line),
            Some(State::Input) if picture.image().is_none() => Some(Recipient::Line),
            None => picture
                .controls
                .focused()
                .filter(|n| n.role == Role::Edit && picture.controls.available(n.id))
                .map(|n| Recipient::Field(n.id)),
            _ => None,
        })
    }
    fn dismiss_keys(&mut self) {
        self.keys = None;
        self.reveal = true;
    }
    fn type_key(&mut self, mut keys: Keypad, action: KeyAction) -> Result<()> {
        if self.recipient()? != Some(keys.recipient) {
            self.dismiss_keys();
            return Ok(());
        }
        match action {
            KeyAction::Shift | KeyAction::Layer => {
                keys.page.toggle(action);
                self.keys = Some(keys);
            }
            KeyAction::Key(c) => {
                keys.page.consumed();
                self.keys = Some(keys);
                self.text(Some(c.encode_utf8(&mut [0; 4])))?;
            }
            KeyAction::Erase => self.text(None)?,
            KeyAction::Keyboard => self.dismiss_keys(),
            KeyAction::Submit if keys.recipient == Recipient::Line => self.enter()?,
            KeyAction::Submit => self.dismiss_keys(),
            _ => return Err(Error::State),
        }
        Ok(())
    }
    fn tap(&mut self, x: i32, y: i32, now: u64, touch: bool) -> Result<()> {
        if self.notice.take().is_some() {
            return Ok(());
        }
        match self.page {
            Page::Library | Page::Sheet(_) | Page::Profiles | Page::Access | Page::Discard => {
                if let Some(target) = self.drawer()?.hit(x, y) {
                    self.focus = None;
                    self.select(target, now)?;
                }
            }
            Page::Send => self.tap_offer(x, y, now)?,
            Page::Location => self.tap_location(x, y)?,
            Page::Application => {
                let region = keyboard::bounds(self.screen());
                if let Some(keys) = self.keys
                    && region.contains(x, y)
                {
                    if let Some(action) = keys.page.hit(region, x, y) {
                        self.type_key(keys, action)?;
                    }
                    return Ok(());
                }
                let w = self.window()?;
                let mut target = w.hit(x, y);
                let mut request = None;
                if target == Some(Hit::Body) && self.portal.phase() == Phase::Foreground {
                    let picture = self.portal.picture()?;
                    if picture.packing().is_some() {
                        return self.tap_pack(w, x, y, touch);
                    }
                    if picture.state().is_none() {
                        let layout = Layout::new(w, &picture.controls, self.scroll, false)?;
                        target = layout.hit(x, y);
                        if let Some(Hit::Control(cmd)) = target
                            && let Action::Event(Input::Focus(id) | Input::Activate(id)) =
                                cmd.action
                            && picture
                                .controls
                                .find(id)
                                .is_some_and(|w| w.role == Role::Edit)
                        {
                            request = Some(Recipient::Field(id));
                        }
                    } else if picture.state() == Some(State::Input)
                        && picture.image().is_none()
                        && w.field().contains(x, y)
                        && !w.send().contains(x, y)
                    {
                        request = Some(Recipient::Line);
                    }
                }
                if let Some(hit) = target {
                    let position = request.filter(|recipient| {
                        !touch || self.keys.is_some_and(|k| k.recipient == *recipient)
                    });
                    let caret = if let Some(recipient) = position {
                        self.hit_caret(recipient, x)?
                            .map(|(at, text)| (recipient, at, text))
                    } else {
                        None
                    };
                    self.press(hit, x, y)?;
                    if let Some((recipient, at, text)) = caret {
                        self.position_caret(recipient, at, text)?;
                    }
                    if touch
                        && let Some(recipient) = request
                        && self.notice.is_none()
                        && self.recipient()? == Some(recipient)
                    {
                        if self.keys.is_none_or(|k| k.recipient != recipient) {
                            self.keys = Some(Keypad {
                                recipient,
                                page: Keys::Letters,
                            });
                        }
                        self.reveal = true;
                    }
                }
            }
            Page::Problem(_) => self.show(Page::Library),
            Page::Native => return Err(Error::State),
        }
        Ok(())
    }
    fn key(&mut self, key: u8, now: u64) -> Result<()> {
        if self.notice.take().is_some() {
            return Ok(());
        }
        match self.page {
            Page::Library | Page::Sheet(_) | Page::Profiles | Page::Access | Page::Discard => {
                match key {
                    1 => {
                        if let Some(target) = self.focus {
                            self.select(target, now)?;
                        }
                    }
                    2 if self.page != Page::Library => self.select(Target::Cancel, now)?,
                    2 if self.all_apps => self.select(Target::Browse, now)?,
                    21 if self.page == Page::Library => self.select(Target::Browse, now)?,
                    20 if self.page == Page::Library && self.profile().is_some() => {
                        self.select(Target::Profiles, now)?
                    }
                    3 | 4 | 10..=13 => {
                        self.focus =
                            Some(self.drawer()?.focus(self.focus, matches!(key, 3 | 11 | 13)))
                    }
                    _ => (),
                }
            }
            Page::Send => self.key_offer(key, now)?,
            Page::Location => self.key_location(key)?,
            Page::Application => {
                let visible = self.portal.phase() == Phase::Foreground;
                match key {
                    1 if !visible => self.invoke(Action::Resume(self.orientation()))?,
                    1 => self.enter()?,
                    2 => self.press(Hit::Back, 0, 0)?,
                    19 => self.press(Hit::Pause, 0, 0)?,
                    20 => self.press(Hit::Access, 0, 0)?,
                    _ if !visible => (),
                    3 | 4 | 10..=13
                        if self.portal.picture()?.packing().is_some()
                            && (self.pack.editing.is_none() || !matches!(key, 10 | 11)) =>
                    {
                        self.dismiss_keys();
                        self.pack.navigate(key);
                    }
                    18 if self.portal.picture()?.packing().is_some() => self.edit_key(key)?,
                    3 | 4 if self.portal.picture()?.state().is_none() => {
                        self.invoke(Action::Event(if key == 3 {
                            Input::Next
                        } else {
                            Input::Previous
                        }))?
                    }
                    5 => self.text(None)?,
                    10 | 11 | 14 | 15 | 21 | 22 | 25..=30 => self.edit_key(key)?,
                    18 if self.portal.picture()?.state().is_none() => self.edit_key(key)?,
                    #[cfg(rar_seat)]
                    attached::DELETE_FORWARD
                        if !self.draft.is_empty() && self.portal.waiting_for_line() =>
                    {
                        self.edit_key(18)?
                    }
                    8 => self.press(Hit::Upgrade, 0, 0)?,
                    16 | 17 => {
                        let window = self.window()?;
                        let pic = self.portal.picture()?;
                        self.reveal = false;
                        let delta = if key == 16 { 48 } else { -48 };
                        if let Some(state) = pic.state() {
                            if pic.image().is_none() && pic.packing().is_none() {
                                self.scroll = appview::console_page(
                                    window,
                                    state,
                                    pic.stdout(),
                                    pic.stderr(),
                                    key == 16,
                                );
                            }
                        } else {
                            self.scroll = (self.scroll - delta).max(0);
                        }
                    }
                    18 if self.draft.is_empty()
                        && self.portal.picture()?.state() == Some(State::Input) =>
                    {
                        self.invoke(Action::Eof)?
                    }
                    _ => (),
                }
            }
            Page::Problem(_) => self.show(Page::Library),
            Page::Native => return Err(Error::State),
        }
        Ok(())
    }
    fn dispatch(&mut self, frame: Frame<'_>, now: u64) -> Result<Change> {
        if !matches!(frame.event, Event::Contact { .. }) {
            self.end_drag();
        }
        if frame.event == Event::Stop {
            if self.active.is_some() {
                if self.unsaved() {
                    self.show(Page::Discard);
                    return Ok(Change::View);
                }
                self.invoke(Action::Finish)?;
                if matches!(self.page, Page::Problem(_)) {
                    return Ok(Change::View);
                }
            }
            return Ok(Change::Finish);
        }
        let logical = Frame {
            epoch: self.workspace.seat.epoch(),
            event: frame.event,
        };
        if self.page == Page::Native || matches!(frame.event, Event::Change(_) | Event::Scale(_)) {
            let result = input::frame(self.workspace, logical, now);
            return Ok(match result {
                Ok(Dispatch::Mode) => {
                    self.dismiss_keys();
                    self.reflow_offer();
                    self.reflow_location();
                    // On shorter screens the last shortcut may disappear.
                    // Keep the selection visible before accepting Enter.
                    if self.page == Page::Library
                        && let Some(Target::Package(item)) = self.focus
                        && !self
                            .drawer()?
                            .controls()
                            .iter()
                            .any(|c| c.target == Target::Package(item))
                    {
                        self.all_apps = true;
                    }
                    if self.active.is_some() && self.portal.phase() == Phase::Foreground {
                        self.invoke(Action::Resize(self.orientation()))?;
                    }
                    Change::Mode
                }
                Ok(Dispatch::Applications) => {
                    self.show(Page::Library);
                    Change::View
                }
                Ok(Dispatch::Save) => Change::Save,
                Ok(Dispatch::Edit(areas)) => {
                    self.native_damage = Some(areas);
                    Change::View
                }
                Ok(Dispatch::Redraw(area)) => {
                    self.native_damage =
                        Some([area, Rect::default(), Rect::default(), Rect::default()]);
                    Change::View
                }
                Ok(Dispatch::Ignored) => Change::Ignored,
                _ => Change::View,
            });
        }
        match frame.event {
            Event::Contact { .. } if !self.drag(frame.event)? => return Ok(Change::Ignored),
            Event::Contact { .. } => (),
            Event::Touch(x, y) | Event::Pointer(x, y) | Event::Click(x, y) => {
                let touch = matches!(frame.event, Event::Touch(..));
                let click = !matches!(frame.event, Event::Pointer(..));
                let seat = &mut self.workspace.seat;
                let mut contact = Contact {
                    display: seat.active().id,
                    epoch: seat.epoch(),
                    device: if touch { TOUCH } else { POINTER },
                    phase: if click {
                        display::Phase::Down
                    } else {
                        display::Phase::Move
                    },
                    position: Point { x, y },
                    slot: 0,
                };
                let Ok(Some(point)) = seat.contact(contact) else {
                    return Ok(Change::Ignored);
                };
                self.workspace.cursor = (!touch).then_some(point);
                if click {
                    contact.phase = display::Phase::Up;
                    if seat.contact(contact) != Ok(Some(point)) {
                        return Ok(Change::Ignored);
                    }
                    self.tap(point.x.into(), point.y.into(), now, touch)?;
                }
            }
            Event::Key(code) if self.workspace.seat.inputs() & KEYBOARD != 0 => {
                self.key(code, now)?
            }
            Event::Text(device, value)
                if self.workspace.seat.inputs() & device != 0
                    && matches!(device, KEYBOARD | TOUCH)
                    && self.page == Page::Application
                    && self.notice.is_none() =>
            {
                self.text(Some(value))?
            }
            _ => return Ok(Change::Ignored),
        }
        Ok(if self.pending_offer() {
            Change::Save
        } else {
            Change::View
        })
    }

    /// The final representable generation has room only for a clean
    /// shutdown. Never ask for input if it could require another answer.
    pub fn exhausted(&self) -> bool {
        self.sequence > GENERATION_MAX
            || (self.sequence == GENERATION_MAX
                && (self.unsaved()
                    || self.workspace.dirty()
                    || matches!(
                        self.page,
                        Page::Sheet(_)
                            | Page::Discard
                            | Page::Profiles
                            | Page::Access
                            | Page::Send
                            | Page::Location
                    )))
    }

    /// Reject stale events before any handler. A successful dispatch
    /// cannot be repeated between paints, even when it leaves the app epoch
    /// alone (for example a pointer move or a permission toggle).
    pub fn event(&mut self, frame: Frame<'_>, now: u64) -> Result<Change> {
        let retired = self.tick(now)?;
        if self.exhausted() {
            return Err(Error::Budget);
        }
        if retired || frame.epoch != self.sequence || self.painted != Some(self.stamp()) {
            return Err(Error::Stale);
        }
        if self.pending_offer() {
            return Err(Error::State);
        }
        if self.sequence == GENERATION_MAX && frame.event != Event::Stop {
            return Err(Error::Budget);
        }
        self.sequence += 1;
        self.painted = None;
        self.native_damage = None;
        self.edited = false;
        let change = match self.dispatch(frame, now) {
            Ok(c) => c,
            Err(e) => {
                self.problem(e);
                Change::View
            }
        };
        if change != Change::Finish && self.exhausted() {
            return Err(Error::Budget);
        }
        Ok(change)
    }
    /// The transport has ended. Suppress private content and all further
    /// actions. A pending private draft stays under the original lease
    /// until revocation. Never send an application callback on this path.
    pub fn disconnected(&mut self) {
        if self.page == Page::Location {
            self.portal.catalog().lock();
            self.retire();
        }
        self.sequence = GENERATION_MAX + 1;
        self.show(Page::Problem(Error::Interrupted));
    }
    fn paint_app(&mut self, pixels: &mut [u32], cache: &mut Cache, damage: Rect) -> Result<()> {
        let w = self.window()?;
        let mut canvas =
            Canvas::physical(pixels, self.workspace.seat.active(), cache).ok_or(Error::Bounds)?;
        let ok = if self.portal.phase() == Phase::Foreground {
            let picture = self.portal.picture()?;
            if let Some(list) = picture.packing() {
                let labels = core::array::from_fn(|i| list.rows[i].label.as_str());
                let checked = core::array::from_fn(|i| list.rows[i].checked);
                let draft = self.draft.as_str();
                let model = appview::checklist::Model {
                    labels,
                    checked,
                    draft,
                    focus: self.pack,
                    can_save: super::portal::packing::valid_label(draft),
                };
                appview::draw_on(w, Content::Checklist(model), &mut canvas, damage)
            } else if let Some(image) = picture.image() {
                appview::draw_on(w, Content::Bitmap(image), &mut canvas, damage)
            } else if let Some(state) = picture.state() {
                if self.scroll > 0 {
                    self.scroll = self.scroll.min(appview::console_limit(
                        w,
                        state,
                        picture.stdout(),
                        picture.stderr(),
                    ));
                }
                appview::draw_on(
                    w,
                    Content::Console {
                        state,
                        stdout: picture.stdout(),
                        stderr: picture.stderr(),
                        draft: self.draft.as_str(),
                    },
                    &mut canvas,
                    damage,
                )
            } else {
                let layout = Layout::new(w, &picture.controls, self.scroll, self.reveal)?;
                self.scroll = layout.scroll;
                self.reveal = false;
                appview::draw_on(w, Content::Controls(&layout), &mut canvas, damage)
            }
        } else {
            appview::draw_on(w, Content::Paused, &mut canvas, damage)
        };
        if !ok {
            return Err(Error::Bounds);
        }
        Ok(())
    }
    /// Draw only from a live, checked view. The board checks authorization
    /// again just before handing a finished frame to the physical presenter.
    pub fn paint(&mut self, pixels: &mut [u32], cache: &mut Cache) -> Result<()> {
        self.painted = None;
        self.validate()?;
        self.compose(pixels, cache, self.screen())?;
        self.painted = Some(self.stamp());
        Ok(())
    }
    fn compose(&mut self, pixels: &mut [u32], cache: &mut Cache, area: Rect) -> Result<()> {
        let s = self.screen();
        let display = self.workspace.seat.active();
        match self.page {
            Page::Native => {
                if !render::physical(self.workspace, pixels, cache, area) {
                    return Err(Error::Bounds);
                }
            }
            Page::Library | Page::Sheet(_) | Page::Profiles | Page::Access | Page::Discard => {
                let mut c = Canvas::physical(pixels, display, cache).ok_or(Error::Bounds)?;
                let drawer = self.drawer()?;
                c.clip(area, |c| drawer.draw(c, self.focus));
            }
            Page::Send | Page::Location => {
                let mut c = Canvas::physical(pixels, display, cache).ok_or(Error::Bounds)?;
                let mut result = Ok(());
                c.clip(area, |c| {
                    result = if self.page == Page::Location {
                        self.paint_location(c)
                    } else {
                        self.paint_offer(c)
                    }
                });
                result?;
            }
            Page::Application => self.paint_app(pixels, cache, area)?,
            Page::Problem(e) => {
                let mut c = Canvas::physical(pixels, display, cache).ok_or(Error::Bounds)?;
                c.clip(area, |c| problem(c, s, self.workspace.preferences, e));
            }
        }
        if self.page != Page::Native {
            let mut c = Canvas::physical(pixels, display, cache).ok_or(Error::Bounds)?;
            if let Some((keys, primary)) = self.keyboard() {
                let style = Style::from(self.workspace.preferences);
                c.clip(area, |c| keys.draw(c, keyboard::bounds(s), style, primary));
            }
            if self.page == Page::Application
                && let Some((title, body)) = self.notice()
            {
                let w = self.window()?;
                c.clip(area, |c| message(c, w, title, body));
            }
            if let Some(p) = self.workspace.cursor {
                c.clip(area, |c| art::cursor(c, p.x.into(), p.y.into()));
            }
        }
        Ok(())
    }
}
fn message(c: &mut Canvas<'_>, w: Window, title: &str, body: &str) {
    let st = w.style;
    let p = st.color;
    let width = w.content.w.min(320);
    let r = Rect::new(w.content.center().0 - width / 2, w.content.y, width, 80);
    c.rounded(r, st.item_corner, p.accent);
    c.rounded(r.inset(2, 2), st.item_corner - 2, p.paper);
    let x = r.x + 16;
    c.label(
        Rect::new(x, r.y + 8, r.w - 60, 28),
        title,
        st.label,
        p.accent,
        false,
    );
    c.label(
        Rect::new(x, r.y + 34, r.w - 26, 34),
        body,
        st.body,
        p.ink,
        false,
    );
    let pos = (r.right() - 23, r.y + 23);
    c.path(pos, &[(-4, -4), (4, 4)], 2, p.muted);
    c.path(pos, &[(-4, 4), (4, -4)], 2, p.muted);
}
fn problem(c: &mut Canvas<'_>, s: Rect, prefs: Preferences, error: Error) {
    let st = Style::from(prefs);
    let p = st.color;
    art::backdrop(c, s, st.high_contrast);
    let message = match error {
        Error::Denied | Error::Policy => "Permission denied",
        Error::Revoked | Error::Stale => "Access has expired",
        Error::Signature | Error::Integrity | Error::Rollback => "Verification failed",
        Error::Uncertain => "Save unconfirmed",
        Error::Interrupted => "Input disconnected",
        Error::Offline | Error::Closed => "Service offline",
        Error::Bounds | Error::Budget | Error::Memory => "App limit reached",
        _ => "App unavailable",
    };
    let w = (s.w - 28).min(360);
    let r = Rect::new((s.w - w) / 2, s.h / 2 - 80, w, 160);
    c.rounded(r, st.corner, p.paper);
    c.label(
        Rect::new(r.x + 9, r.y + 14, r.w - 18, 58),
        message,
        Face::strong(16),
        p.ink,
        true,
    );
    let b = Rect::new(r.x + 20, r.bottom() - 68, r.w - 40, 48);
    if error == Error::Interrupted {
        c.label(b, "Session ended", st.label, p.muted, true);
        return;
    }
    c.rounded(b, st.item_corner, p.accent);
    c.label(b, "Back to Apps", st.label, p.on_accent, true);
}
