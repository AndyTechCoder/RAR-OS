//! Runs inside the optional RAR task. All app effect requests cross the
//! channel. Between requests the worker owns only private typed snapshots.
#![forbid(unsafe_code)]
use super::{
    contract::{
        Error, Result, Rights, Text, android,
        bridge::{Bridge, Fix, Opening, Release, Route},
        linux,
        protocol::{Action, Channel, Console, Item, Message, Start, State, Stats},
        signature::Publisher,
        storage::Files,
        view::{Event, Orientation, Phase},
    },
    installed::{self, SIDE, SOURCE},
};
use core::cell::{Cell, RefCell};

const SPACE: usize = 160 * 1024;
pub struct Buffers {
    source: [u8; SOURCE],
    signature: [u8; SIDE],
    publisher: [u8; SIDE],
    dex: [u8; SOURCE],
    scratch: [u8; SOURCE],
    primary: [u8; SPACE],
    child: [u8; SPACE],
}
impl Buffers {
    pub const EMPTY: Self = Self {
        source: [0; SOURCE],
        signature: [0; SIDE],
        publisher: [0; SIDE],
        dex: [0; SOURCE],
        scratch: [0; SOURCE],
        primary: [0; SPACE],
        child: [0; SPACE],
    };
    fn clear(&mut self) {
        self.source.fill(0);
        self.signature.fill(0);
        self.publisher.fill(0);
        self.dex.fill(0);
        self.scratch.fill(0);
        self.primary.fill(0);
        self.child.fill(0);
        core::hint::black_box(self);
    }
}

struct Agent<'a, C> {
    channel: RefCell<&'a mut C>,
    failed: Cell<bool>,
}
struct Proxy<'a, 'b, C>(&'a Agent<'b, C>);
impl<C: Channel> Agent<'_, C> {
    // An unexpected response poisons the conversation. In particular an
    // interrupted request must never race a later principal or route.
    fn request<T>(
        &self,
        message: &Message<'_>,
        reply: impl FnOnce(Message<'_>) -> Option<T>,
    ) -> Result<T> {
        if self.failed.replace(true) {
            return Err(Error::Closed);
        }
        let mut link = self.channel.try_borrow_mut().map_err(|_| Error::State)?;
        link.send(message)?;
        let result = match link.receive()? {
            Message::Rejected(e) => Err(e),
            other => Ok(reply(other).ok_or(Error::State)?),
        };
        link.forget();
        self.failed.set(false);
        result
    }
    fn ack(&self, message: &Message<'_>) -> Result<()> {
        self.request(message, |m| matches!(m, Message::Ok).then_some(()))
    }
    fn next(&self, message: &Message<'_>, id: u64, epoch: u64) -> Result<Action> {
        let command = self.request(message, |reply| match reply {
            Message::Command(cmd) if cmd.invocation == id && cmd.epoch == epoch => Some(cmd),
            _ => None,
        })?;
        Ok(command.action)
    }
}
impl<C: Channel> Bridge for Proxy<'_, '_, C> {
    fn open(&mut self, release: &Release, route: Route) -> Result<Opening> {
        self.0
            .request(&Message::Open(*release, route), |reply| match reply {
                Message::Lease(lease) => Some(lease),
                _ => None,
            })
    }
    fn check(&mut self, id: u64, rights: Rights) -> Result<()> {
        self.0.ack(&Message::Check(id, rights))
    }
    fn commit(&mut self, id: u64, revision: u64, files: &Files) -> Result<u64> {
        let result =
            self.0.request(
                &Message::Commit(id, revision, files.clone()),
                |reply| match reply {
                    Message::Receipt(rev) => Some(rev),
                    _ => None,
                },
            );
        if self.0.failed.get() {
            return Err(Error::Uncertain);
        }
        result
    }
    fn position(&mut self, id: u64, precise: bool) -> Result<Fix> {
        self.0
            .request(&Message::Position(id, precise), |reply| match reply {
                Message::Location(fix) => Some(fix),
                _ => None,
            })
    }
    fn notify(&mut self, id: u64, n: u32, title: &str, body: &str) -> Result<()> {
        self.0
            .ack(&Message::Notify(id, n, Text::new(title)?, Text::new(body)?))
    }
    fn close(&mut self, id: u64) {
        if self.0.ack(&Message::Close(id)).is_err() {
            self.0.failed.set(true);
        }
    }
}

impl<C: Channel> Agent<'_, C> {
    #[inline(never)]
    fn activity(
        &self,
        program: &android::Program<'_>,
        start: Start,
        orientation: Orientation,
        data: &mut [u8],
        plan: &mut android::Plan,
    ) -> Result<()> {
        let mut proxy = Proxy(self);
        let mut a = program.start_in(
            start.preference,
            &mut proxy,
            data,
            plan,
            android::Limits::MAX,
            orientation,
        )?;
        let invocation = a.invocation();
        loop {
            let epoch = a.view().epoch;
            let action = match a.phase() {
                Phase::Destroyed => return Ok(()),
                Phase::Foreground => {
                    let c = a.costs();
                    let stats = Stats {
                        instructions: c.instructions,
                        native: c.native_instructions,
                        calls: c.services,
                        translated: c.plan_operations as u32,
                        peak: c.peak_objects as u32,
                        revision: a.revision(),
                        timeline: program.manifest().detail.is_some().then_some(c.timeline),
                    };
                    let offer = a.take_share()?;
                    self.next(
                        &Message::View(a.view().clone(), stats, offer),
                        invocation,
                        epoch,
                    )?
                }
                Phase::Paused if a.question().is_some() => {
                    let q = a.question().ok_or(Error::State)?;
                    self.next(&Message::Prompt(invocation, epoch, q), invocation, epoch)?
                }
                phase @ (Phase::Paused | Phase::Stopped) => self.next(
                    &Message::Hidden(invocation, epoch, phase),
                    invocation,
                    epoch,
                )?,
                _ => return Err(Error::State),
            };
            match action {
                Action::Event(input) => a.deliver(Event {
                    invocation,
                    epoch,
                    input,
                })?,
                Action::Pause => a.pause()?,
                Action::Resume(o) => a.resume_on(o)?,
                Action::Answer(q, response, o) => a.answer(q, response, o)?,
                Action::Stop => a.stop()?,
                Action::Resize(o) => a.resize_to(o)?,
                Action::Finish => a.finish()?,
                Action::Quiesce => return Ok(()),
                _ => return Err(Error::Policy),
            }
        }
    }
    #[inline(never)]
    fn process(
        &self,
        program: &linux::Program<'_>,
        start: Start,
        mem: &mut [u8],
        child: &mut [u8],
    ) -> Result<()> {
        use linux::{Status, io::Blocked};
        let mut proxy = Proxy(self);
        // Bound the uninterrupted wait for a first frame, even for a
        // process that never blocks and does not request a single service.
        let limits = linux::Limits {
            instructions: 1_500_000,
            calls: 1024,
            children: 8,
        };
        let mut p = program.start(start.preference, &mut proxy, mem, Some(child), limits)?;
        let invocation = p.invocation();
        let mut epoch = 0u64;
        loop {
            let state = match p.pump(131072)? {
                Status::Running => continue,
                Status::Paused => {
                    epoch = epoch.checked_add(1).ok_or(Error::Budget)?;
                    match self.next(
                        &Message::Hidden(invocation, epoch, Phase::Paused),
                        invocation,
                        epoch,
                    )? {
                        Action::Resume(_) => p.resume()?,
                        Action::Finish | Action::Quiesce => return Ok(()),
                        _ => return Err(Error::State),
                    }
                    continue;
                }
                Status::Waiting(Blocked::Input) => State::Input,
                Status::Waiting(Blocked::Output | Blocked::ErrorOutput) => State::Output,
                Status::Waiting(Blocked::Child) => return Err(Error::State),
                Status::Exited(code) => State::Exit(code),
                Status::Signalled(signal) => State::Signal(signal),
            };
            epoch = epoch.checked_add(1).ok_or(Error::Budget)?;
            let c = p.costs();
            let stats = Stats {
                instructions: c.instructions,
                native: 0,
                calls: c.calls.into(),
                translated: if p.route().original() {
                    0
                } else {
                    program.operations() as u32
                },
                peak: c.peak_mapped as u32,
                revision: p.revision(),
                timeline: None,
            };
            let t = p.terminal();
            let frame = Console {
                invocation,
                epoch,
                state,
                stdout: t.stdout(),
                stderr: t.stderr(),
                screen: t.screen().map(|s| &s[..]),
                frame: t.frame(),
            };
            let action = self.next(&Message::Terminal(frame, stats), invocation, epoch)?;
            // The Packing List client consumes a complete response before
            // each new command. Reflow and resume retain that exact response.
            if matches!(start.item, Item::Packing | Item::PackingUpdate)
                && matches!(action, Action::Keys(_) | Action::Eof)
            {
                if state != State::Input {
                    return Err(Error::State);
                }
                let mut out = [0; 2048];
                p.drain(false, &mut out);
                p.drain(true, &mut out);
                out.fill(0);
                core::hint::black_box(out);
            }
            match action {
                Action::Keys(text) => p.input(text.as_bytes())?,
                Action::Eof => p.eof()?,
                Action::Pause => p.pause()?,
                Action::Resize(_) => (),
                Action::Drain if state == State::Output => {
                    let mut out = [0; 2048];
                    p.drain(false, &mut out);
                    p.drain(true, &mut out);
                    out.fill(0);
                    core::hint::black_box(out);
                }
                Action::Finish | Action::Quiesce => return Ok(()),
                _ => return Err(Error::Policy),
            }
        }
    }
    #[inline(never)]
    fn run(&self, start: Start, orientation: Orientation, b: &mut Buffers) -> Result<()> {
        let src = installed::fetch(start, &mut b.source, &mut b.signature)?;
        let pin = installed::pin()?;
        if let Some(sig) = src.signature {
            let publisher = Publisher::open(installed::leaf(&mut b.publisher)?, &pin)?;
            let program = linux::Program::admit(src.original, sig, &publisher)?;
            if program.release().cpu != start.cpu {
                return Err(Error::Policy);
            }
            self.process(&program, start, &mut b.primary, &mut b.child)
        } else {
            let app =
                android::Program::admit(src.original, &pin, start.cpu, &mut b.dex, &mut b.scratch)?;
            // Keep the nonzero instruction sentinel separate from the large
            // zeroed scratch. The ELF loader can zero that entire region
            // without storing it in the boot image. Linux needs no DEX plan.
            let mut plan = android::Plan::EMPTY;
            let result = self.activity(&app, start, orientation, &mut b.primary, &mut plan);
            plan = android::Plan::EMPTY;
            core::hint::black_box(&mut plan);
            result
        }
    }
}

#[derive(Debug, Eq, PartialEq)]
pub enum Step {
    Complete,
    Isolation,
    Shutdown,
}
#[inline(never)]
pub fn serve<C: Channel>(link: &mut C, buffers: &mut Buffers) -> Result<Step> {
    let (orientation, start) = match link.receive()? {
        Message::Start(o, s) => (o, s),
        Message::Isolation => return Ok(Step::Isolation),
        Message::Shutdown => {
            link.forget();
            link.send(&Message::ShutdownReady)?;
            // Never race kernel queue erasure with delivery of the reply.
            let released = matches!(link.receive()?, Message::ShutdownRelease);
            link.forget();
            return if released {
                Ok(Step::Shutdown)
            } else {
                Err(Error::State)
            };
        }
        _ => return Err(Error::State),
    };
    link.forget();
    let agent = Agent {
        channel: RefCell::new(link),
        failed: Cell::new(false),
    };
    let result = agent.run(start, orientation, buffers);
    buffers.clear();
    if agent.failed.get() {
        return Err(Error::Closed);
    }
    agent
        .channel
        .into_inner()
        .send(&Message::Done(result.err()))?;
    Ok(Step::Complete)
}
