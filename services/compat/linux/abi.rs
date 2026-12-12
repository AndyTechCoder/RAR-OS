//! Service boundary for the two independent, public Linux calling conventions.
#![forbid(unsafe_code)]
use super::super::{Cpu, cpu::lower::Site};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Operation {
    Read,
    Write,
    Open,
    OpenAt,
    Close,
    Seek,
    Sync,
    Stat,
    Dup,
    Device,
    Pid,
    Parent,
    User,
    Exit,
    Clone,
    Wait,
    Kill,
    Break,
    Yield,
    Deny,
    Unknown,
}

impl Site for Operation {
    fn resolve(cpu: Cpu, number: u64) -> Self {
        use Operation::*;
        match (cpu, number as u32) {
            (Cpu::X64, 0) | (Cpu::Arm64, 63) => Read,
            (Cpu::X64, 1) | (Cpu::Arm64, 64) => Write,
            (Cpu::X64, 2) => Open,
            (Cpu::X64, 257) | (Cpu::Arm64, 56) => OpenAt,
            (Cpu::X64, 3) | (Cpu::Arm64, 57) => Close,
            (Cpu::X64, 8) | (Cpu::Arm64, 62) => Seek,
            (Cpu::X64, 74 | 75) | (Cpu::Arm64, 82 | 83) => Sync,
            (Cpu::X64, 5) | (Cpu::Arm64, 80) => Stat,
            (Cpu::X64, 32) | (Cpu::Arm64, 23) => Dup,
            (Cpu::X64, 16) | (Cpu::Arm64, 29) => Device,
            (Cpu::X64, 39) | (Cpu::Arm64, 172) => Pid,
            (Cpu::X64, 110) | (Cpu::Arm64, 173) => Parent,
            (Cpu::X64, 102 | 104 | 107 | 108) | (Cpu::Arm64, 174..=177) => User,
            (Cpu::X64, 60 | 231) | (Cpu::Arm64, 93 | 94) => Exit,
            (Cpu::X64, 56) | (Cpu::Arm64, 220) => Clone,
            (Cpu::X64, 61) | (Cpu::Arm64, 260) => Wait,
            (Cpu::X64, 62) | (Cpu::Arm64, 129) => Kill,
            (Cpu::X64, 12) | (Cpu::Arm64, 214) => Break,
            (Cpu::X64, 24) | (Cpu::Arm64, 124) => Yield,
            // The app process has no socket, tracing, program-loading,
            // namespace, shared memory, or executable mapping capability.
            (Cpu::X64, 9 | 10 | 25 | 30 | 41..=55 | 57..=59 | 101 | 165 | 272 | 308 | 322)
            | (Cpu::Arm64, 40 | 97 | 117 | 196 | 198..=212 | 216 | 221 | 222 | 226 | 268 | 281) => {
                Deny
            }
            _ => Unknown,
        }
    }
    fn terminal(self) -> bool {
        self == Self::Exit
    }
    fn translatable(self) -> bool {
        self != Self::Device
    }
}

pub type SysResult<T> = core::result::Result<T, i64>;
pub const EPERM: i64 = -1;
pub const ENOENT: i64 = -2;
pub const ESRCH: i64 = -3;
pub const EIO: i64 = -5;
pub const EBADF: i64 = -9;
pub const ECHILD: i64 = -10;
pub const EAGAIN: i64 = -11;
pub const EACCES: i64 = -13;
pub const EFAULT: i64 = -14;
pub const EEXIST: i64 = -17;
pub const EINVAL: i64 = -22;
pub const EMFILE: i64 = -24;
pub const ENOTTY: i64 = -25;
pub const EFBIG: i64 = -27;
pub const ENOSPC: i64 = -28;
pub const ESPIPE: i64 = -29;
pub const ENAMETOOLONG: i64 = -36;
pub const ENOSYS: i64 = -38;
