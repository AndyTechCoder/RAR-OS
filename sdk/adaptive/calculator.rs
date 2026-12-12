//! Native Calculator vocabulary and strict wire codec. The application
//! cannot send a string, address, location, color or RAR control.
#![forbid(unsafe_code)]
use super::client::{Payload, Schema};
use core::fmt;

pub const MAX: u64 = 999_999_999_999;
pub const FRACTION: u8 = 6;
const MASK: u64 = (1u64 << 40) - 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Add,
    Subtract,
    Multiply,
    Divide,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Digit(u8),
    Point,
    Negate,
    Erase,
    Clear,
    Apply(Op),
    Equals,
    Percent,
    Read,
}
impl Key {
    pub fn from_byte(b: u8) -> Option<Self> {
        Some(match b {
            b'0'..=b'9' => Self::Digit(b - b'0'),
            b'.' | b',' => Self::Point,
            b'+' => Self::Apply(Op::Add),
            b'-' => Self::Apply(Op::Subtract),
            b'*' => Self::Apply(Op::Multiply),
            b'/' => Self::Apply(Op::Divide),
            b'%' => Self::Percent,
            b'=' => Self::Equals,
            b'c' | b'C' => Self::Clear,
            _ => return None,
        })
    }
    pub fn decode(b: u8) -> Option<Self> {
        Some(match b {
            1..=10 => Self::Digit(b - 1),
            11 => Self::Point,
            12 => Self::Negate,
            13 => Self::Erase,
            14 => Self::Clear,
            15..=18 => Self::Apply(operate(b - 14)?),
            19 => Self::Equals,
            20 => Self::Percent,
            21 => Self::Read,
            _ => return None,
        })
    }
}

fn op_code(op: Op) -> u8 {
    match op {
        Op::Add => 1,
        Op::Subtract => 2,
        Op::Multiply => 3,
        Op::Divide => 4,
    }
}
fn operate(code: u8) -> Option<Op> {
    Some(match code {
        1 => Op::Add,
        2 => Op::Subtract,
        3 => Op::Multiply,
        4 => Op::Divide,
        _ => return None,
    })
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Default)]
pub struct Decimal {
    pub magnitude: u64,
    pub places: u8,
    pub negative: bool,
    pub point: bool,
}

impl Decimal {
    pub const ZERO: Self = Self {
        magnitude: 0,
        places: 0,
        negative: false,
        point: false,
    };
    pub fn valid(self) -> bool {
        self.magnitude <= MAX && self.places <= FRACTION && (self.places == 0 || self.point)
    }
    fn bits(self) -> Option<u64> {
        self.valid().then_some(
            self.magnitude
                | (u64::from(self.places) << 40)
                | (u64::from(self.negative) << 43)
                | (u64::from(self.point) << 44),
        )
    }
    fn unpack(word: u64) -> Option<Self> {
        let n = Self {
            magnitude: word & MASK,
            places: ((word >> 40) & 7) as u8,
            negative: word & (1 << 43) != 0,
            point: word & (1 << 44) != 0,
        };
        (n.bits() == Some(word)).then_some(n)
    }
}

impl fmt::Display for Decimal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if !self.valid() {
            return Err(fmt::Error);
        }
        if self.negative {
            f.write_str("-")?;
        }
        let unit = 10u64.pow(u32::from(self.places));
        write!(f, "{}", self.magnitude / unit)?;
        if self.point {
            f.write_str(".")?;
            if self.places != 0 {
                write!(
                    f,
                    "{:0width$}",
                    self.magnitude % unit,
                    width = usize::from(self.places)
                )?;
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Default)]
pub enum Issue {
    #[default]
    None,
    DivideByZero,
    Range,
    InputLimit,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Default)]
pub struct View {
    pub value: Decimal,
    pub left: Decimal,
    pub pending: Option<Op>,
    pub issue: Issue,
    pub replace: bool,
    pub completed: bool,
}
impl View {
    pub fn ready(self) -> bool {
        self.completed && self.issue == Issue::None
    }
    fn valid(self) -> bool {
        if !self.left.valid() || !self.value.valid() {
            return false;
        }
        if self.pending.is_none() && self.left != Decimal::ZERO {
            return false;
        }
        if self.completed
            && (self.pending.is_some()
                || !self.replace
                || self.issue != Issue::None
                || (self.value.negative && self.value.magnitude == 0)
                || (self.value.point
                    && (self.value.places == 0 || self.value.magnitude.is_multiple_of(10))))
        {
            return false;
        }
        match self.issue {
            Issue::DivideByZero | Issue::Range => {
                self.pending.is_none() && self.value == Decimal::ZERO && self.replace
            }
            Issue::InputLimit => !self.replace,
            Issue::None => true,
        }
    }
    pub fn encode(self) -> Option<Payload> {
        if !self.valid() {
            return None;
        }
        let a = self.value.bits()?;
        let b = self.left.bits()?;
        let issue = match self.issue {
            Issue::None => 0,
            Issue::DivideByZero => 1,
            Issue::Range => 2,
            Issue::InputLimit => 3,
        };
        let flags = self.pending.map_or(0, op_code)
            | (issue << 3)
            | (u8::from(self.replace) << 6)
            | (u8::from(self.completed) << 7);
        Some(Payload {
            flags,
            data: [a as u32, ((a >> 32) | (b << 16)) as u32, (b >> 16) as u32],
        })
    }
}

pub struct Calculator;
impl Schema for Calculator {
    type View = View;
    type Event = Key;
    fn encode(k: Key) -> Option<u8> {
        Some(match k {
            Key::Digit(n @ 0..=9) => n + 1,
            Key::Digit(_) => return None,
            Key::Point => 11,
            Key::Negate => 12,
            Key::Erase => 13,
            Key::Clear => 14,
            Key::Apply(op) => 14 + op_code(op),
            Key::Equals => 19,
            Key::Percent => 20,
            Key::Read => 21,
        })
    }
    fn decode(payload: Payload) -> Option<View> {
        let Payload {
            flags,
            data: [a, b, c],
        } = payload;
        let view = View {
            value: Decimal::unpack(u64::from(a) | (u64::from(b & 0xffff) << 32))?,
            left: Decimal::unpack(u64::from(b >> 16) | (u64::from(c) << 16))?,
            pending: if flags & 7 == 0 {
                None
            } else {
                Some(operate(flags & 7)?)
            },
            issue: match (flags >> 3) & 7 {
                0 => Issue::None,
                1 => Issue::DivideByZero,
                2 => Issue::Range,
                3 => Issue::InputLimit,
                _ => return None,
            },
            replace: flags & 64 != 0,
            completed: flags & 128 != 0,
        };
        view.valid().then_some(view)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn strict_two_decimal_encoding() {
        let view = View {
            left: Decimal {
                magnitude: MAX,
                places: 6,
                negative: true,
                point: true,
            },
            value: Decimal {
                magnitude: 2,
                places: 4,
                negative: false,
                point: true,
            },
            pending: Some(Op::Divide),
            ..View::default()
        };
        assert_eq!(view.left.to_string(), "-999999.999999");
        assert_eq!(view.value.to_string(), "0.0002");
        let payload = view.encode().unwrap();
        assert_eq!(Calculator::decode(payload), Some(view));
        for bit in [45, 46, 47, 93, 94, 95] {
            let mut broken = payload;
            broken.data[bit / 32] |= 1 << (bit % 32);
            assert!(Calculator::decode(broken).is_none());
        }
        for flags in [0, 5, 6, 7, 0xff, 0x20, 0xc4, 0x84, 0x1c | 64] {
            assert!(
                Calculator::decode(Payload { flags, ..payload }).is_none(),
                "{flags}"
            );
        }
        for n in [
            Decimal {
                magnitude: MAX + 1,
                ..Decimal::ZERO
            },
            Decimal {
                places: 7,
                point: true,
                ..Decimal::ZERO
            },
            Decimal {
                places: 1,
                point: false,
                ..Decimal::ZERO
            },
        ] {
            assert!(n.bits().is_none());
        }
        for n in 0..=255 {
            let k = Key::decode(n);
            assert_eq!(k.is_some(), (1..=21).contains(&n));
            if let Some(k) = k {
                assert_eq!(Calculator::encode(k), Some(n));
            }
        }
        assert_eq!(Calculator::encode(Key::Digit(10)), None);
    }
}
