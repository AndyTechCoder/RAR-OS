//! Integer software CPU for the independently implemented application ABIs.
//! All memory operations use Space. No call into guest or host machine code.
#![forbid(unsafe_code)]
use super::{Cpu, Error, Result};
mod arm;
pub mod elf;
pub mod lower;
pub mod memory;
mod x64;

use memory::Space;

#[derive(Clone, Copy, Default, Debug, Eq, PartialEq)]
struct Flags {
    n: bool,
    z: bool,
    c: bool,
    v: bool,
    p: bool,
    aux: bool,
}

fn mask(width: usize) -> u64 {
    u64::MAX >> (64 - width * 8)
}
fn signed(value: u64, bits: usize) -> u64 {
    (((value << (64 - bits)) as i64) >> (64 - bits)) as u64
}
impl Flags {
    fn logical(&mut self, result: u64, n: usize) -> u64 {
        let v = result & mask(n);
        self.z = v == 0;
        self.n = v & (1 << (8 * n - 1)) != 0;
        self.p = (v as u8).count_ones() % 2 == 0;
        self.c = false;
        self.v = false;
        self.aux = false;
        v
    }
    fn arithmetic(&mut self, a: u64, b: u64, n: usize, sub: bool, arm: bool) -> u64 {
        let x = a & mask(n);
        let y = b & mask(n);
        let sign = 1 << (n * 8 - 1);
        let raw = if sub {
            x.wrapping_sub(y)
        } else {
            x.wrapping_add(y)
        };
        let result = self.logical(raw, n);
        self.c = if sub { (x < y) ^ arm } else { result < x };
        self.v = if sub {
            (x ^ y) & (result ^ x) & sign != 0
        } else {
            !(x ^ y) & (result ^ x) & sign != 0
        };
        self.aux = (x ^ y ^ result) & 16 != 0;
        result
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Registers {
    isa: Cpu,
    pc: u64,
    g: [u64; 32],
    flags: Flags,
    // Private to the interpreter. A guest store can affect a saved
    // return address, never the matching continuation or expected SP.
    returns: [(u32, u32); 16],
    depth: u8,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Call {
    pub number: u64,
    pub args: [u64; 6],
}

impl Registers {
    pub fn new(isa: Cpu, pc: u64, sp: u64) -> Self {
        let mut g = [0; 32];
        g[match isa {
            Cpu::X64 => 4,
            Cpu::Arm64 => 31,
        }] = sp;
        Self {
            isa,
            pc,
            g,
            flags: Flags::default(),
            returns: [(0, 0); 16],
            depth: 0,
        }
    }
    pub fn cpu(&self) -> Cpu {
        self.isa
    }
    pub fn pc(&self) -> u64 {
        self.pc
    }
    pub fn read(&self, i: usize) -> Result<u64> {
        let maximum = match self.isa {
            Cpu::X64 => 16,
            Cpu::Arm64 => 32,
        };
        self.g[..maximum].get(i).copied().ok_or(Error::Bounds)
    }
    pub fn result(&mut self, v: i64) {
        self.g[0] = v as u64;
    }
    fn syscall(&mut self, next: u64) -> Call {
        let g = &mut self.g;
        match self.isa {
            Cpu::Arm64 => Call {
                number: g[8],
                args: g[..6].try_into().unwrap(),
            },
            Cpu::X64 => {
                let f = self.flags;
                g[1] = next;
                g[11] = 0x202
                    | u64::from(f.c)
                    | (u64::from(f.p) << 2)
                    | (u64::from(f.aux) << 4)
                    | (u64::from(f.z) << 6)
                    | (u64::from(f.n) << 7)
                    | (u64::from(f.v) << 11);
                Call {
                    number: g[0],
                    args: [g[7], g[6], g[2], g[10], g[8], g[9]],
                }
            }
        }
    }
    pub fn step(&mut self, space: &mut Space<'_>, fuel: &mut u64) -> Result<Option<Call>> {
        *fuel = fuel.checked_sub(1).ok_or(Error::Budget)?;
        match self.isa {
            Cpu::X64 => x64::step(self, space),
            Cpu::Arm64 => arm::step(self, space),
        }
    }
    pub fn until_call(&mut self, space: &mut Space<'_>, fuel: &mut u64) -> Result<Call> {
        loop {
            if let Some(call) = self.step(space, fuel)? {
                return Ok(call);
            }
        }
    }
}

/// Static JNI (II)I leaf. No untrusted dynamic loader, imports, unresolved
/// references, pointer-bearing arguments or syscall effects.
pub fn numeric_leaf(
    image: &elf::Image<'_>,
    symbol: &str,
    args: [i32; 2],
    memory: &mut [u8],
    fuel: &mut u64,
) -> Result<i32> {
    use memory::STACK_TOP;
    let (at, len) = image.export(symbol)?;
    let mut space = Space::load(image, memory)?;
    space.constrain(at, at + len as u64);
    let mut r = Registers::new(image.architecture(), at, STACK_TOP);
    // Sentinel cannot be mapped into the permitted software address space.
    const RETURN: u64 = 0xffff_ffff_ffff_fff0;
    let [x, y] = args.map(|i| u64::from(i as u32));
    match image.architecture() {
        Cpu::X64 => {
            r.g[7] = 1;
            r.g[6] = 2;
            r.g[2] = x;
            r.g[1] = y;
            r.g[4] -= 8;
            space.put(r.g[4], 8, RETURN)?;
        }
        Cpu::Arm64 => {
            r.g[..4].copy_from_slice(&[1, 2, x, y]);
            r.g[30] = RETURN;
        }
    }
    for _ in 0..4096 {
        if !(at..at + len as u64).contains(&r.pc) {
            return Err(Error::Execute);
        }
        if r.step(&mut space, fuel)?.is_some() {
            return Err(Error::Denied);
        }
        if r.pc == RETURN {
            if r.g[if r.isa == Cpu::X64 { 4 } else { 31 }] != STACK_TOP {
                return Err(Error::Execute);
            }
            return Ok(r.g[0] as i32);
        }
    }
    Err(Error::Budget)
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod control;
