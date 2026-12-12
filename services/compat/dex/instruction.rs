//! Packed DEX code units to checked operations. Offsets use the start of
//! the current instruction and never escape its code item.
#![forbid(unsafe_code)]
use super::{Code, Error, Result};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    Virtual,
    Super,
    Direct,
    Static,
    Interface,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Condition {
    Equal,
    NotEqual,
    Less,
    AtLeast,
    Greater,
    AtMost,
}
impl Condition {
    fn from(i: u8) -> Self {
        [
            Self::Equal,
            Self::NotEqual,
            Self::Less,
            Self::AtLeast,
            Self::Greater,
            Self::AtMost,
        ][i as usize]
    }
    pub fn test(self, lhs: i32, rhs: i32) -> bool {
        match self {
            Self::Equal => lhs == rhs,
            Self::NotEqual => lhs != rhs,
            Self::Less => lhs < rhs,
            Self::AtLeast => lhs >= rhs,
            Self::Greater => lhs > rhs,
            Self::AtMost => lhs <= rhs,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Arithmetic {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    And,
    Or,
    Xor,
    ShiftLeft,
    ShiftRight,
    UnsignedRight,
    ReverseSub,
}
impl Arithmetic {
    fn from(i: u8) -> Self {
        [
            Self::Add,
            Self::Sub,
            Self::Mul,
            Self::Div,
            Self::Mod,
            Self::And,
            Self::Or,
            Self::Xor,
            Self::ShiftLeft,
            Self::ShiftRight,
            Self::UnsignedRight,
        ][i as usize]
    }
    fn literal(i: u8) -> Self {
        if i == 1 {
            Self::ReverseSub
        } else {
            Self::from(i)
        }
    }
    pub fn apply(self, a: i32, b: i32) -> Result<i32> {
        Ok(match self {
            Self::Add => a.wrapping_add(b),
            Self::Sub => a.wrapping_sub(b),
            Self::ReverseSub => b.wrapping_sub(a),
            Self::Mul => a.wrapping_mul(b),
            Self::Div | Self::Mod if b == 0 => return Err(Error::Execute),
            Self::Div => a.wrapping_div(b),
            Self::Mod => a.wrapping_rem(b),
            Self::And => a & b,
            Self::Or => a | b,
            Self::Xor => a ^ b,
            Self::ShiftLeft => a.wrapping_shl(b as u32),
            Self::ShiftRight => a.wrapping_shr(b as u32),
            Self::UnsignedRight => (a as u32).wrapping_shr(b as u32) as i32,
        })
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Args {
    registers: [u8; 5],
    count: u8,
}
impl Args {
    pub fn slice(&self) -> &[u8] {
        &self.registers[..self.count as usize]
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Op {
    Nop,
    Move {
        to: u8,
        from: u8,
        object: bool,
    },
    Result {
        to: u8,
        object: bool,
    },
    Return(Option<(u8, bool)>),
    Value(u8, i32),
    String(u8, u16),
    Class(u8, u16),
    New(u8, u16),
    Length(u8, u8),
    Array {
        to: u8,
        length: u8,
        ty: u16,
    },
    Filled(u16, Args),
    Element {
        put: bool,
        object: bool,
        value: u8,
        array: u8,
        index: u8,
    },
    Cast(u8, u16),
    Jump(u16),
    If(Condition, u8, Option<u8>, u16),
    Field {
        put: bool,
        object: bool,
        value: u8,
        owner: u8,
        index: u16,
    },
    Call(Kind, u16, Args),
    Neg {
        to: u8,
        from: u8,
        complement: bool,
    },
    FloatInt(u8, u8),
    Calc(Arithmetic, u8, u8, u8),
    Literal(Arithmetic, u8, u8, i32),
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Step {
    pub op: Op,
    pub next: u16,
}

fn valid(ok: bool) -> Result<()> {
    if ok { Ok(()) } else { Err(Error::InvalidCode) }
}
pub fn decode(code: Code<'_>, start: u16) -> Result<Step> {
    let mut pos = usize::from(start);
    let mut read = || {
        let word = code.word(pos).map_err(|_| Error::InvalidCode)?;
        pos += 1;
        Ok::<_, Error>(word)
    };
    let reg = |r: u16| {
        valid(r < code.registers && r < super::REGISTERS as u16)?;
        Ok::<_, Error>(r as u8)
    };
    let target = |delta: i32| {
        let at = i64::from(start) + i64::from(delta);
        valid(delta != 0 && (0..code.units() as i64).contains(&at))?;
        u16::try_from(at).map_err(|_| Error::InvalidCode)
    };
    let first = read()?;
    let tag = first as u8;
    let a = first >> 8;
    let (lo, hi) = (a & 15, a >> 4);
    let op = match tag {
        0x00 if a == 0 => Op::Nop,
        0x01 | 0x07 => Op::Move {
            to: reg(lo)?,
            from: reg(hi)?,
            object: tag == 7,
        },
        0x02 | 0x08 => Op::Move {
            to: reg(a)?,
            from: reg(read()?)?,
            object: tag == 8,
        },
        0x03 | 0x09 if a == 0 => Op::Move {
            to: reg(read()?)?,
            from: reg(read()?)?,
            object: tag == 9,
        },
        0x0a | 0x0c => Op::Result {
            to: reg(a)?,
            object: tag == 12,
        },
        0x0e if a == 0 => Op::Return(None),
        0x0f | 0x11 => Op::Return(Some((reg(a)?, tag == 17))),
        0x12 => Op::Value(reg(lo)?, (first as i16 >> 12) as i32),
        0x13 => Op::Value(reg(a)?, read()? as i16 as i32),
        0x14 => Op::Value(reg(a)?, i32::from(read()?) | (i32::from(read()?) << 16)),
        0x15 => Op::Value(reg(a)?, i32::from(read()?) << 16),
        0x1a => Op::String(reg(a)?, read()?),
        0x1c => Op::Class(reg(a)?, read()?),
        0x1f => Op::Cast(reg(a)?, read()?),
        0x21 => Op::Length(reg(lo)?, reg(hi)?),
        0x22 => Op::New(reg(a)?, read()?),
        0x23 => Op::Array {
            to: reg(lo)?,
            length: reg(hi)?,
            ty: read()?,
        },
        0x28 => Op::Jump(target(a as i8 as i32)?),
        0x29 if a == 0 => Op::Jump(target(read()? as i16 as i32)?),
        0x2a if a == 0 => Op::Jump(target(i32::from(read()?) | (i32::from(read()?) << 16))?),
        0x32..=0x37 => Op::If(
            Condition::from(tag - 0x32),
            reg(lo)?,
            Some(reg(hi)?),
            target(read()? as i16 as i32)?,
        ),
        0x38..=0x3d => Op::If(
            Condition::from(tag - 0x38),
            reg(a)?,
            None,
            target(read()? as i16 as i32)?,
        ),
        0x44 | 0x46 | 0x4b | 0x4d => {
            let pair = read()?;
            Op::Element {
                put: tag >= 0x4b,
                object: matches!(tag, 0x46 | 0x4d),
                value: reg(a)?,
                array: reg(pair & 255)?,
                index: reg(pair >> 8)?,
            }
        }
        0x52 | 0x54 | 0x59 | 0x5b => Op::Field {
            put: tag >= 0x59,
            object: matches!(tag, 0x54 | 0x5b),
            value: reg(lo)?,
            owner: reg(hi)?,
            index: read()?,
        },
        0x24 | 0x25 | 0x6e..=0x72 | 0x74..=0x78 => {
            let filled = tag <= 0x25;
            let range = tag == 0x25 || tag >= 0x74;
            let index = read()?;
            let list = read()?;
            let count = if range { a } else { hi };
            if filled {
                valid(count <= super::ARRAY_LIMIT as u16 && (count > 0 || list == 0))?;
            } else {
                valid(count <= 5 && count <= code.outs)?;
            }
            let mut args = Args {
                registers: [0; 5],
                count: count as u8,
            };
            for i in 0..5u16 {
                let value = if range {
                    0
                } else if i == 4 {
                    lo
                } else {
                    (list >> (4 * i)) & 15
                };
                if i < count {
                    args.registers[i as usize] = reg(if range {
                        list.checked_add(i).ok_or(Error::InvalidCode)?
                    } else {
                        value
                    })?;
                } else {
                    valid(value == 0)?;
                }
            }
            if filled {
                Op::Filled(index, args)
            } else {
                let kind = [
                    Kind::Virtual,
                    Kind::Super,
                    Kind::Direct,
                    Kind::Static,
                    Kind::Interface,
                ][(tag - if range { 0x74 } else { 0x6e }) as usize];
                valid(count > 0 || kind == Kind::Static)?;
                Op::Call(kind, index, args)
            }
        }
        0x7b | 0x7c => Op::Neg {
            to: reg(lo)?,
            from: reg(hi)?,
            complement: tag == 0x7c,
        },
        0x87 => Op::FloatInt(reg(lo)?, reg(hi)?),
        0x90..=0x9a => {
            let bc = read()?;
            Op::Calc(
                Arithmetic::from(tag - 0x90),
                reg(a)?,
                reg(bc & 255)?,
                reg(bc >> 8)?,
            )
        }
        0xb0..=0xba => Op::Calc(Arithmetic::from(tag - 0xb0), reg(lo)?, reg(lo)?, reg(hi)?),
        0xd0..=0xd7 => Op::Literal(
            Arithmetic::literal(tag - 0xd0),
            reg(lo)?,
            reg(hi)?,
            read()? as i16 as i32,
        ),
        0xd8..=0xe2 => {
            let next = read()?;
            Op::Literal(
                Arithmetic::literal(tag - 0xd8),
                reg(a)?,
                reg(next & 255)?,
                (next as i16 >> 8) as i32,
            )
        }
        _ => return Err(Error::Instruction),
    };
    Ok(Step {
        op,
        next: u16::try_from(pos).map_err(|_| Error::Bounds)?,
    })
}
