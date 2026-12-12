//! Immutable integer control-flow plans. Both machine encodings lower to
//! the same operations. Only the service layer knows what an ABI site means.
//! No lookup, side effect or function pointer supplied by an application.
#![forbid(unsafe_code)]
use super::{
    Cpu, Error, Flags, Registers, Result, Space,
    elf::{Format, Image},
    mask, signed,
};

const LIMIT: usize = 1024;
const SLOTS: usize = 512;

pub trait Site: Copy {
    fn resolve(cpu: Cpu, number: u64) -> Self;
    fn terminal(self) -> bool;
    fn translatable(self) -> bool;
}

#[path = "a64.rs"]
mod a64;
#[path = "amd.rs"]
mod amd;

#[derive(Clone, Copy)]
enum Cond {
    Always,
    X86(u8),
    Arm(u8),
    Bits(u8, u64, bool),
}

impl Cond {
    fn take(self, r: &Registers) -> bool {
        match self {
            Self::Always => true,
            Self::X86(tag) => amd::condition(r.flags, tag),
            Self::Arm(tag) => super::arm::condition(r.flags, tag.into()),
            Self::Bits(id, mask, set) => (id != 31 && r.g[id as usize] & mask != 0) == set,
        }
    }
}

#[derive(Clone, Copy)]
enum Source {
    Reg(u8),
    Value(u64),
}
impl Source {
    fn get(self, g: &[u64; 32]) -> u64 {
        match self {
            Self::Reg(x) => g[x as usize],
            Self::Value(x) => x,
        }
    }
}

#[derive(Clone, Copy)]
enum Op<S> {
    Pending,
    X86(amd::Instruction),
    Arm(a64::Instruction),
    Call(u32),
    Return,
    Set(u8, Source, u8),
    Field(u8, u64, u8, u8),
    Arithmetic {
        // None denotes XZR/WZR. Some(31) is SP/WSP in the immediate form.
        left: Option<u8>,
        right: Source,
        sub: bool,
        discard: bool,
        flags: bool,
        dst: u8,
        size: u8,
    },
    Access {
        load: bool,
        base: u8,
        offset: u64,
        data: u8,
        size: u8,
    },
    Jump(Cond, u32),
    Service {
        site: S,
        number: u64,
    },
}
#[derive(Clone, Copy)]
struct Node<S> {
    pc: u32,
    end: u32,
    op: Op<S>,
}

pub struct Plan<S> {
    nodes: [Node<S>; LIMIT],
    // Fast exact PC lookup for short loops. Collisions always fall back
    // to the sorted table. A cache hit cannot create a new entry point.
    lookup: [u16; SLOTS],
    len: usize,
    isa: Cpu,
    adaptable: bool,
}
fn bucket(isa: Cpu, pc: u32) -> usize {
    (pc as usize >> if isa == Cpu::Arm64 { 2 } else { 0 }) & (SLOTS - 1)
}

impl<S: Site> Plan<S> {
    /// Validate every statically reachable successor, including the other
    /// arm of constant branches. A split call's trap is never an entry.
    pub fn compile(image: &Image<'_>) -> Result<Self> {
        if image.format() != Format::Static {
            return Err(Error::Format);
        }
        let mut plan = Self {
            nodes: [Node {
                pc: 0,
                end: 0,
                op: Op::Pending,
            }; LIMIT],
            lookup: [0; SLOTS],
            len: 0,
            isa: image.architecture(),
            adaptable: true,
        };
        plan.add(image.entry() as u32)?;
        let mut i = 0;
        while i < plan.len {
            let pc = plan.nodes[i].pc;
            let (op, end) = match plan.isa {
                Cpu::X64 => amd::decode(image, pc)?,
                Cpu::Arm64 => arm(image, pc)?,
            };
            plan.nodes[i] = Node { pc, end, op };
            let mut fall = true;
            match op {
                Op::Call(dest) => plan.add(dest)?,
                Op::Return => fall = false,
                Op::Jump(cond, dest) => {
                    plan.add(dest)?;
                    fall = !matches!(cond, Cond::Always);
                }
                Op::Service { site, .. } => {
                    fall = !site.terminal();
                    plan.adaptable &= site.translatable();
                }
                _ => {}
            }
            if fall {
                plan.add(end)?;
            }
            i += 1;
        }
        let ordered = &mut plan.nodes[..plan.len];
        ordered.sort_unstable_by_key(|n| n.pc);
        if ordered.windows(2).any(|pair| pair[0].end > pair[1].pc) {
            return Err(Error::InvalidCode);
        }
        for (i, node) in ordered.iter().enumerate() {
            plan.lookup[bucket(plan.isa, node.pc)] = i as u16;
        }
        Ok(plan)
    }
    fn add(&mut self, pc: u32) -> Result<()> {
        if self.nodes[..self.len].iter().any(|n| n.pc == pc) {
            return Ok(());
        }
        if self.len == LIMIT {
            return Err(Error::Budget);
        }
        self.nodes[self.len].pc = pc;
        self.len += 1;
        Ok(())
    }
    pub fn adaptable(&self) -> bool {
        self.adaptable
    }
    pub fn operations(&self) -> usize {
        self.len
    }
    #[inline]
    fn at(&self, r: &Registers) -> Result<Node<S>> {
        if r.isa != self.isa {
            return Err(Error::Execute);
        }
        let pc = u32::try_from(r.pc).map_err(|_| Error::Execute)?;
        let hit = self.lookup[bucket(self.isa, pc)] as usize;
        if self.nodes[hit].pc == pc {
            return Ok(self.nodes[hit]);
        }
        let idx = self.nodes[..self.len]
            .binary_search_by_key(&pc, |n| n.pc)
            .map_err(|_| Error::Execute)?;
        Ok(self.nodes[idx])
    }

    /// Calls can target only admitted instruction boundaries. Remember
    /// both sides of the stack contract outside all writable guest data.
    fn enter(&self, r: &mut Registers, mem: &Space<'_>, end: u32) -> Result<()> {
        use super::memory::{STACK_BYTES, STACK_TOP};
        let sp = r.g[if self.isa == Cpu::X64 { 4 } else { 31 }];
        if sp % 16 != 0 || !(STACK_TOP - STACK_BYTES as u64..=STACK_TOP).contains(&sp) {
            return Err(Error::Address);
        }
        if self.isa == Cpu::X64 {
            // Return word plus the caller-independent 128-byte red zone.
            mem.writable(sp - 136, 136)?;
        }
        let next = r.returns.get_mut(r.depth as usize).ok_or(Error::Budget)?;
        *next = (end, sp as u32);
        r.depth += 1;
        Ok(())
    }
    fn leave(&self, r: &mut Registers, mem: &Space<'_>) -> Result<u64> {
        let at = r.depth.checked_sub(1).ok_or(Error::Execute)?;
        let (pc, sp) = r.returns[at as usize];
        let expected = u64::from(pc);
        let valid = if self.isa == Cpu::X64 {
            r.g[4] == u64::from(sp) - 8 && mem.get(r.g[4], 8)? == expected
        } else {
            r.g[31] == u64::from(sp) && r.g[30] == expected
        };
        if !valid {
            return Err(Error::Execute);
        }
        r.depth = at;
        r.returns[at as usize] = (0, 0);
        Ok(expected)
    }
    /// Interpret the original executable, using only the verified site
    /// boundaries and protected call stack from the plan. The selector,
    /// argument registers and instruction effects come from the raw CPU.
    pub(crate) fn original(
        &self,
        r: &mut Registers,
        m: &mut Space<'_>,
        fuel: &mut u64,
    ) -> Result<Option<(S, [u64; 6])>> {
        let node = self.at(r)?;
        if let Op::Service { number, .. } = node.op {
            if *fuel < 2 {
                *fuel = 0;
                return Err(Error::Budget);
            }
            if r.step(m, fuel)?.is_some() {
                return Err(Error::InvalidCode);
            }
            let call = r.step(m, fuel)?.ok_or(Error::InvalidCode)?;
            if call.number != number || r.pc != node.end.into() {
                return Err(Error::InvalidCode);
            }
            return Ok(Some((S::resolve(self.isa, call.number), call.args)));
        }
        if *fuel == 0 {
            return Err(Error::Budget);
        }
        let expected = match node.op {
            Op::Call(dest) => self.enter(r, m, node.end).map(|()| Some(u64::from(dest))),
            Op::Return => self.leave(r, m).map(Some),
            _ => Ok(None),
        }
        .inspect_err(|_| *fuel -= 1)?;
        if r.step(m, fuel)?.is_some() || expected.is_some_and(|pc| pc != r.pc) {
            return Err(Error::InvalidCode);
        }
        Ok(None)
    }

    /// Charge original instruction counts. A service site is a literal
    /// load followed by its trap. Neither instruction can branch.
    pub fn step(
        &self,
        r: &mut Registers,
        m: &mut Space<'_>,
        fuel: &mut u64,
    ) -> Result<Option<(S, [u64; 6])>> {
        let node = self.at(r)?;
        let count = if matches!(node.op, Op::Service { .. }) {
            2
        } else {
            1
        };
        if *fuel < count {
            *fuel = 0;
            return Err(Error::Budget);
        }
        *fuel -= count;
        let mut pc = u64::from(node.end);
        let g = &mut r.g;
        match node.op {
            Op::X86(op) => op.run(r, m, pc)?,
            Op::Arm(op) => op.run(r, m)?,
            Op::Call(dest) => {
                self.enter(r, m, node.end)?;
                if self.isa == Cpu::X64 {
                    r.g[4] -= 8;
                    m.put(r.g[4], 8, pc)?;
                } else {
                    r.g[30] = pc;
                }
                pc = dest.into();
            }
            Op::Return => {
                pc = self.leave(r, m)?;
                if self.isa == Cpu::X64 {
                    r.g[4] += 8;
                }
            }
            Op::Set(dst, value, n) => g[dst as usize] = value.get(g) & mask(n.into()),
            Op::Field(dst, v, shift, n) => {
                let old = g[dst as usize] & !(65535 << shift);
                g[dst as usize] = (old | v) & mask(n.into());
            }
            Op::Arithmetic {
                left,
                right,
                sub,
                discard,
                flags,
                dst,
                size,
            } => {
                let (x, y, n) = (
                    left.map_or(0, |id| g[id as usize]),
                    right.get(g),
                    size as usize,
                );
                let value = if flags {
                    r.flags.arithmetic(x, y, n, sub, r.isa == Cpu::Arm64)
                } else if sub {
                    x.wrapping_sub(y)
                } else {
                    x.wrapping_add(y)
                };
                if !discard {
                    g[dst as usize] = value & mask(n);
                }
            }
            Op::Access {
                load,
                base,
                offset,
                data,
                size,
            } => {
                let at = g[base as usize].wrapping_add(offset);
                if load {
                    g[data as usize] = m.get(at, size.into())?;
                } else {
                    m.put(at, size.into(), g[data as usize])?;
                }
            }
            Op::Jump(c, dest) => {
                if c.take(r) {
                    pc = dest.into();
                }
            }
            Op::Service { site, number } => {
                g[if r.isa == Cpu::Arm64 { 8 } else { 0 }] = number;
                let call = r.syscall(pc);
                r.pc = pc;
                return Ok(Some((site, call.args)));
            }
            Op::Pending => return Err(Error::InvalidCode),
        }
        r.pc = pc;
        Ok(None)
    }
}

fn bad<T>() -> Result<T> {
    Err(Error::Instruction)
}
fn branch(base: u32, delta: u64) -> Result<u32> {
    u32::try_from(u64::from(base).wrapping_add(delta)).map_err(|_| Error::Address)
}

struct Reader<'a, 'b> {
    image: &'a Image<'b>,
    pc: u32,
}
impl Reader<'_, '_> {
    fn raw(&self, n: usize) -> Result<&[u8]> {
        self.image.file_range(self.pc.into(), n, true)
    }
    fn take(&mut self, n: usize) -> Result<u64> {
        let mut bytes = [0; 8];
        bytes[..n].copy_from_slice(self.raw(n)?);
        self.pc += n as u32;
        Ok(u64::from_le_bytes(bytes))
    }
    fn byte(&mut self) -> Result<u8> {
        Ok(self.take(1)? as u8)
    }
    fn imm(&mut self, n: usize) -> Result<u64> {
        Ok(signed(self.take(n)?, 8 * n))
    }
}

fn arm<S: Site>(image: &Image<'_>, pc: u32) -> Result<(Op<S>, u32)> {
    if pc % 4 != 0 {
        return bad();
    }
    let mut d = Reader { image, pc };
    let w = d.take(4)? as u32;
    let size = if w >> 31 != 0 { 8 } else { 4 };
    let dst = (w & 31) as u8;
    let left = ((w >> 5) & 31) as u8;
    let reg = ((w >> 16) & 31) as u8;
    let step = if w & 0x1f800000 == 0x12800000 && dst != 31 {
        let shift = (((w >> 21) & 3) * 16) as u8;
        if shift >= size * 8 {
            return bad();
        }
        let v = u64::from((w >> 5) & 65535) << shift;
        let kind = (w >> 29) & 3;
        if kind == 3 {
            Op::Field(dst, v, shift, size)
        } else {
            let value = match kind {
                0 => !v,
                2 => v,
                _ => return bad(),
            } & mask(size.into());
            if dst == 8 && d.raw(4) == Ok(&0xd4000001u32.to_le_bytes()) {
                if value > u64::from(u32::MAX) {
                    return bad();
                }
                d.pc += 4;
                Op::Service {
                    site: S::resolve(Cpu::Arm64, value),
                    number: value,
                }
            } else {
                Op::Set(dst, Source::Value(value), size)
            }
        }
    } else if w & 0x7fe0ffe0 == 0x2a0003e0 && dst != 31 {
        Op::Set(
            dst,
            if reg == 31 {
                Source::Value(0)
            } else {
                Source::Reg(reg)
            },
            size,
        )
    } else if w & 0x1f800000 == 0x11000000 || w & 0x1fe0fc00 == 0x0b000000 {
        let sub = w & (1 << 30) != 0;
        let flags = w & (1 << 29) != 0;
        let immediate = w & (1 << 28) != 0;
        let right = if immediate {
            Source::Value(u64::from((w >> 10) & 4095) << if w & (1 << 22) != 0 { 12 } else { 0 })
        } else if reg == 31 {
            Source::Value(0)
        } else {
            Source::Reg(reg)
        };
        Op::Arithmetic {
            left: (immediate || left != 31).then_some(left),
            right,
            sub,
            flags,
            discard: (flags || !immediate) && dst == 31,
            dst,
            size,
        }
    } else if w & 0x3f800000 == 0x39000000 && dst != 31 && left != 31 {
        let n = 1u8 << (w >> 30);
        let offset = u64::from((w >> 10) & 4095) * u64::from(n);
        Op::Access {
            load: w & (1 << 22) != 0,
            base: left,
            offset,
            data: dst,
            size: n,
        }
    } else if w & 0x7c000000 == 0x14000000 {
        let target = branch(pc, signed(u64::from(w), 26) << 2)?;
        if w >> 31 != 0 {
            Op::Call(target)
        } else {
            Op::Jump(Cond::Always, target)
        }
    } else if w == 0xd65f03c0 {
        Op::Return
    } else if w & 0xff000010 == 0x54000000 {
        let cond = Cond::Arm((w & 15) as u8);
        Op::Jump(cond, branch(pc, signed(u64::from(w >> 5), 19) << 2)?)
    } else if w & 0x7e000000 == 0x34000000 || w & 0x7e000000 == 0x36000000 {
        let (bits, check) = if w & (1 << 25) == 0 {
            (19, mask(size.into()))
        } else {
            (14, 1u64 << (((w >> 26) & 32) | ((w >> 19) & 31)))
        };
        Op::Jump(
            Cond::Bits(dst, check, w & (1 << 24) != 0),
            branch(pc, signed(u64::from(w >> 5), bits) << 2)?,
        )
    } else {
        Op::Arm(a64::decode(w, pc)?)
    };
    Ok((step, d.pc))
}
