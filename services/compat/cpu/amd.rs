//! Lower the admitted AMD64 integer encodings. A memory operand remains
//! a register expression. It is never a native address or code pointer.
#![forbid(unsafe_code)]
use super::{
    Cond, Cpu, Flags, Image, Op, Reader, Registers, Result, Site, Space, bad, branch, mask, signed,
};

pub(super) fn condition(f: Flags, tag: u8) -> bool {
    let yes = match tag & 14 {
        0 => f.v,
        2 => f.c,
        4 => f.z,
        6 => f.c || f.z,
        8 => f.n,
        10 => f.p,
        12 => f.n != f.v,
        _ => f.z || f.n != f.v,
    };
    yes != (tag & 1 != 0)
}

const NONE: u8 = 16;
const RIP: u8 = 17;
const REG: u8 = 18;

#[derive(Clone, Copy)]
struct Place {
    displacement: i32,
    base: u8,
    index: u8,
    scale: u8,
}
impl Place {
    fn register(reg: u8) -> Self {
        Self {
            displacement: 0,
            base: REG,
            index: reg,
            scale: 0,
        }
    }
    fn address(self, r: &Registers, next: u64) -> u64 {
        let base = match self.base {
            NONE => 0,
            RIP => next,
            k => r.g[k as usize],
        };
        let index = if self.index == NONE {
            0
        } else {
            r.g[self.index as usize] << self.scale
        };
        base.wrapping_add(index)
            .wrapping_add_signed(self.displacement.into())
    }
    fn read(self, r: &Registers, m: &Space<'_>, next: u64, n: usize) -> Result<u64> {
        if self.base == REG {
            Ok(r.g[self.index as usize] & mask(n))
        } else {
            m.get(self.address(r, next), n)
        }
    }
    fn put(
        self,
        r: &mut Registers,
        m: &mut Space<'_>,
        next: u64,
        n: usize,
        value: u64,
    ) -> Result<()> {
        if self.base != REG {
            return m.put(self.address(r, next), n, value);
        }
        let out = &mut r.g[self.index as usize];
        *out = (if n < 4 { *out & !mask(n) } else { 0 }) | (value & mask(n));
        Ok(())
    }
}

#[derive(Clone, Copy)]
enum Kind {
    Move,
    ZeroExtend,
    Address,
    Compute(u8),
    Multiply { immediate: bool },
    Choose(u8),
    Count(bool),
    Negate,
    Shift(u8, bool),
    Set(u8),
    Push,
    Pop,
}
#[derive(Clone, Copy)]
enum Direction {
    ToRegister,
    FromRegister,
    Immediate,
}

#[derive(Clone, Copy)]
pub(super) struct Instruction {
    // All immediate fields in ModR/M instructions fit in a signed
    // dword. MOVABS is a separate full-width Set operation.
    value: i32,
    rm: Place,
    reg: u8,
    n: u8,
    kind: Kind,
    direction: Direction,
}

impl Instruction {
    pub(super) fn run(self, r: &mut Registers, m: &mut Space<'_>, next: u64) -> Result<()> {
        let n = usize::from(self.n);
        let reg = Place::register(self.reg);
        let dst = match self.direction {
            Direction::ToRegister => reg,
            _ => self.rm,
        };
        let source = |r: &Registers, m: &Space<'_>| match self.direction {
            Direction::ToRegister => self.rm.read(r, m, next, n),
            Direction::FromRegister => reg.read(r, m, next, n),
            Direction::Immediate => Ok(self.value as u64),
        };
        let value = match self.kind {
            Kind::Move => source(r, m)?,
            Kind::Address => self.rm.address(r, next),
            Kind::ZeroExtend => self.rm.read(r, m, next, 1)?,
            Kind::Set(tag) => u64::from(condition(r.flags, tag)),
            Kind::Push => {
                let sp = r.g[4].wrapping_sub(8);
                m.put(sp, 8, r.g[self.reg as usize])?;
                r.g[4] = sp;
                return Ok(());
            }
            Kind::Pop => {
                let v = m.get(r.g[4], 8)?;
                r.g[4] = r.g[4].wrapping_add(8);
                v
            }
            Kind::Compute(op) => {
                let a = dst.read(r, m, next, n)?;
                let b = source(r, m)?;
                let f = &mut r.flags;
                match op {
                    0 => f.arithmetic(a, b, n, false, false),
                    1 => f.logical(a | b, n),
                    4 => f.logical(a & b, n),
                    5 => f.arithmetic(a, b, n, true, false),
                    6 => f.logical(a ^ b, n),
                    7 => {
                        f.arithmetic(a, b, n, true, false);
                        return Ok(());
                    }
                    8 => {
                        f.logical(a & b, n);
                        return Ok(());
                    }
                    _ => return bad(),
                }
            }
            Kind::Negate => {
                let a = dst.read(r, m, next, n)?;
                r.flags.arithmetic(0, a, n, true, false)
            }
            Kind::Count(sub) => {
                let a = dst.read(r, m, next, n)?;
                let carry = r.flags.c;
                let v = r.flags.arithmetic(a, 1, n, sub, false);
                r.flags.c = carry;
                v
            }
            Kind::Choose(tag) => {
                // CMOV reads its source even when the condition is false.
                // A false dword move still clears the high half of Rd.
                let candidate = source(r, m)?;
                if condition(r.flags, tag) {
                    candidate
                } else {
                    dst.read(r, m, next, n)?
                }
            }
            Kind::Multiply { immediate } => {
                let a = source(r, m)?;
                let bits = n * 8;
                let b = if immediate {
                    self.value as u64
                } else {
                    dst.read(r, m, next, n)?
                };
                let product =
                    i128::from(signed(a, bits) as i64) * i128::from(signed(b, bits) as i64);
                let low = product as u64;
                let flag = product != i128::from(signed(low, bits) as i64);
                r.flags.c = flag;
                r.flags.v = flag;
                low
            }
            Kind::Shift(kind, cl) => {
                let a = dst.read(r, m, next, n)?;
                let bits = n * 8;
                let k = (if cl { r.g[1] } else { self.value as u64 }) as usize & (bits - 1);
                if k == 0 {
                    a
                } else {
                    let v = match kind {
                        4 => a << k,
                        5 => a >> k,
                        _ => ((signed(a, bits) as i64) >> k) as u64,
                    };
                    let f = &mut r.flags;
                    f.logical(v, n);
                    f.c = (a >> if kind == 4 { bits - k } else { k - 1 }) & 1 != 0;
                    f.v = k == 1
                        && match kind {
                            4 => f.n != f.c,
                            5 => a >> (bits - 1) != 0,
                            _ => false,
                        };
                    v
                }
            }
        };
        dst.put(r, m, next, n, value)
    }
}

struct Prefix(u8);
impl Prefix {
    fn extend(&self, id: u8, flag: u8) -> u8 {
        (id & 7) | if self.0 & flag != 0 { 8 } else { 0 }
    }
    fn checked(&self, reg: u8, width: u8) -> Result<u8> {
        // Legacy AH..BH have distinct partial-write semantics. Exclude
        // those encodings at admission, never alias them to SPL..DIL.
        if self.0 == 0 && width == 1 && reg >= 4 {
            return bad();
        }
        Ok(reg)
    }
    fn place(&self, d: &mut Reader<'_, '_>, byte: u8, width: u8) -> Result<Place> {
        let mode = byte >> 6;
        let rm = self.extend(byte, 1);
        if mode == 3 {
            return Ok(Place::register(self.checked(rm, width)?));
        }
        let mut addr = Place {
            base: rm,
            index: NONE,
            displacement: 0,
            scale: 0,
        };
        if byte & 7 == 4 {
            let sib = d.byte()?;
            addr.scale = sib >> 6;
            let index = self.extend(sib >> 3, 2);
            if index != 4 {
                addr.index = index;
            }
            addr.base = if mode == 0 && sib & 7 == 5 {
                NONE
            } else {
                self.extend(sib, 1)
            };
        } else if mode == 0 && byte & 7 == 5 {
            addr.base = RIP;
        }
        addr.displacement = match mode {
            1 => d.imm(1)? as i32,
            2 => d.imm(4)? as i32,
            _ if matches!(addr.base, RIP | NONE) => d.imm(4)? as i32,
            _ => 0,
        };
        Ok(addr)
    }
}
fn arithmetic(group: u8) -> Result<Kind> {
    if !matches!(group, 0 | 1 | 4 | 5 | 6 | 7) {
        return bad();
    }
    Ok(Kind::Compute(group))
}

pub(super) fn decode<S: Site>(image: &Image<'_>, pc: u32) -> Result<(Op<S>, u32)> {
    use Direction::*;
    let mut d = Reader { image, pc };
    let mut op = d.byte()?;
    let rex = if (64..80).contains(&op) {
        let b = op;
        op = d.byte()?;
        Prefix(b)
    } else {
        Prefix(0)
    };
    let n = if rex.0 & 8 == 0 { 4 } else { 8 };
    let mut u = Instruction {
        value: 0,
        reg: 0,
        n,
        kind: Kind::Move,
        rm: Place::register(0),
        direction: Immediate,
    };
    let pair =
        |d: &mut Reader<'_, '_>, u: &mut Instruction, order: Direction, width: u8| -> Result<u8> {
            let b = d.byte()?;
            u.rm = rex.place(d, b, width)?;
            u.reg = rex.extend(b >> 3, 4);
            u.direction = order;
            if !matches!(order, Immediate) {
                rex.checked(u.reg, u.n)?;
            }
            Ok((b >> 3) & 7)
        };
    let mut special = None;
    let extended = if op == 15 { Some(d.byte()?) } else { None };
    match op {
        0xb0..=0xb7 => {
            u.n = 1;
            u.rm = Place::register(rex.checked(rex.extend(op, 1), 1)?);
            u.value = i32::from(d.byte()?);
        }
        0xb8..=0xbf => {
            let dst = rex.extend(op, 1);
            let v = d.take(n as usize)?;
            if dst == 0 && d.raw(2) == Ok(&[0x0f, 0x05]) {
                if v > u32::MAX.into() {
                    return bad();
                }
                d.pc += 2;
                special = Some(Op::Service {
                    site: S::resolve(Cpu::X64, v),
                    number: v,
                });
            } else {
                special = Some(Op::Set(dst, super::Source::Value(v), n));
            }
        }
        0x50..=0x5f => {
            u.n = 8;
            u.reg = rex.extend(op, 1);
            u.direction = ToRegister;
            u.kind = if op & 8 == 0 { Kind::Push } else { Kind::Pop };
        }
        0x88..=0x8b | 0x84 | 0x85 | 0x8d | 0x69 | 0x6b => {
            let (order, width) = match op {
                0x8d => {
                    u.kind = Kind::Address;
                    (ToRegister, n)
                }
                0x69 | 0x6b => {
                    u.kind = Kind::Multiply { immediate: true };
                    (ToRegister, n)
                }
                0x84 | 0x85 => {
                    u.kind = Kind::Compute(8);
                    (FromRegister, if op & 1 == 0 { 1 } else { n })
                }
                _ => (
                    if op & 2 != 0 {
                        ToRegister
                    } else {
                        FromRegister
                    },
                    if op & 1 == 0 { 1 } else { n },
                ),
            };
            u.n = width;
            pair(&mut d, &mut u, order, width)?;
            if op == 0x8d && u.rm.base == REG {
                return bad();
            }
            if matches!(op, 0x69 | 0x6b) {
                u.value = d.imm(if op == 0x69 { 4 } else { 1 })? as i32;
            }
        }
        0x00..=0x3d if op & 7 <= 5 => {
            u.kind = arithmetic(op >> 3)?;
            let width = if op & 1 == 0 { 1 } else { n };
            u.n = width;
            if op & 4 != 0 {
                u.value = d.imm(if width == 1 { 1 } else { 4 })? as i32;
            } else {
                pair(
                    &mut d,
                    &mut u,
                    if op & 2 != 0 {
                        ToRegister
                    } else {
                        FromRegister
                    },
                    width,
                )?;
            }
        }
        0x80 | 0x81 | 0x83 | 0xc6 | 0xc7 | 0xf6 | 0xf7 | 0xfe | 0xff | 0xc1 | 0xd1 | 0xd3 => {
            let width = if matches!(op, 0x80 | 0xc6 | 0xf6 | 0xfe) {
                1
            } else {
                n
            };
            u.n = width;
            let group = pair(&mut d, &mut u, Immediate, width)?;
            match op {
                0x80 | 0x81 | 0x83 => {
                    u.kind = arithmetic(group)?;
                    u.value = d.imm(if op == 0x81 { 4 } else { 1 })? as i32;
                }
                0xc6 | 0xc7 if group == 0 => {
                    u.value = d.imm(if width == 1 { 1 } else { 4 })? as i32
                }
                0xfe | 0xff if group <= 1 => u.kind = Kind::Count(group == 1),
                0xf6 | 0xf7 if group == 0 => {
                    u.kind = Kind::Compute(8);
                    u.value = d.imm(if width == 1 { 1 } else { 4 })? as i32;
                }
                0xf6 | 0xf7 if group == 3 => u.kind = Kind::Negate,
                0xc1 | 0xd1 | 0xd3 if matches!(group, 4 | 5 | 7) => {
                    u.kind = Kind::Shift(group, op == 0xd3);
                    u.value = if op == 0xc1 { d.take(1)? as i32 } else { 1 };
                }
                _ => return bad(),
            }
        }
        0x0f if extended == Some(0xaf) => {
            pair(&mut d, &mut u, ToRegister, n)?;
            u.kind = Kind::Multiply { immediate: false };
        }
        0x0f if matches!(extended, Some(0x40..=0x4f)) => {
            pair(&mut d, &mut u, ToRegister, n)?;
            u.kind = Kind::Choose(extended.unwrap() & 15);
        }
        0x0f if extended == Some(0xb6) => {
            pair(&mut d, &mut u, ToRegister, 1)?;
            u.kind = Kind::ZeroExtend;
        }
        0x0f if matches!(extended, Some(0x90..=0x9f)) => {
            pair(&mut d, &mut u, Immediate, 1)?;
            u.n = 1;
            u.kind = Kind::Set(extended.unwrap() & 15);
        }
        0xc3 if rex.0 == 0 => special = Some(Op::Return),
        0x0f | 0xe8 | 0xe9 | 0xeb | 0x70..=0x7f if rex.0 == 0 => {
            if let Some(b) = extended
                && b >> 4 != 8
            {
                return bad();
            }
            let delta = d.imm(if matches!(op, 15 | 0xe8 | 0xe9) { 4 } else { 1 })?;
            let target = branch(d.pc, delta)?;
            special = Some(match op {
                0xe8 => Op::Call(target),
                0xe9 | 0xeb => Op::Jump(Cond::Always, target),
                _ => Op::Jump(Cond::X86(extended.unwrap_or(op) & 15), target),
            });
        }
        _ => return bad(),
    }
    let span = (d.pc - pc) as usize;
    if span > 15 {
        return bad();
    }
    image.file_range(pc.into(), span, true)?;
    Ok((special.unwrap_or(Op::X86(u)), d.pc))
}
