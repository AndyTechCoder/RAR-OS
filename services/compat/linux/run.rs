//! Bounded two-process scheduler. A blocked call is resumed only if no
//! byte, file offset, receipt, or process disposition has been consumed.
#![forbid(unsafe_code)]
use super::{
    super::Rights,
    Bridge, Error, Preference, Program, Registers, Result, Route, Session, Space,
    abi::*,
    io::{Action, Blocked, Descriptors, Terminal},
};

const SLICE: usize = 256;
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Limits {
    pub instructions: u64,
    pub calls: u32,
    pub children: u16,
}
impl Limits {
    pub const MAX: Self = Self {
        instructions: 8_000_000,
        calls: 4096,
        children: 32,
    };
    fn validate(self) -> Result<()> {
        if self.instructions == 0
            || self.instructions > Self::MAX.instructions
            || self.calls == 0
            || self.calls > Self::MAX.calls
            || self.children > Self::MAX.children
        {
            return Err(Error::Budget);
        }
        Ok(())
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Costs {
    pub instructions: u64,
    pub calls: u32,
    pub children: u16,
    pub peak_mapped: usize,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Status {
    Running,
    Paused,
    Waiting(Blocked),
    Exited(u8),
    Signalled(u8),
}
#[derive(Clone, Copy)]
struct Waiting {
    op: Operation,
    args: [u64; 6],
    reason: Blocked,
}
#[derive(Clone, Copy)]
enum Life {
    Empty,
    Ready,
    Sleep(Waiting),
    Exited(u16),
}
#[derive(Clone, Copy)]
struct Task {
    reg: Registers,
    pid: i32,
    life: Life,
}
impl Task {
    fn finish(&mut self, action: Action, op: Operation, args: [u64; 6]) {
        self.life = match action {
            Action::Done(value) => {
                self.reg.result(value);
                Life::Ready
            }
            Action::Wait(reason) => Life::Sleep(Waiting { op, args, reason }),
        };
    }
}

pub struct Process<'a> {
    program: &'a Program<'a>,
    access: Session<'a>,
    memory: Space<'a>,
    copy: Option<Space<'a>>,
    tasks: [Task; 2],
    fds: Descriptors,
    tty: Terminal,
    next: usize,
    max: Limits,
    remaining: Limits,
    peak: usize,
    paused: bool,
    closed: bool,
}
impl<'a> Process<'a> {
    pub(super) fn start(
        program: &'a Program<'a>,
        pref: Preference,
        bridge: &'a mut dyn Bridge,
        data: &'a mut [u8],
        child: Option<&'a mut [u8]>,
        limits: Limits,
    ) -> Result<Self> {
        limits.validate()?;
        let route = program.route(pref)?;
        let mut memory = Space::load(&program.image, data)?;
        let sp = memory.process_stack(&program.image, program.release.name.as_str())?;
        let reg = Registers::new(program.release.cpu, program.image.entry(), sp);
        let peak = memory.used();
        let mut copy = child.map(|buf| memory.copy_to(buf)).transpose()?;
        if let Some(space) = copy.as_mut() {
            space.clear();
        }
        let access = Session::begin(bridge, &program.release, route)?;
        Ok(Self {
            program,
            access,
            memory,
            copy,
            peak,
            paused: false,
            closed: false,
            tasks: [
                Task {
                    reg,
                    pid: 1,
                    life: Life::Ready,
                },
                Task {
                    reg,
                    pid: 0,
                    life: Life::Empty,
                },
            ],
            fds: Descriptors::new(),
            tty: Terminal::EMPTY,
            next: 0,
            max: limits,
            remaining: limits,
        })
    }
    pub fn route(&self) -> Route {
        self.access.route()
    }
    pub fn revision(&self) -> u64 {
        self.access.revision()
    }
    pub fn invocation(&self) -> u64 {
        self.access.invocation()
    }
    /// Private output snapshot. The trusted presentation endpoint rechecks
    /// the active invocation and owner before any external delivery.
    pub fn terminal(&self) -> &Terminal {
        &self.tty
    }
    pub fn drain(&mut self, errors: bool, out: &mut [u8]) -> usize {
        self.tty.drain(errors, out)
    }
    fn authorized(&mut self) -> Result<()> {
        if let Err(e) = self.access.check(Rights::VIEW) {
            self.abort();
            return Err(e);
        }
        Ok(())
    }
    pub fn input(&mut self, data: &[u8]) -> Result<()> {
        if self.paused || self.closed {
            return Err(Error::Closed);
        }
        self.authorized()?;
        self.tty.push(data)
    }
    pub fn eof(&mut self) -> Result<()> {
        if self.paused || self.closed {
            return Err(Error::Closed);
        }
        self.authorized()?;
        self.tty.finish();
        Ok(())
    }
    pub fn pause(&mut self) -> Result<()> {
        if self.closed || self.paused {
            return Err(Error::State);
        }
        self.paused = true;
        Ok(())
    }
    pub fn resume(&mut self) -> Result<()> {
        if self.closed || !self.paused {
            return Err(Error::State);
        }
        if let Err(e) = self.access.check(Rights::VIEW) {
            self.abort();
            return Err(e);
        }
        self.paused = false;
        Ok(())
    }
    pub fn costs(&self) -> Costs {
        Costs {
            instructions: self.max.instructions - self.remaining.instructions,
            calls: self.max.calls - self.remaining.calls,
            children: self.max.children - self.remaining.children,
            peak_mapped: self.peak,
        }
    }
    fn exited(&self) -> Option<Status> {
        match self.tasks[0].life {
            Life::Exited(n) => Some(if n & 0x7f != 0 {
                Status::Signalled((n & 0x7f) as u8)
            } else {
                Status::Exited((n >> 8) as u8)
            }),
            _ => None,
        }
    }
    fn state(&self) -> Result<Status> {
        if let Some(status) = self.exited() {
            return Ok(status);
        }
        if self.closed {
            return Err(Error::Closed);
        }
        if self.paused {
            return Ok(Status::Paused);
        }
        let mut reason = None;
        for t in &self.tasks {
            match t.life {
                Life::Ready => return Ok(Status::Running),
                Life::Sleep(wait) => {
                    if self.ready(wait.reason) {
                        return Ok(Status::Running);
                    }
                    if wait.reason != Blocked::Child {
                        reason = Some(wait.reason);
                    }
                }
                _ => (),
            }
        }
        reason.map(Status::Waiting).ok_or(Error::State)
    }
    fn ready(&self, reason: Blocked) -> bool {
        if reason == Blocked::Child {
            matches!(self.tasks[1].life, Life::Exited(_))
        } else {
            self.tty.ready(reason)
        }
    }
    // End all execution and discard mutable machine state before publishing
    // the last batch. Keep the lease only for presentation until Drop/abort.
    fn close_all(&mut self) {
        self.closed = true;
        self.memory.clear();
        if let Some(child) = self.copy.as_mut() {
            child.clear();
        }
        for p in 0..2 {
            self.fds.retire(p);
            self.tasks[p].reg = Registers::new(self.program.release.cpu, 0, 0);
            self.tasks[p].life = Life::Empty;
        }
        self.tty.end_input();
    }
    pub fn abort(&mut self) {
        self.access.close();
        self.close_all();
        self.tty = Terminal::EMPTY;
    }
    fn exit(&mut self, p: usize, status: u16) -> Result<()> {
        if status & 127 == 0 {
            self.access.flush()?;
        }
        if p == 0 {
            self.close_all();
        } else {
            self.fds.retire(1);
            if let Some(child) = self.copy.as_mut() {
                child.clear();
            }
            self.tasks[1].reg = Registers::new(self.program.release.cpu, 0, 0);
        }
        self.tasks[p].life = Life::Exited(status);
        Ok(())
    }
    fn spawn(&mut self, p: usize, args: [u64; 6]) -> Result<i64> {
        if !self.access.allowed(Rights::PROCESS)? {
            return Ok(EPERM);
        }
        if args[0] != 17 || args[1] != 0 {
            return Ok(EINVAL);
        }
        if p != 0 || !matches!(self.tasks[1].life, Life::Empty) || self.remaining.children == 0 {
            return Ok(EAGAIN);
        }
        let Some(space) = &mut self.copy else {
            return Ok(EAGAIN);
        };
        space.replicate(&self.memory)?;
        self.fds.inherit();
        let pid = 2 + i32::from(self.max.children - self.remaining.children);
        self.remaining.children -= 1;
        let mut reg = self.tasks[0].reg;
        reg.result(0);
        self.tasks[1] = Task {
            reg,
            pid,
            life: Life::Ready,
        };
        self.peak = self.peak.max(self.memory.used() + space.used());
        Ok(i64::from(pid))
    }
    fn wait(&mut self, p: usize, args: [u64; 6]) -> Result<Action> {
        let [wanted, status, flags, usage, ..] = args;
        if flags as u32 & !1 != 0 || usage != 0 {
            return Ok(Action::Done(EINVAL));
        }
        let child = &mut self.tasks[1];
        if p != 0
            || matches!(child.life, Life::Empty)
            || !(wanted as i32 == -1 || wanted as i32 == child.pid)
        {
            return Ok(Action::Done(ECHILD));
        }
        let Life::Exited(code) = child.life else {
            return Ok(if flags & 1 == 1 {
                Action::Done(0)
            } else {
                Action::Wait(Blocked::Child)
            });
        };
        if status != 0 && self.memory.put(status, 4, u64::from(code)).is_err() {
            return Ok(Action::Done(EFAULT));
        }
        child.life = Life::Empty;
        Ok(Action::Done(i64::from(child.pid)))
    }
    fn kill(&mut self, p: usize, args: [u64; 6]) -> Result<i64> {
        let target = args[0] as i32;
        let signal = args[1] as i32;
        if !matches!(signal, 0 | 9) {
            return Ok(EINVAL);
        }
        let Some(index) = self
            .tasks
            .iter()
            .position(|t| t.pid == target && matches!(t.life, Life::Ready | Life::Sleep(_)))
        else {
            return Ok(ESRCH);
        };
        if index != p && (p != 0 || !self.access.allowed(Rights::PROCESS)?) {
            return Ok(EPERM);
        }
        if signal == 9 {
            self.exit(index, 9)?;
        }
        Ok(0)
    }

    fn dispatch(&mut self, p: usize, op: Operation, args: [u64; 6]) -> Result<()> {
        use Operation::*;
        self.access.check(Rights::VIEW)?;
        let outcome = match op {
            Pid => Action::Done(i64::from(self.tasks[p].pid)),
            Parent => Action::Done(p as i64),
            User => Action::Done(1000),
            Yield => Action::Done(0),
            Deny => Action::Done(EPERM),
            Unknown => Action::Done(ENOSYS),
            Break => {
                let memory = if p == 0 {
                    &mut self.memory
                } else {
                    self.copy.as_mut().ok_or(Error::State)?
                };
                let end = memory.program_break(args[0]);
                let extra = if matches!(self.tasks[1].life, Life::Ready | Life::Sleep(_)) {
                    self.copy.as_ref().map_or(0, Space::used)
                } else {
                    0
                };
                self.peak = self.peak.max(self.memory.used() + extra);
                Action::Done(end as i64)
            }
            Exit => return self.exit(p, u16::from(args[0] as u8) << 8),
            Clone => Action::Done(self.spawn(p, args)?),
            Wait => self.wait(p, args)?,
            Kill => Action::Done(self.kill(p, args)?),
            Read | Write | Open | OpenAt | Close | Seek | Sync | Stat | Dup | Device => {
                let memory = if p == 0 {
                    &mut self.memory
                } else {
                    self.copy.as_mut().ok_or(Error::State)?
                };
                self.fds.dispatch(
                    p,
                    self.program.release.cpu,
                    op,
                    args,
                    memory,
                    &mut self.access,
                    &mut self.tty,
                )?
            }
        };
        if matches!(self.tasks[p].life, Life::Ready | Life::Sleep(_)) {
            self.tasks[p].finish(outcome, op, args);
        }
        Ok(())
    }
    fn one(&mut self, p: usize) -> Result<bool> {
        if let Life::Sleep(wait) = self.tasks[p].life {
            self.dispatch(p, wait.op, wait.args)?;
            return Ok(true);
        }
        let space = if p == 0 {
            &mut self.memory
        } else {
            self.copy.as_mut().ok_or(Error::State)?
        };
        let result = self.program.step(
            self.access.route().original(),
            &mut self.tasks[p].reg,
            space,
            &mut self.remaining.instructions,
        );
        match result {
            Ok(None) => Ok(false),
            Ok(Some((op, args))) => {
                self.remaining.calls = self.remaining.calls.checked_sub(1).ok_or(Error::Budget)?;
                self.dispatch(p, op, args)?;
                Ok(true)
            }
            Err(e @ (Error::Address | Error::Instruction | Error::Execute)) if p == 1 => {
                self.exit(p, if e == Error::Instruction { 4 } else { 11 })?;
                Ok(true)
            }
            Err(e) => Err(e),
        }
    }
    fn run(&mut self, operations: usize) -> Result<Status> {
        if operations == 0 || operations > 131072 {
            return Err(Error::Bounds);
        }
        let status = self.state()?;
        if self.closed || self.paused {
            return Ok(status);
        }
        self.access.check(Rights::VIEW)?;
        self.access.batch();
        let mut steps = 0;
        while steps < operations {
            let mut runnable = None;
            for i in 0..2 {
                let idx = (self.next + i) % 2;
                match self.tasks[idx].life {
                    Life::Ready => {
                        runnable = Some(idx);
                        break;
                    }
                    Life::Sleep(wait) if self.ready(wait.reason) => {
                        runnable = Some(idx);
                        break;
                    }
                    _ => (),
                }
            }
            let Some(p) = runnable else {
                break;
            };
            self.next = p ^ 1;
            for _ in 0..SLICE.min(operations - steps) {
                steps += 1;
                if self.one(p)? {
                    break;
                }
            }
            if self.closed {
                break;
            }
        }
        if !self.closed {
            self.access.check(Rights::VIEW)?;
        }
        self.state()
    }
    pub fn pump(&mut self, operations: usize) -> Result<Status> {
        match self.run(operations) {
            Ok(state) => Ok(state),
            Err(e) => {
                self.abort();
                Err(e)
            }
        }
    }
}
