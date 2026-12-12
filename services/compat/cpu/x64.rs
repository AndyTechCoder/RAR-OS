//! Bounded x86-64 integer decoder for the reviewed ELF64 ABI.
#![forbid(unsafe_code)]
use super::{Call, Error, Flags, Registers, Result, Space, mask, signed};

#[derive(Clone, Copy)]
enum Operand {
    Reg(usize),
    High(usize),
    Memory(u64),
    Relative(u64),
}
impl Operand {
    fn address(self, next: u64) -> Result<u64> {
        match self {
            Self::Memory(at) => Ok(at),
            Self::Relative(off) => Ok(next.wrapping_add(off)),
            _ => Err(Error::Instruction),
        }
    }
}
struct Decoder<'a, 'm> {
    r: &'a mut Registers,
    mem: &'a mut Space<'m>,
    bytes: [u8; 15],
    valid: usize,
    cursor: usize,
    next: u64,
    rex: u8,
    n: usize,
}
impl Decoder<'_, '_> {
    fn take(&mut self, n: usize) -> Result<u64> {
        let end = self.cursor + n;
        if end > self.valid {
            if end > 15 {
                return Err(Error::Instruction);
            }
            // Recover the exact fault class of the unsatisfied fetch.
            self.mem.fetch(self.next, n)?;
            return Err(Error::Execute);
        }
        let data = &self.bytes[self.cursor..end];
        self.next += n as u64;
        self.cursor = end;
        Ok(match n {
            1 => data[0].into(),
            2 => u16::from_le_bytes(data.try_into().unwrap()).into(),
            4 => u32::from_le_bytes(data.try_into().unwrap()).into(),
            8 => u64::from_le_bytes(data.try_into().unwrap()),
            _ => return Err(Error::Instruction),
        })
    }
    fn displacement(&mut self, n: usize) -> Result<u64> {
        Ok(signed(self.take(n)?, n * 8))
    }
    fn ext(&self, v: u8, bit: u8) -> usize {
        usize::from((v & 7) + if self.rex & bit != 0 { 8 } else { 0 })
    }
    fn register(&self, k: usize, n: usize) -> Operand {
        if self.rex == 0 && n == 1 && (4..=7).contains(&k) {
            Operand::High(k - 4)
        } else {
            Operand::Reg(k)
        }
    }
    fn operand(&mut self, modrm: u8, n: usize) -> Result<Operand> {
        let mode = modrm >> 6;
        let low = modrm & 7;
        let index = self.ext(low, 1);
        if mode == 3 {
            return Ok(self.register(index, n));
        }
        if mode == 0 && low == 5 {
            return Ok(Operand::Relative(self.displacement(4)?));
        }
        let mut base = self.r.g[index];
        if low == 4 {
            let sib = self.take(1)? as u8;
            let reg = self.ext(sib >> 3, 2);
            base = if mode == 0 && sib & 7 == 5 {
                self.displacement(4)?
            } else {
                self.r.g[self.ext(sib, 1)]
            };
            if reg != 4 {
                base = base.wrapping_add(self.r.g[reg] << (sib >> 6));
            }
        }
        let offset = match mode {
            1 => self.displacement(1)?,
            2 => self.displacement(4)?,
            _ => 0,
        };
        Ok(Operand::Memory(base.wrapping_add(offset)))
    }
    fn pair(&mut self, n: usize) -> Result<(Operand, Operand)> {
        let byte = self.take(1)? as u8;
        Ok((
            self.operand(byte, n)?,
            self.register(self.ext(byte >> 3, 4), n),
        ))
    }
    fn load(&self, value: Operand, n: usize) -> Result<u64> {
        Ok(match value {
            Operand::Reg(reg) => self.r.g[reg] & mask(n),
            Operand::High(reg) => (self.r.g[reg] >> 8) & 255,
            other => self.mem.get(other.address(self.next)?, n)?,
        })
    }
    fn put(&mut self, location: Operand, n: usize, value: u64) -> Result<()> {
        let v = value & mask(n);
        match location {
            Operand::Reg(reg) => {
                let keep = if n >= 4 { 0 } else { self.r.g[reg] & !mask(n) };
                self.r.g[reg] = keep | v;
            }
            Operand::High(reg) => self.r.g[reg] = (self.r.g[reg] & !0xff00) | (v << 8),
            addr => self.mem.put(addr.address(self.next)?, n, v)?,
        }
        Ok(())
    }
    fn push(&mut self, v: u64) -> Result<()> {
        let sp = self.r.g[4].wrapping_sub(8);
        self.mem.put(sp, 8, v)?;
        self.r.g[4] = sp;
        Ok(())
    }
    fn pop(&mut self) -> Result<u64> {
        let sp = self.r.g[4];
        let v = self.mem.get(sp, 8)?;
        self.r.g[4] = sp.wrapping_add(8);
        Ok(v)
    }
    fn alu(&mut self, op: u8, dest: Operand, source: u64, n: usize) -> Result<()> {
        let a = self.load(dest, n)?;
        let f = &mut self.r.flags;
        let result = match op {
            0 | 5 | 7 => f.arithmetic(a, source, n, op != 0, false),
            1 => f.logical(a | source, n),
            4 | 8 => f.logical(a & source, n),
            6 => f.logical(a ^ source, n),
            _ => return Err(Error::Instruction),
        };
        if op != 7 && op != 8 {
            self.put(dest, n, result)?;
        }
        Ok(())
    }
    fn condition(&self, tag: u8) -> bool {
        let Flags { c, z, n, v, p, .. } = self.r.flags;
        let yes = match (tag >> 1) & 7 {
            0 => v,
            1 => c,
            2 => z,
            3 => c || z,
            4 => n,
            5 => p,
            6 => n != v,
            _ => z || n != v,
        };
        yes ^ (tag & 1 != 0)
    }
    fn number(&mut self, n: usize) -> Result<u64> {
        if n == 8 {
            self.displacement(4)
        } else {
            self.take(n)
        }
    }
    fn multiply(&mut self, dst: Operand, a: u64, b: u64) -> Result<()> {
        let bits = self.n * 8;
        let wide = i128::from(signed(a, bits) as i64) * i128::from(signed(b, bits) as i64);
        let overflow = i128::from(signed(wide as u64, bits) as i64) != wide;
        self.r.flags.c = overflow;
        self.r.flags.v = overflow;
        self.put(dst, self.n, wide as u64)
    }
    fn extended(&mut self) -> Result<Option<Call>> {
        let op = self.take(1)? as u8;
        let n = self.n;
        match op {
            0x05 => return Ok(Some(self.r.syscall(self.next))),
            0x80..=0x8f => {
                let off = self.displacement(4)?;
                if self.condition(op) {
                    self.next = self.next.wrapping_add(off);
                }
            }
            0x90..=0x9f => {
                let byte = self.take(1)? as u8;
                let dst = self.operand(byte, 1)?;
                self.put(dst, 1, self.condition(op).into())?;
            }
            0x40..=0x4f => {
                let (src, dst) = self.pair(n)?;
                let value = self.load(src, n)?;
                if self.condition(op) {
                    self.put(dst, n, value)?;
                } else if n == 4 {
                    self.put(dst, 4, self.load(dst, 4)?)?;
                }
            }
            0xb6 | 0xb7 | 0xbe | 0xbf => {
                let width = if op & 1 == 0 { 1 } else { 2 };
                let byte = self.take(1)? as u8;
                let dst = self.register(self.ext(byte >> 3, 4), n);
                let src = self.operand(byte, width)?;
                let v = self.load(src, width)?;
                self.put(dst, n, if op & 8 != 0 { signed(v, width * 8) } else { v })?;
            }
            0xaf => {
                let (src, dst) = self.pair(n)?;
                self.multiply(dst, self.load(dst, n)?, self.load(src, n)?)?;
            }
            0x1f => {
                let byte = self.take(1)? as u8;
                if byte & 56 != 0 {
                    return Err(Error::Instruction);
                }
                self.operand(byte, n)?;
            }
            _ => return Err(Error::Instruction),
        }
        Ok(None)
    }
    fn run(&mut self) -> Result<Option<Call>> {
        let mut op = self.take(1)? as u8;
        let word = op == 0x66;
        if word {
            op = self.take(1)? as u8;
        }
        if (0x40..=0x4f).contains(&op) {
            self.rex = op;
            op = self.take(1)? as u8;
        }
        let n = if self.rex & 8 != 0 {
            8
        } else if word {
            2
        } else {
            4
        };
        self.n = n;
        match op {
            0x0f => return self.extended(),
            0xf3 if self.take(1)? == 0x0f && self.take(1)? == 0x1e && self.take(1)? == 0xfa => (), // ENDBR64
            0x90 if self.rex & 1 == 0 => (),
            0xb0..=0xbf => {
                let size = if op < 0xb8 { 1 } else { n };
                let value = self.take(size)?;
                self.put(self.register(self.ext(op, 1), size), size, value)?;
            }
            0x88..=0x8b => {
                let size = if op & 1 == 0 { 1 } else { n };
                let (rm, reg) = self.pair(size)?;
                let (src, dst) = if op & 2 != 0 { (rm, reg) } else { (reg, rm) };
                self.put(dst, size, self.load(src, size)?)?;
            }
            0x8d => {
                let (addr, dst) = self.pair(n)?;
                self.put(dst, n, addr.address(self.next)?)?;
            }
            0x63 if n == 8 => {
                let (src, dst) = self.pair(4)?;
                self.put(dst, 8, signed(self.load(src, 4)?, 32))?;
            }
            0x98 if !word => {
                let a = signed(self.r.g[0], if n == 8 { 32 } else { 16 });
                self.put(Operand::Reg(0), n, a)?;
            }
            0x99 => {
                let high = if self.r.g[0] & (1 << (n * 8 - 1)) != 0 {
                    u64::MAX
                } else {
                    0
                };
                self.put(Operand::Reg(2), n, high)?;
            }
            0x50..=0x57 if !word => self.push(self.r.g[self.ext(op, 1)])?,
            0x58..=0x5f if !word => {
                let dst = self.ext(op, 1);
                self.r.g[dst] = self.pop()?;
            }
            0x68 | 0x6a if !word => {
                let v = self.displacement(if op == 0x68 { 4 } else { 1 })?;
                self.push(v)?;
            }
            0xc9 if !word => {
                self.r.g[4] = self.r.g[5];
                self.r.g[5] = self.pop()?;
            }
            0xc3 if !word => self.next = self.pop()?,
            0xc6 | 0xc7 => {
                let byte = self.take(1)? as u8;
                if (byte >> 3) & 7 != 0 {
                    return Err(Error::Instruction);
                }
                let size = if op == 0xc6 { 1 } else { n };
                let dest = self.operand(byte, size)?;
                let immediate = self.number(size)?;
                self.put(dest, size, immediate)?;
            }
            0xe8 | 0xe9 | 0xeb | 0x70..=0x7f => {
                let off = self.displacement(if matches!(op, 0xe8 | 0xe9) { 4 } else { 1 })?;
                if op == 0xe8 {
                    self.push(self.next)?;
                }
                if op >= 0xe8 || self.condition(op) {
                    self.next = self.next.wrapping_add(off);
                }
            }
            0x84 | 0x85 => {
                let size = if op == 0x84 { 1 } else { n };
                let (rm, reg) = self.pair(size)?;
                self.alu(8, rm, self.load(reg, size)?, size)?;
            }
            0x80 | 0x81 | 0x83 | 0xf6 | 0xf7 => {
                let size = if matches!(op, 0x80 | 0xf6) { 1 } else { n };
                let byte = self.take(1)? as u8;
                let group = (byte >> 3) & 7;
                let dest = self.operand(byte, size)?;
                if op >= 0xf6 && group != 0 {
                    let v = self.load(dest, size)?;
                    let out = match group {
                        2 => !v,
                        3 => self.r.flags.arithmetic(0, v, size, true, false),
                        _ => return Err(Error::Instruction),
                    };
                    self.put(dest, size, out)?;
                } else {
                    let immediate = if op == 0x83 {
                        self.displacement(1)?
                    } else {
                        self.number(size)?
                    };
                    self.alu(if op >= 0xf6 { 8 } else { group }, dest, immediate, size)?;
                }
            }
            0x00..=0x3d if op & 7 <= 5 => {
                let size = if op & 1 == 0 { 1 } else { n };
                if op & 4 != 0 {
                    let immediate = self.number(size)?;
                    self.alu(op >> 3, Operand::Reg(0), immediate, size)?;
                } else {
                    let (rm, reg) = self.pair(size)?;
                    let (dst, src) = if op & 2 == 0 { (rm, reg) } else { (reg, rm) };
                    self.alu(op >> 3, dst, self.load(src, size)?, size)?;
                }
            }
            0xc1 | 0xd1 | 0xd3 if n >= 4 => {
                let byte = self.take(1)? as u8;
                let group = (byte >> 3) & 7;
                let dst = self.operand(byte, n)?;
                if !matches!(group, 4 | 5 | 7) {
                    return Err(Error::Instruction);
                }
                let bits = n * 8;
                let count = match op {
                    0xc1 => self.take(1)? as usize,
                    0xd1 => 1,
                    _ => self.r.g[1] as usize,
                } & (bits - 1);
                let x = self.load(dst, n)?;
                let mut v = x;
                if count != 0 {
                    v = match group {
                        4 => x << count,
                        5 => x >> count,
                        _ => ((signed(x, bits) as i64) >> count) as u64,
                    };
                    let f = &mut self.r.flags;
                    f.logical(v, n);
                    f.c = x & (1 << if group == 4 { bits - count } else { count - 1 }) != 0;
                    if count == 1 {
                        f.v = match group {
                            4 => f.n != f.c,
                            5 => x >> (bits - 1) != 0,
                            _ => false,
                        };
                    }
                }
                self.put(dst, n, v)?;
            }
            0x69 | 0x6b => {
                let (src, dst) = self.pair(n)?;
                let immediate = if op == 0x6b {
                    self.displacement(1)?
                } else {
                    self.number(n)?
                };
                self.multiply(dst, self.load(src, n)?, immediate)?;
            }
            0xfe | 0xff => {
                let byte = self.take(1)? as u8;
                let group = (byte >> 3) & 7;
                let size = if op == 0xfe {
                    1
                } else if group < 2 {
                    n
                } else {
                    8
                };
                let dest = self.operand(byte, size)?;
                let v = self.load(dest, size)?;
                match group {
                    0 | 1 => {
                        let saved = self.r.flags.c;
                        let result = self.r.flags.arithmetic(v, 1, size, group == 1, false);
                        self.r.flags.c = saved;
                        self.put(dest, size, result)?;
                    }
                    2 | 4 if op == 0xff && !word => {
                        if group == 2 {
                            self.push(self.next)?;
                        }
                        self.next = v;
                    }
                    6 if op == 0xff && !word => self.push(v)?,
                    _ => return Err(Error::Instruction),
                }
            }
            _ => return Err(Error::Instruction),
        }
        Ok(None)
    }
}

pub(super) fn step(r: &mut Registers, mem: &mut Space<'_>) -> Result<Option<Call>> {
    let start = r.pc;
    let mut bytes = [0; 15];
    let valid = mem.instruction(start, &mut bytes)?;
    let mut machine = Decoder {
        bytes,
        valid,
        cursor: 0,
        next: start,
        r,
        mem,
        rex: 0,
        n: 4,
    };
    let trap = machine.run()?;
    machine.r.pc = machine.next;
    Ok(trap)
}
