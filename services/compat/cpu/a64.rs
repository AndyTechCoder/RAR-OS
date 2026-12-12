//! Additional checked integer operations emitted by freestanding compilers.
//! Keep address generation distinct from SP and zero-register selection.
#![forbid(unsafe_code)]
use super::super::{
    Error,
    arm::{bit_mask, condition, ones, shift},
};
use super::{Flags, Registers, Result, Space, bad, mask, signed};

#[derive(Clone, Copy)]
enum Action {
    // Byte arrays keep the largest enum variant two-byte aligned. The
    // compiler folds these fixed-size conversions into native loads.
    Constant([u8; 8]),
    Nop,
    Logical {
        kind: u8,
        shift: u8,
        bits: u8,
        invert: bool,
    },
    Mask(u8, [u8; 8]),
    Extract {
        kind: u8,
        right: u8,
        bits: u8,
        left: u8,
    },
    Product {
        addend: u8,
        subtract: bool,
        long: bool,
    },
    Choose(u8, bool, bool),
    Compare {
        immediate: bool,
        subtract: bool,
        tag: u8,
        otherwise: u8,
    },
    // mode 0 offset, 1 post-increment, 2 register, 3 pre-increment.
    Memory {
        load: bool,
        signed_width: u8,
        other: u8,
        mode: u8,
        delta: i16,
        extend: u8,
        scaled: bool,
    },
}

#[derive(Clone, Copy)]
pub(super) struct Instruction {
    dst: u8,
    first: u8,
    second: u8,
    width: u8,
    action: Action,
}

fn get(r: &Registers, id: u8, n: usize) -> u64 {
    if id == 31 {
        0
    } else {
        r.g[id as usize] & mask(n)
    }
}
fn put(r: &mut Registers, id: u8, n: usize, v: u64) {
    if id != 31 {
        r.g[id as usize] = v & mask(n);
    }
}
fn logical(r: &mut Registers, op: u8, x: u64, y: u64, n: usize) -> u64 {
    match op {
        0 => x & y,
        1 => x | y,
        2 => x ^ y,
        _ => r.flags.logical(x & y, n),
    }
}

impl Instruction {
    pub(super) fn run(self, r: &mut Registers, m: &mut Space<'_>) -> Result<()> {
        let n = usize::from(self.width);
        let a = get(r, self.first, n);
        let b = get(r, self.second, n);
        let result = match self.action {
            Action::Nop => return Ok(()),
            Action::Constant(v) => u64::from_le_bytes(v),
            Action::Logical {
                kind,
                shift: mode,
                bits,
                invert,
            } => {
                let val = shift(b, mode.into(), bits.into(), n)?;
                logical(r, kind, a, if invert { !val } else { val }, n)
            }
            Action::Mask(kind, v) => logical(r, kind, a, u64::from_le_bytes(v), n),
            Action::Extract {
                kind,
                right,
                bits,
                left,
            } => {
                let v = (a >> right) & ones(bits.into());
                match kind {
                    0 => signed(v, bits.into()) << left,
                    1 => (get(r, self.dst, n) & !(ones(bits.into()) << left)) | (v << left),
                    _ => v << left,
                }
            }
            Action::Product {
                addend,
                subtract,
                long,
            } => {
                let c = get(r, addend, n);
                let value = if long {
                    u64::from(a as u32) * u64::from(b as u32)
                } else {
                    a.wrapping_mul(b)
                };
                if subtract {
                    c.wrapping_sub(value)
                } else {
                    c.wrapping_add(value)
                }
            }
            Action::Choose(cond, invert, inc) => {
                if condition(r.flags, cond.into()) {
                    a
                } else {
                    (if invert { !b } else { b }).wrapping_add(u64::from(inc))
                }
            }
            Action::Compare {
                immediate,
                subtract,
                tag,
                otherwise,
            } => {
                if condition(r.flags, tag.into()) {
                    let other = if immediate { u64::from(self.second) } else { b };
                    r.flags.arithmetic(a, other, n, subtract, true);
                } else {
                    r.flags = Flags {
                        n: otherwise & 8 != 0,
                        z: otherwise & 4 != 0,
                        c: otherwise & 2 != 0,
                        v: otherwise & 1 != 0,
                        ..Flags::default()
                    };
                }
                return Ok(());
            }
            Action::Memory {
                load,
                signed_width,
                other,
                mode,
                delta,
                extend,
                scaled,
            } => {
                let base = r.g[self.first as usize];
                if self.first == 31 && base & 15 != 0 {
                    return Err(Error::Address);
                }
                let displacement = if mode == 2 {
                    let i = match extend {
                        2 => get(r, self.second, 4),
                        6 => signed(get(r, self.second, 4), 32),
                        _ => get(r, self.second, 8),
                    };
                    if scaled { i.wrapping_mul(n as u64) } else { i }
                } else {
                    delta as u64
                };
                let next = base.wrapping_add(displacement);
                let addr = if mode == 1 { base } else { next };
                let last = addr.wrapping_add(n as u64);
                if load {
                    let v = m.get(addr, n)?;
                    if other != 32 {
                        let y = m.get(last, n)?;
                        put(r, other, n, y);
                    }
                    if signed_width != 0 {
                        put(r, self.dst, signed_width.into(), signed(v, n * 8));
                    } else {
                        put(r, self.dst, n, v);
                    }
                } else {
                    if other != 32 {
                        m.writable(addr, n * 2)?;
                    }
                    m.put(addr, n, get(r, self.dst, n))?;
                    if other != 32 {
                        m.put(last, n, get(r, other, n))?;
                    }
                }
                if mode == 1 || mode == 3 {
                    r.g[self.first as usize] = next;
                }
                return Ok(());
            }
        };
        put(r, self.dst, n, result);
        Ok(())
    }
}

pub(super) fn decode(w: u32, pc: u32) -> Result<Instruction> {
    let dst = (w & 31) as u8;
    let first = ((w >> 5) & 31) as u8;
    let second = ((w >> 16) & 31) as u8;
    let mut width = if w >> 31 != 0 { 8 } else { 4 };
    let cond = ((w >> 12) & 15) as u8;
    let kind = ((w >> 29) & 3) as u8;
    let bits = ((w >> 10) & 63) as u8;
    let action = if w == 0xd503201f {
        Action::Nop
    } else if w & 0x1f000000 == 0x10000000 {
        let imm = signed(
            (u64::from(w >> 5 & 0x7ffff) << 2) | u64::from(w >> 29 & 3),
            21,
        );
        let address = if width == 8 {
            (u64::from(pc) & !4095).wrapping_add(imm << 12)
        } else {
            u64::from(pc).wrapping_add(imm)
        };
        width = 8;
        Action::Constant(address.to_le_bytes())
    } else if w & 0x1f000000 == 0x0a000000 {
        if bits >= width * 8 {
            return bad();
        }
        Action::Logical {
            kind,
            shift: ((w >> 22) & 3) as u8,
            bits,
            invert: w & (1 << 21) != 0,
        }
    } else if w & 0x1f800000 == 0x12000000 {
        if dst == 31 && kind != 3 {
            return bad();
        }
        Action::Mask(kind, bit_mask(w, width as usize)?.to_le_bytes())
    } else if w & 0x1f800000 == 0x13000000 {
        let rotate = ((w >> 16) & 63) as u8;
        if (w >> 22 & 1) != (w >> 31) || rotate >= width * 8 || bits >= width * 8 || kind == 3 {
            return bad();
        }
        let (right, len, left) = if rotate <= bits {
            (rotate, bits - rotate + 1, 0)
        } else {
            (0, bits + 1, width * 8 - rotate)
        };
        Action::Extract {
            kind,
            right,
            bits: len,
            left,
        }
    } else if w & 0x7fe00000 == 0x1b000000 || w & 0xffe00000 == 0x9ba00000 {
        Action::Product {
            addend: ((w >> 10) & 31) as u8,
            subtract: w & (1 << 15) != 0,
            long: w & (1 << 23) != 0,
        }
    } else if w & 0x3fe00800 == 0x1a800000 {
        Action::Choose(cond, w & (1 << 30) != 0, w & (1 << 10) != 0)
    } else if w & 0x3fe00410 == 0x3a400000 {
        Action::Compare {
            immediate: w & (1 << 11) != 0,
            subtract: w & (1 << 30) != 0,
            tag: cond,
            otherwise: dst & 15,
        }
    } else if w & 0x3e000000 == 0x28000000 {
        let other = ((w >> 10) & 31) as u8;
        let load = w & (1 << 22) != 0;
        let mode = match (w >> 23) & 3 {
            1 => 1,
            2 => 0,
            3 => 3,
            _ => return bad(),
        };
        if w & (1 << 30) != 0
            || load && dst == other
            || mode != 0 && first != 31 && (first == dst || first == other)
        {
            return bad();
        }
        let delta = (signed(u64::from(w >> 15), 7) as i16) * i16::from(width);
        Action::Memory {
            load,
            signed_width: 0,
            other,
            mode,
            delta,
            extend: 0,
            scaled: false,
        }
    } else if w & 0x3f000000 == 0x39000000
        || w & 0x3f200000 == 0x38000000
        || w & 0x3f200c00 == 0x38200800
    {
        width = 1 << (w >> 30);
        let op = (w >> 22) & 3;
        let signed_width = match op {
            0 | 1 => 0,
            2 if width < 8 => 8,
            3 if width < 4 => 4,
            _ => return bad(), // PRFM and unallocated encodings
        };
        let extend = ((w >> 13) & 7) as u8;
        let (mode, delta) = if w & (1 << 24) != 0 {
            (0, ((w >> 10) & 4095) as i16 * i16::from(width))
        } else if w & (1 << 21) != 0 {
            if !matches!(extend, 2 | 3 | 6 | 7) {
                return bad();
            }
            (2, 0)
        } else {
            let mode = ((w >> 10) & 3) as u8;
            if mode == 2 || mode != 0 && first != 31 && first == dst {
                return bad();
            }
            (mode, signed(u64::from(w >> 12), 9) as i16)
        };
        Action::Memory {
            load: op != 0,
            signed_width,
            other: 32,
            mode,
            delta,
            extend,
            scaled: w & 4096 != 0,
        }
    } else {
        return bad();
    };
    Ok(Instruction {
        dst,
        first,
        second,
        width,
        action,
    })
}
