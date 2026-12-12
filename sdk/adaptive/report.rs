//! Private, canonical seat reports. The register never carries text or an address.
#![forbid(unsafe_code)]

pub const LEFT: u8 = 1;
pub const RIGHT: u8 = 2;
pub const UP: u8 = 3;
pub const DOWN: u8 = 4;
pub const SHIFT: u8 = 5;
pub const SHIFT_R: u8 = 6;
pub const CTRL: u8 = 7;
pub const BACKSPACE: u8 = 8;
pub const TAB: u8 = 9;
pub const CTRL_R: u8 = 11;
pub const ENTER: u8 = 13;
pub const ESC: u8 = 27;
pub const DELETE: u8 = 127;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Report {
    Key { code: u8, down: bool },
    Pointer { dx: i16, dy: i16, left: bool },
}

impl Report {
    pub const EMPTY: Self = Self::Pointer {
        dx: 0,
        dy: 0,
        left: false,
    };

    pub fn pack(self) -> Option<u64> {
        match self {
            Self::Key { code, down } if valid(code) => {
                Some(1 | (u64::from(code) << 8) | (u64::from(down) << 16))
            }
            Self::Pointer { dx, dy, left }
                if (-255..=255).contains(&dx) && (-255..=255).contains(&dy) =>
            {
                Some(
                    2 | (u64::from(left) << 8)
                        | (u64::from(dx as u16) << 16)
                        | (u64::from(dy as u16) << 32),
                )
            }
            _ => None,
        }
    }

    pub fn parse(word: u64) -> Option<Self> {
        let value = match word as u8 {
            1 => Self::Key {
                code: (word >> 8) as u8,
                down: word & (1 << 16) != 0,
            },
            2 => Self::Pointer {
                dx: (word >> 16) as i16,
                dy: (word >> 32) as i16,
                left: word & 256 != 0,
            },
            _ => return None,
        };
        (value.pack() == Some(word)).then_some(value)
    }
}

pub fn valid(code: u8) -> bool {
    matches!(code,LEFT|RIGHT|UP|DOWN|SHIFT|SHIFT_R|CTRL|BACKSPACE|TAB|CTRL_R|ENTER|ESC|DELETE|
        b'a'..=b'z'|b'0'..=b'9'|b' '|b'-'|b'='|b'['|b']'|b'\\'|b';'|b'\''|0x60|b','|b'.'|b'/')
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_spelling_no_hidden_input() {
        for code in 0..=255 {
            for down in [true, false] {
                let r = Report::Key { code, down };
                let word = 1 | (u64::from(code) << 8) | (u64::from(down) << 16);
                let legal = valid(code);
                assert_eq!(r.pack(), legal.then_some(word));
                assert_eq!(Report::parse(word), legal.then_some(r));
                for high in 17..64 {
                    assert_eq!(Report::parse(word | (1 << high)), None);
                }
            }
        }
        assert_eq!((0..=255).filter(|&k| valid(k)).count(), 61);
        for dx in [-256, -255, -1, 0, 1, 255, 256, i16::MIN, i16::MAX] {
            for dy in [-256, -255, -1, 0, 1, 255, 256, i16::MIN, i16::MAX] {
                for left in [false, true] {
                    let r = Report::Pointer { dx, dy, left };
                    let word = 2
                        | (u64::from(left) << 8)
                        | (u64::from(dx as u16) << 16)
                        | (u64::from(dy as u16) << 32);
                    let good = dx.unsigned_abs() <= 255 && dy.unsigned_abs() <= 255;
                    assert_eq!(Report::parse(word), good.then_some(r));
                    assert_eq!(r.pack(), good.then_some(word));
                    for high in (9..16).chain(48..64) {
                        assert_eq!(Report::parse(word | (1 << high)), None);
                    }
                }
            }
        }
        for n in [0, 3, 0xff, u64::MAX, u64::MAX - 1, u64::MAX - 2] {
            assert_eq!(Report::parse(n), None);
        }
    }
}
