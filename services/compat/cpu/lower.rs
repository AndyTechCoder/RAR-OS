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

pub trait Site: Copy {
    fn resolve(cpu: Cpu, number: u64) -> Self;
    fn terminal(self) -> bool;
    fn translatable(self) -> bool;
}

#[derive(Clone, Copy)]
enum Cond {
    Always,
    Eq,
    Ne,
    Lt,
    Ge,
    Le,
    Gt,
}

impl Cond {
    fn take(self, f: Flags) -> bool {
        match self {
            Self::Always => true,
            Self::Eq => f.z,
            Self::Ne => !f.z,
            Self::Lt => f.n != f.v,
            Self::Ge => f.n == f.v,
            Self::Le => f.z || f.n != f.v,
            Self::Gt => !f.z && f.n == f.v,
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
    Set(u8, Source, u8),
    Field(u8, u64, u8, u8),
    Arithmetic {
        left: u8,
        right: Source,
        sub: bool,
        compare: bool,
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
    len: usize,
    isa: Cpu,
    adaptable: bool,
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
            len: 0,
            isa: image.architecture(),
            adaptable: true,
        };
        plan.add(image.entry() as u32)?;
        let mut i = 0;
        while i < plan.len {
            let pc = plan.nodes[i].pc;
            let (op, end) = match plan.isa {
                Cpu::X64 => x64(image, pc)?,
                Cpu::Arm64 => arm(image, pc)?,
            };
            plan.nodes[i] = Node { pc, end, op };
            let mut fall = true;
            match op {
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
    pub(crate) fn cost(&self, r: &Registers) -> Result<usize> {
        Ok(if matches!(self.at(r)?.op, Op::Service { .. }) {
            2
        } else {
            1
        })
    }
    fn at(&self, r: &Registers) -> Result<Node<S>> {
        if r.isa != self.isa {
            return Err(Error::Execute);
        }
        let pc = u32::try_from(r.pc).map_err(|_| Error::Execute)?;
        let idx = self.nodes[..self.len]
            .binary_search_by_key(&pc, |n| n.pc)
            .map_err(|_| Error::Execute)?;
        Ok(self.nodes[idx])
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
            Op::Set(dst, value, n) => g[dst as usize] = value.get(g) & mask(n.into()),
            Op::Field(dst, v, shift, n) => {
                let old = g[dst as usize] & !(65535 << shift);
                g[dst as usize] = (old | v) & mask(n.into());
            }
            Op::Arithmetic {
                left,
                right,
                sub,
                compare,
                flags,
                dst,
                size,
            } => {
                let (x, y, n) = (g[left as usize], right.get(g), size as usize);
                let value = if flags {
                    r.flags.arithmetic(x, y, n, sub, r.isa == Cpu::Arm64)
                } else if sub {
                    x.wrapping_sub(y)
                } else {
                    x.wrapping_add(y)
                };
                if !compare {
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
                if c.take(r.flags) {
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

fn x64<S: Site>(image: &Image<'_>, pc: u32) -> Result<(Op<S>, u32)> {
    let mut d = Reader { image, pc };
    let mut op = d.byte()?;
    let rex = if (64..80).contains(&op) {
        let r = op;
        op = d.byte()?;
        r
    } else {
        0
    };
    let size = if rex & 8 == 0 { 4 } else { 8 };
    let low = |b: u8| (b & 7) | ((rex & 1) << 3);
    let high = |b: u8| ((b >> 3) & 7) | ((rex & 4) << 1);
    let step = match op {
        0xb8..=0xbf => {
            let v = d.take(size as usize)?;
            let dst = low(op);
            if dst == 0 && d.raw(2) == Ok(&[0x0f, 0x05]) {
                d.pc += 2;
                Op::Service {
                    site: S::resolve(Cpu::X64, v),
                    number: v,
                }
            } else {
                Op::Set(dst, Source::Value(v), size)
            }
        }
        0x89 | 0x8b | 0x39 | 0x3b | 0x31 | 0x33 | 0x01 | 0x03 | 0x29 | 0x2b => {
            let m = d.byte()?;
            let (reg, rm) = (high(m), low(m));
            if m >> 6 == 3 {
                let (dst, src) = if op & 2 != 0 { (reg, rm) } else { (rm, reg) };
                match op {
                    0x89 | 0x8b => Op::Set(dst, Source::Reg(src), size),
                    0x39 | 0x3b | 0x01 | 0x03 | 0x29 | 0x2b => Op::Arithmetic {
                        left: dst,
                        right: Source::Reg(src),
                        sub: op & 0x20 != 0,
                        compare: op & 0x10 != 0,
                        flags: true,
                        dst,
                        size,
                    },
                    0x31 | 0x33 if dst == src => Op::Arithmetic {
                        left: dst,
                        right: Source::Reg(dst),
                        sub: true,
                        compare: false,
                        flags: true,
                        dst,
                        size,
                    },
                    _ => return bad(),
                }
            } else {
                if !matches!(op, 0x89 | 0x8b) || m >> 6 == 0 && m & 7 == 5 {
                    return bad();
                }
                if m & 7 == 4 && (d.byte()? != 0x24 || rex & 2 != 0) {
                    return bad();
                }
                let offset = match m >> 6 {
                    0 => 0,
                    1 => d.imm(1)?,
                    _ => d.imm(4)?,
                };
                Op::Access {
                    load: op == 0x8b,
                    base: rm,
                    offset,
                    data: reg,
                    size,
                }
            }
        }
        0x81 | 0x83 => {
            let m = d.byte()?;
            let kind = (m >> 3) & 7;
            if m >> 6 != 3 || !matches!(kind, 0 | 5 | 7) {
                return bad();
            }
            let val = d.imm(if op == 0x81 { 4 } else { 1 })?;
            Op::Arithmetic {
                left: low(m),
                right: Source::Value(val),
                sub: kind != 0,
                compare: kind == 7,
                flags: true,
                dst: low(m),
                size,
            }
        }
        0x0f | 0xe9 | 0xeb | 0x70..=0x7f if rex == 0 => {
            let cond = match op {
                0xe9 | 0xeb => Cond::Always,
                _ => {
                    let tag = if op == 0x0f {
                        let next = d.byte()?;
                        if next & 0xf0 != 0x80 {
                            return bad();
                        }
                        next
                    } else {
                        op
                    };
                    match tag & 15 {
                        4 => Cond::Eq,
                        5 => Cond::Ne,
                        12 => Cond::Lt,
                        13 => Cond::Ge,
                        14 => Cond::Le,
                        15 => Cond::Gt,
                        _ => return bad(),
                    }
                }
            };
            let offset = d.imm(if matches!(op, 0x0f | 0xe9) { 4 } else { 1 })?;
            Op::Jump(cond, branch(d.pc, offset)?)
        }
        _ => return bad(),
    };
    // An instruction cannot span segments in the direct memory backend.
    image.file_range(pc.into(), (d.pc - pc) as usize, true)?;
    Ok((step, d.pc))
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
        let right = if w & (1 << 28) != 0 {
            Source::Value(u64::from((w >> 10) & 4095) << if w & (1 << 22) != 0 { 12 } else { 0 })
        } else {
            if left == 31 || reg == 31 || !flags && dst == 31 {
                return bad();
            }
            Source::Reg(reg)
        };
        Op::Arithmetic {
            left,
            right,
            sub,
            flags,
            compare: flags && dst == 31,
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
    } else if w & 0xfc000000 == 0x14000000 {
        Op::Jump(Cond::Always, branch(pc, signed(u64::from(w), 26) << 2)?)
    } else if w & 0xff000010 == 0x54000000 {
        let cond = match w & 15 {
            0 => Cond::Eq,
            1 => Cond::Ne,
            10 => Cond::Ge,
            11 => Cond::Lt,
            12 => Cond::Gt,
            13 => Cond::Le,
            _ => return bad(),
        };
        Op::Jump(cond, branch(pc, signed(u64::from(w >> 5), 19) << 2)?)
    } else {
        return bad();
    };
    Ok((step, d.pc))
}
