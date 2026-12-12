//! A64 integer execution. X31 denotes SP only for the instruction forms
//! that explicitly select it. All addresses refer to software memory.
#![forbid(unsafe_code)]
use super::{Call, Error, Flags, Registers, Result, Space, mask, signed};

fn valid(b: bool) -> Result<()> {
    if b { Ok(()) } else { Err(Error::Instruction) }
}
pub(super) fn condition(f: Flags, tag: u32) -> bool {
    if tag >= 14 {
        return true;
    }
    let yes = match tag >> 1 {
        0 => f.z,
        1 => f.c,
        2 => f.n,
        3 => f.v,
        4 => f.c && !f.z,
        5 => f.n == f.v,
        _ => f.n == f.v && !f.z,
    };
    yes ^ (tag & 1 != 0)
}
pub(super) fn shift(x: u64, mode: u32, count: usize, n: usize) -> Result<u64> {
    let bits = 8 * n;
    valid(count < bits)?;
    let x = x & mask(n);
    Ok((match mode {
        0 => x << count,
        1 => x >> count,
        2 => ((signed(x, bits) as i64) >> count) as u64,
        3 => {
            if count == 0 {
                x
            } else {
                (x >> count) | (x << (bits - count))
            }
        }
        _ => return Err(Error::Instruction),
    }) & mask(n))
}
pub(super) fn ones(n: usize) -> u64 {
    if n == 64 { u64::MAX } else { (1u64 << n) - 1 }
}
pub(super) fn bit_mask(w: u32, n: usize) -> Result<u64> {
    let s = (w >> 10) & 63;
    let raw = ((w >> 16) & 64) | (!s & 63);
    valid(raw >= 2)?;
    let size = 1usize << (31 - raw.leading_zeros());
    valid(size <= n * 8)?;
    let count = (s as usize & (size - 1)) + 1;
    valid(count < size)?;
    let rotate = ((w >> 16) as usize) & (size - 1);
    let value = ones(count);
    let elem = if rotate == 0 {
        value
    } else {
        (value >> rotate) | (value << (size - rotate)) & ones(size)
    };
    let mut out = 0;
    for i in (0..8 * n).step_by(size) {
        out |= elem << i;
    }
    Ok(out)
}
fn reg(r: &Registers, id: usize, n: usize) -> u64 {
    if id == 31 { 0 } else { r.g[id] & mask(n) }
}
fn set(r: &mut Registers, id: usize, v: u64, n: usize) {
    if id != 31 {
        r.g[id] = v & mask(n);
    }
}
fn base(r: &Registers, id: usize) -> Result<u64> {
    if id == 31 && r.g[31] % 16 != 0 {
        return Err(Error::Address);
    }
    Ok(r.g[id])
}

pub(super) fn step(r: &mut Registers, mem: &mut Space<'_>) -> Result<Option<Call>> {
    if r.pc % 4 != 0 {
        return Err(Error::Address);
    }
    let w = mem.fetch(r.pc, 4)? as u32;
    let n = if w >> 31 != 0 { 8 } else { 4 };
    let (rd, rn, rm) = (
        (w & 31) as usize,
        ((w >> 5) & 31) as usize,
        ((w >> 16) & 31) as usize,
    );
    let (a, b) = (reg(r, rn, n), reg(r, rm, n));
    let (imm6, mode) = (((w >> 10) & 63) as usize, (w >> 22) & 3);
    let mut next = r.pc.wrapping_add(4);
    let mut trap = None;
    if w == 0xd4000001 {
        trap = Some(r.syscall(next));
    } else if matches!(w, 0xd503201f | 0xd503245f) {
        // NOP and BTI c on the interpreter's non-speculative control flow.
    } else if matches!(w & 0xfffffc1f, 0xd65f0000 | 0xd61f0000 | 0xd63f0000) {
        valid(rn != 31)?;
        next = r.g[rn];
        if w & 0xfffffc1f == 0xd63f0000 {
            r.g[30] = r.pc + 4;
        }
    } else if w & 0x7c000000 == 0x14000000 {
        if w >> 31 != 0 {
            r.g[30] = next;
        }
        next = r.pc.wrapping_add(signed((w & 0x03ff_ffff) as u64, 26) << 2);
    } else if w & 0xff000010 == 0x54000000 {
        if condition(r.flags, w & 15) {
            next = r.pc.wrapping_add(signed((w >> 5) as u64, 19) << 2);
        }
    } else if w & 0x7e000000 == 0x34000000 {
        if (reg(r, rd, n) != 0) == (w & (1 << 24) != 0) {
            next = r.pc.wrapping_add(signed((w >> 5) as u64, 19) << 2);
        }
    } else if w & 0x7e000000 == 0x36000000 {
        let k = ((w >> 26) & 32) | ((w >> 19) & 31);
        if (reg(r, rd, n) & (1 << k) != 0) == (w & (1 << 24) != 0) {
            next = r.pc.wrapping_add(signed((w >> 5) as u64, 14) << 2);
        }
    } else if w & 0x1f000000 == 0x10000000 {
        let imm = signed(
            (((w >> 5) & 0x7ffff) as u64) << 2 | ((w >> 29) & 3) as u64,
            21,
        );
        let value = if n == 8 {
            (r.pc & !4095).wrapping_add(imm << 12)
        } else {
            r.pc.wrapping_add(imm)
        };
        set(r, rd, value, 8);
    } else if w & 0x1f800000 == 0x12800000 {
        let shift = ((w >> 21) & 3) * 16;
        valid(shift < n as u32 * 8)?;
        let v = (((w >> 5) & 65535) as u64) << shift;
        let value = match (w >> 29) & 3 {
            0 => !v,
            2 => v,
            3 => (reg(r, rd, n) & !(65535u64 << shift)) | v,
            _ => return Err(Error::Instruction),
        };
        set(r, rd, value, n);
    } else if w & 0x1f800000 == 0x11000000 || w & 0x1f200000 == 0x0b000000 {
        let immediate = w & (1 << 28) != 0;
        let sub = w & (1 << 30) != 0;
        let flags = w & (1 << 29) != 0;
        let (left, right) = if immediate {
            let value = ((w >> 10) & 4095) as u64;
            (
                r.g[rn] & mask(n),
                if mode & 1 == 1 { value << 12 } else { value },
            )
        } else {
            valid(mode != 3)?;
            (a, shift(b, mode, imm6, n)?)
        };
        let value = if flags {
            r.flags.arithmetic(left, right, n, sub, true)
        } else if sub {
            left.wrapping_sub(right)
        } else {
            left.wrapping_add(right)
        };
        if immediate && !flags {
            r.g[rd] = value & mask(n);
        } else {
            set(r, rd, value, n);
        }
    } else if w & 0x1f000000 == 0x0a000000 || w & 0x1f800000 == 0x12000000 {
        let immediate = w & (1 << 24) == 0 && w & (1 << 28) != 0;
        let rhs = if immediate {
            bit_mask(w, n)?
        } else {
            let v = shift(b, mode, imm6, n)?;
            if w & (1 << 21) != 0 { !v } else { v }
        };
        let kind = (w >> 29) & 3;
        let value = match kind {
            0 => a & rhs,
            1 => a | rhs,
            2 => a ^ rhs,
            _ => r.flags.logical(a & rhs, n),
        };
        if immediate && kind != 3 {
            r.g[rd] = value & mask(n);
        } else {
            set(r, rd, value, n);
        }
    } else if w & 0x1f800000 == 0x13000000 {
        let rotate = ((w >> 16) & 63) as usize;
        let kind = (w >> 29) & 3;
        valid((mode & 1 != 0) == (n == 8) && rotate < n * 8 && imm6 < n * 8 && kind != 3)?;
        let (offset, bits, value) = if rotate <= imm6 {
            (0, imm6 - rotate + 1, a >> rotate)
        } else {
            (n * 8 - rotate, imm6 + 1, a)
        };
        let v = value & ones(bits);
        let result = match kind {
            0 => signed(v, bits) << offset,
            1 => (reg(r, rd, n) & !(ones(bits) << offset)) | (v << offset),
            _ => v << offset,
        };
        set(r, rd, result, n);
    } else if w & 0xffe00000 == 0x9ba00000 {
        // UMADDL and UMSUBL consume W operands but a full X addend.
        let product = reg(r, rn, 4) * reg(r, rm, 4);
        let c = reg(r, ((w >> 10) & 31) as usize, 8);
        let v = if w & (1 << 15) == 0 {
            c.wrapping_add(product)
        } else {
            c.wrapping_sub(product)
        };
        set(r, rd, v, 8);
    } else if w & 0x7fe00000 == 0x1b000000 {
        let c = reg(r, ((w >> 10) & 31) as usize, n);
        let m = a.wrapping_mul(b);
        let result = if w & (1 << 15) == 0 {
            c.wrapping_add(m)
        } else {
            c.wrapping_sub(m)
        };
        set(r, rd, result, n);
    } else if w & 0x3fe00800 == 0x1a800000 {
        let v = if condition(r.flags, (w >> 12) & 15) {
            a
        } else {
            let other = if w & (1 << 30) != 0 { !b } else { b };
            other.wrapping_add(u64::from(w >> 10 & 1))
        };
        set(r, rd, v, n);
    } else if w & 0x3fe00410 == 0x3a400000 {
        if condition(r.flags, (w >> 12) & 15) {
            let value = if w & (1 << 11) != 0 { rm as u64 } else { b };
            r.flags.arithmetic(a, value, n, w & (1 << 30) != 0, true);
        } else {
            r.flags = Flags {
                n: w & 8 != 0,
                z: w & 4 != 0,
                c: w & 2 != 0,
                v: w & 1 != 0,
                ..Flags::default()
            };
        }
    } else if w & 0xbf000000 == 0x18000000 {
        let size = if w & (1 << 30) != 0 { 8 } else { 4 };
        let at = r.pc.wrapping_add(signed((w >> 5) as u64, 19) << 2);
        set(r, rd, mem.get(at, size)?, size);
    } else if w & 0x3f000000 == 0x39000000
        || w & 0x3f200000 == 0x38000000
        || w & 0x3f200c00 == 0x38200800
    {
        let size = 1usize << (w >> 30);
        let scaled = w & (1 << 24) != 0;
        let indexed = !scaled && w & (1 << 21) != 0;
        let index = if scaled || indexed { 0 } else { (w >> 10) & 3 };
        valid(index != 2 && (index == 0 || rn == 31 || rn != rd))?;
        let off = if indexed {
            let offset = match (w >> 13) & 7 {
                2 => reg(r, rm, 4),
                3 | 7 => reg(r, rm, 8),
                6 => signed(reg(r, rm, 4), 32),
                _ => return Err(Error::Instruction),
            };
            if w & 4096 == 0 {
                offset
            } else {
                offset.wrapping_mul(size as u64)
            }
        } else if scaled {
            u64::from((w >> 10) & 4095) * size as u64
        } else {
            signed(u64::from(w >> 12), 9)
        };
        let original = base(r, rn)?;
        let advanced = original.wrapping_add(off);
        let at = if index == 1 { original } else { advanced };
        match mode {
            0 => mem.put(at, size, reg(r, rd, size))?,
            1 => set(r, rd, mem.get(at, size)?, 8),
            2 if size < 8 => set(r, rd, signed(mem.get(at, size)?, size * 8), 8),
            3 if size < 4 => set(r, rd, signed(mem.get(at, size)?, size * 8), 4),
            _ => return Err(Error::Instruction),
        }
        if index != 0 {
            r.g[rn] = advanced;
        }
    } else if w & 0x3e000000 == 0x28000000 {
        let size = if w >> 31 == 1 { 8 } else { 4 };
        let index = (w >> 23) & 3;
        let rt2 = ((w >> 10) & 31) as usize;
        let load = w & (1 << 22) != 0;
        valid(
            w & (1 << 30) == 0
                && index != 0
                && (!load || rd != rt2)
                && (index == 2 || rn == 31 || (rn != rd && rn != rt2)),
        )?;
        let start = base(r, rn)?;
        let advanced = start.wrapping_add(signed((w >> 15) as u64, 7).wrapping_mul(size as u64));
        let at = if index == 1 { start } else { advanced };
        let second = at.wrapping_add(size as u64);
        if load {
            let pair = (mem.get(at, size)?, mem.get(second, size)?);
            set(r, rd, pair.0, size);
            set(r, rt2, pair.1, size);
        } else {
            mem.writable(at, 2 * size)?;
            mem.put(at, size, reg(r, rd, size))?;
            mem.put(second, size, reg(r, rt2, size))?;
        }
        if index != 2 {
            r.g[rn] = advanced;
        }
    } else {
        return Err(Error::Instruction);
    }
    r.pc = next;
    Ok(trap)
}
