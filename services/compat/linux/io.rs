//! File descriptions are shared by cloned descriptor tables. No request
//! can be translated into a host path, OS handle or display mapping.
#![forbid(unsafe_code)]
use super::{
    super::{
        Cpu, Error, Result, Rights, Text,
        cpu::memory::Space,
        session::Session,
        storage::{self, CAPACITY, NAME},
    },
    abi::*,
};

pub const WIDTH: usize = 128;
pub const HEIGHT: usize = 80;
pub const PIXELS: usize = WIDTH * HEIGHT * 4;
const FD: usize = 16;
const FREE: u8 = 255;
const CREATE: u64 = 0x40;
const EXCLUSIVE: u64 = 0x80;
const TRUNCATE: u64 = 0x200;
const APPEND: u64 = 0x400;
const CLOEXEC: u64 = 0x80000;

#[derive(Clone, Copy, Eq, PartialEq, Debug)]
pub enum Blocked {
    Input,
    Output,
    ErrorOutput,
    Child,
}
#[derive(Clone, Copy, Eq, PartialEq, Debug)]
pub(super) enum Action {
    Done(i64),
    Wait(Blocked),
}

enum Fault {
    Errno(i64),
    Fatal(Error),
}
type Value<T> = core::result::Result<T, Fault>;
impl From<i64> for Fault {
    fn from(v: i64) -> Self {
        Self::Errno(v)
    }
}
impl From<Error> for Fault {
    fn from(v: Error) -> Self {
        if v == Error::Denied {
            Self::Errno(EACCES)
        } else {
            Self::Fatal(v)
        }
    }
}

struct Queue<const N: usize> {
    data: [u8; N],
    used: usize,
}
impl<const N: usize> Queue<N> {
    const EMPTY: Self = Self {
        data: [0; N],
        used: 0,
    };
    fn remaining(&self) -> usize {
        N - self.used
    }
    fn append(&mut self, buf: &[u8]) -> Result<()> {
        if buf.len() > self.remaining() {
            return Err(Error::Budget);
        }
        self.data[self.used..self.used + buf.len()].copy_from_slice(buf);
        self.used += buf.len();
        Ok(())
    }
    fn slice(&self) -> &[u8] {
        &self.data[..self.used]
    }
    fn take(&mut self, n: usize) {
        self.data.copy_within(n..self.used, 0);
        self.data[self.used - n..self.used].fill(0);
        self.used -= n;
    }
    fn drain(&mut self, out: &mut [u8]) -> usize {
        let n = out.len().min(self.used);
        out[..n].copy_from_slice(&self.data[..n]);
        self.take(n);
        n
    }
}

pub struct Terminal {
    input: Queue<512>,
    eof: bool,
    output: Queue<2048>,
    errors: Queue<1024>,
    surface: [u8; PIXELS],
    frame: u64,
}
impl Terminal {
    pub const EMPTY: Self = Self {
        input: Queue::EMPTY,
        eof: false,
        output: Queue::EMPTY,
        errors: Queue::EMPTY,
        surface: [0; PIXELS],
        frame: 0,
    };
    pub fn push(&mut self, input: &[u8]) -> Result<()> {
        if self.eof {
            return Err(Error::Closed);
        }
        self.input.append(input)
    }
    pub fn finish(&mut self) {
        self.eof = true;
    }
    pub fn stdout(&self) -> &[u8] {
        self.output.slice()
    }
    pub fn stderr(&self) -> &[u8] {
        self.errors.slice()
    }
    pub fn drain(&mut self, err: bool, out: &mut [u8]) -> usize {
        if err {
            self.errors.drain(out)
        } else {
            self.output.drain(out)
        }
    }
    pub fn screen(&self) -> Option<&[u8]> {
        (self.frame > 0).then_some(&self.surface)
    }
    pub fn frame(&self) -> u64 {
        self.frame
    }
    pub(super) fn ready(&self, reason: Blocked) -> bool {
        match reason {
            Blocked::Input => self.input.used != 0 || self.eof,
            Blocked::Output => self.output.remaining() != 0,
            Blocked::ErrorOutput => self.errors.remaining() != 0,
            Blocked::Child => false,
        }
    }
    pub(super) fn end_input(&mut self) {
        self.input.take(self.input.used);
        self.finish();
    }
}
impl Drop for Terminal {
    fn drop(&mut self) {
        self.end_input();
        self.output.take(self.output.used);
        self.errors.take(self.errors.used);
        self.surface.fill(0);
        core::hint::black_box(self);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Input,
    Output,
    Error,
    File(usize),
    Screen,
}
#[derive(Clone, Copy)]
struct Handle {
    kind: Kind,
    read: bool,
    write: bool,
    append: bool,
    offset: usize,
    refs: u8,
}
impl Handle {
    const EMPTY: Self = Self {
        kind: Kind::Input,
        read: false,
        write: false,
        append: false,
        offset: 0,
        refs: 0,
    };
    fn new(kind: Kind, flags: u64) -> Self {
        Self {
            kind,
            read: flags & 3 != 1,
            write: flags & 3 != 0,
            append: flags & APPEND != 0,
            offset: 0,
            refs: 1,
        }
    }
    fn size(self, s: &Session<'_>) -> Result<usize> {
        Ok(match self.kind {
            Kind::File(i) => s.files().open(i)?.data().len(),
            Kind::Screen => PIXELS,
            _ => 0,
        })
    }
    fn file(self) -> bool {
        matches!(self.kind, Kind::File(_))
    }
}

pub(super) struct Descriptors {
    tables: [[u8; FD]; 2],
    handles: [Handle; 2 * FD],
}
impl Descriptors {
    pub fn new() -> Self {
        let mut d = Self {
            tables: [[FREE; FD]; 2],
            handles: [Handle::EMPTY; 2 * FD],
        };
        for (i, k) in [Kind::Input, Kind::Output, Kind::Error]
            .into_iter()
            .enumerate()
        {
            d.tables[0][i] = i as u8;
            d.handles[i] = Handle::new(k, u64::from(i != 0));
        }
        d
    }
    pub fn inherit(&mut self) {
        self.tables[1] = self.tables[0];
        for h in self.tables[1] {
            if h != FREE {
                self.handles[h as usize].refs += 1;
            }
        }
    }
    pub fn retire(&mut self, p: usize) {
        for i in 0..FD {
            self.close(p, i);
        }
    }
    fn close(&mut self, p: usize, slot: usize) {
        let index = core::mem::replace(&mut self.tables[p][slot], FREE);
        if index != FREE {
            let h = &mut self.handles[index as usize];
            h.refs -= 1;
            if h.refs == 0 {
                *h = Handle::EMPTY;
            }
        }
    }
    fn vacant(&self, p: usize) -> SysResult<usize> {
        self.tables[p].iter().position(|&i| i == FREE).ok_or(EMFILE)
    }
    fn handle(&self, p: usize, fd: u64) -> SysResult<(usize, usize)> {
        let slot = fd as u32 as usize;
        let reference = self.tables[p]
            .get(slot)
            .copied()
            .filter(|&x| x != FREE)
            .ok_or(EBADF)?;
        Ok((slot, reference.into()))
    }
    fn open(
        &mut self,
        p: usize,
        ptr: u64,
        flags: u64,
        mem: &Space<'_>,
        session: &mut Session<'_>,
    ) -> Value<i64> {
        if flags & 3 == 3
            || flags & !(3 | CREATE | EXCLUSIVE | TRUNCATE | APPEND | CLOEXEC) != 0
            || flags & TRUNCATE != 0 && flags & 3 == 0
            || flags & EXCLUSIVE != 0 && flags & CREATE == 0
        {
            return Err(EINVAL.into());
        }
        let name = filename(mem, ptr)?;
        let slot = self.vacant(p)?;
        let index = self
            .handles
            .iter()
            .position(|h| h.refs == 0)
            .ok_or(EMFILE)?;
        let kind = if name.as_str() == "/dev/fb0" {
            if flags & !(3 | CLOEXEC) != 0 {
                return Err(EACCES.into());
            }
            session.check(Rights::VIEW)?;
            Kind::Screen
        } else {
            session.check(Rights::DOCUMENT)?;
            if !storage::valid(name.as_str()) {
                return Err(EACCES.into());
            }
            let id = if let Some(id) = session.files().find(name.as_str()) {
                if flags & EXCLUSIVE != 0 {
                    return Err(EEXIST.into());
                }
                if flags & TRUNCATE != 0 {
                    session.change().edit(id)?.truncate();
                }
                id
            } else {
                if flags & CREATE == 0 {
                    return Err(ENOENT.into());
                }
                if session.files().len() >= storage::FILES {
                    return Err(ENOSPC.into());
                }
                session.change().create(name.as_str())?
            };
            Kind::File(id)
        };
        self.handles[index] = Handle::new(kind, flags);
        self.tables[p][slot] = index as u8;
        Ok(slot as i64)
    }
    fn one(
        &mut self,
        p: usize,
        cpu: Cpu,
        op: Operation,
        args: [u64; 6],
        mem: &mut Space<'_>,
        session: &mut Session<'_>,
        tty: &mut Terminal,
    ) -> Value<Action> {
        use Operation::*;
        let [fd, a, b, ..] = args;
        match op {
            Open => return self.open(p, fd, a, mem, session).map(Action::Done),
            OpenAt => {
                if fd as i32 != -100 {
                    return Err(EACCES.into());
                }
                return self.open(p, a, b, mem, session).map(Action::Done);
            }
            _ => (),
        }
        let (slot, index) = self.handle(p, fd)?;
        let h = self.handles[index];
        if h.file() && op != Close {
            session.check(Rights::DOCUMENT)?;
        }
        let value = match op {
            Dup => {
                let vacant = self.vacant(p)?;
                self.handles[index].refs += 1;
                self.tables[p][vacant] = index as u8;
                vacant as i64
            }
            Close => {
                self.close(p, slot);
                if h.file() && h.write {
                    session.flush()?;
                }
                0
            }
            Sync => {
                if !h.file() {
                    return Err(EINVAL.into());
                }
                session.flush()?;
                0
            }
            Stat => {
                let file = h.file();
                let kind = if file { 0o100600 } else { 0o020600 };
                let mut stat = [0u8; 144];
                stat[..8].copy_from_slice(&1u64.to_le_bytes());
                let ino = match h.kind {
                    Kind::File(i) => 16 + i,
                    Kind::Screen => 4,
                    Kind::Input => 1,
                    Kind::Output => 2,
                    Kind::Error => 3,
                };
                stat[8..16].copy_from_slice(&(ino as u64).to_le_bytes());
                // Arm generic stat has 32-bit st_nlink, AMD64 uses 64 bits.
                let mut word =
                    |at: usize, v: u32| stat[at..at + 4].copy_from_slice(&v.to_le_bytes());
                match cpu {
                    Cpu::Arm64 => {
                        word(16, kind);
                        word(20, 1);
                        word(24, 1000);
                        word(28, 1000);
                    }
                    Cpu::X64 => {
                        word(16, 1);
                        word(24, kind);
                        word(28, 1000);
                        word(32, 1000);
                    }
                }
                let n = if file { h.size(session)? } else { 0 } as u64;
                stat[48..56].copy_from_slice(&n.to_le_bytes());
                stat[56..60].copy_from_slice(&4096u32.to_le_bytes());
                stat[64..72].copy_from_slice(&n.div_ceil(512).to_le_bytes());
                let len = if cpu == Cpu::X64 { 144 } else { 128 };
                mem.write(a, &stat[..len]).map_err(|_| EFAULT)?;
                0
            }
            Device => {
                if h.kind != Kind::Screen || a as u32 != 0x4600 {
                    return Err(ENOTTY.into());
                }
                let mut raw = [0u8; 160];
                for (at, n) in [
                    (0, WIDTH),
                    (4, HEIGHT),
                    (8, WIDTH),
                    (12, HEIGHT),
                    (24, 32),
                    (32, 16),
                    (36, 8),
                    (44, 8),
                    (48, 8),
                    (60, 8),
                ] {
                    raw[at..at + 4].copy_from_slice(&(n as u32).to_le_bytes());
                }
                mem.write(b, &raw).map_err(|_| EFAULT)?;
                0
            }
            Seek => {
                if !h.file() && h.kind != Kind::Screen {
                    return Err(ESPIPE.into());
                }
                let base = match b as u32 {
                    0 => 0,
                    1 => h.offset,
                    2 => h.size(session)?,
                    _ => return Err(EINVAL.into()),
                };
                let pos = (base as i64)
                    .checked_add(a as i64)
                    .filter(|&v| v >= 0)
                    .ok_or(EINVAL)?;
                if pos as u64
                    > if h.file() {
                        CAPACITY as u64
                    } else {
                        PIXELS as u64
                    }
                {
                    return Err(EFBIG.into());
                }
                self.handles[index].offset = pos as usize;
                pos
            }
            Read | Write => {
                if (op == Read && !h.read) || (op == Write && !h.write) {
                    return Err(EBADF.into());
                }
                if b > isize::MAX as u64 {
                    return Err(EINVAL.into());
                }
                let length = b as usize;
                if length == 0 {
                    return Ok(Action::Done(0));
                }
                let off = h.offset;
                if op == Read {
                    let visible = match h.kind {
                        Kind::Input => {
                            if !tty.ready(Blocked::Input) {
                                return Ok(Action::Wait(Blocked::Input));
                            }
                            tty.input.slice()
                        }
                        Kind::File(i) => session.files().open(i)?.data().get(off..).unwrap_or(&[]),
                        Kind::Screen => &tty.surface[off..],
                        _ => return Err(EBADF.into()),
                    };
                    let n = visible.len().min(length);
                    if n > 0 {
                        mem.write(a, &visible[..n]).map_err(|_| EFAULT)?;
                        if h.kind == Kind::Input {
                            tty.input.take(n);
                        } else {
                            self.handles[index].offset += n;
                        }
                    }
                    n as i64
                } else {
                    let (offset, available) = match h.kind {
                        Kind::File(_) => {
                            let start = if h.append { h.size(session)? } else { off };
                            (start, CAPACITY - start)
                        }
                        Kind::Screen => (off, PIXELS - off),
                        Kind::Output => (0, tty.output.remaining()),
                        Kind::Error => (0, tty.errors.remaining()),
                        _ => return Err(EBADF.into()),
                    };
                    if available == 0 {
                        return match h.kind {
                            Kind::Output => Ok(Action::Wait(Blocked::Output)),
                            Kind::Error => Ok(Action::Wait(Blocked::ErrorOutput)),
                            _ => Err(ENOSPC.into()),
                        };
                    }
                    let n = length.min(available);
                    let src = mem.read(a, n).map_err(|_| EFAULT)?;
                    match h.kind {
                        Kind::File(i) => {
                            session.change().edit(i)?.write(offset, src)?;
                            self.handles[index].offset = offset + n;
                        }
                        Kind::Screen => {
                            tty.frame = tty.frame.checked_add(1).ok_or(Error::Budget)?;
                            tty.surface[offset..offset + n].copy_from_slice(src);
                            self.handles[index].offset = offset + n;
                        }
                        Kind::Output => tty.output.append(src)?,
                        Kind::Error => tty.errors.append(src)?,
                        Kind::Input => return Err(EBADF.into()),
                    }
                    n as i64
                }
            }
            _ => return Err(ENOSYS.into()),
        };
        Ok(Action::Done(value))
    }
    pub fn dispatch(
        &mut self,
        p: usize,
        cpu: Cpu,
        op: Operation,
        args: [u64; 6],
        mem: &mut Space<'_>,
        session: &mut Session<'_>,
        tty: &mut Terminal,
    ) -> Result<Action> {
        match self.one(p, cpu, op, args, mem, session, tty) {
            Ok(a) => Ok(a),
            Err(Fault::Errno(n)) => Ok(Action::Done(n)),
            Err(Fault::Fatal(e)) => Err(e),
        }
    }
}

fn filename(mem: &Space<'_>, at: u64) -> SysResult<Text<NAME>> {
    let mut buf = [0u8; NAME + 1];
    for i in 0..=NAME {
        let v = mem
            .get(at.checked_add(i as u64).ok_or(EFAULT)?, 1)
            .map_err(|_| EFAULT)? as u8;
        if v == 0 {
            if i == 0 {
                return Err(ENOENT);
            }
            let s = core::str::from_utf8(&buf[..i]).map_err(|_| EACCES)?;
            return Text::new(s).map_err(|_| EACCES);
        }
        buf[i] = v;
    }
    Err(ENAMETOOLONG)
}
