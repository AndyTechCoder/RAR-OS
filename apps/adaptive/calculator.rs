//! State and arithmetic for the isolated native Calculator. No rendering,
//! document access, pointer events or operating-system dependencies.
#![forbid(unsafe_code)]
use super::{
    calculator_api::{Decimal, FRACTION, Issue, Key, MAX, Op, View},
    client::Payload,
};

#[derive(Default)]
pub struct Machine {
    screen: View,
    repeat: Option<(Op, Decimal)>,
}

fn parts(value: Decimal) -> (i128, i128) {
    let sign = if value.negative { -1 } else { 1 };
    (
        sign * i128::from(value.magnitude),
        10i128.pow(u32::from(value.places)),
    )
}

fn normalized(mut value: Decimal) -> Decimal {
    while value.places > 0 && value.magnitude.is_multiple_of(10) {
        value.places -= 1;
        value.magnitude /= 10;
    }
    value.negative &= value.magnitude != 0;
    value.point = value.places != 0;
    value
}

/// One rounding boundary, also for relative percentages. Each input is
/// a validated decimal with at most twelve digits. The largest scaled
/// numerator is below 10^30 and all intermediates fit a signed 128-bit word.
fn fraction(top: i128, bottom: i128) -> Result<Decimal, Issue> {
    if bottom == 0 {
        return Err(Issue::DivideByZero);
    }
    let numerator = top.unsigned_abs() * 10u128.pow(u32::from(FRACTION));
    let denominator = bottom.unsigned_abs();
    let mut units = numerator / denominator;
    let twice = (numerator % denominator) * 2;
    if twice > denominator || (twice == denominator && units & 1 != 0) {
        units += 1;
    }
    let mut places = FRACTION;
    while places > 0 && units.is_multiple_of(10) {
        units /= 10;
        places -= 1;
    }
    if units > u128::from(MAX) {
        return Err(Issue::Range);
    }
    Ok(Decimal {
        magnitude: units as u64,
        places,
        point: places != 0,
        negative: units != 0 && (top < 0) != (bottom < 0),
    })
}

fn calculate(a: Decimal, op: Op, b: Decimal) -> Result<Decimal, Issue> {
    let (x, p) = parts(a);
    let (y, q) = parts(b);
    match op {
        Op::Add => fraction(x * q + y * p, p * q),
        Op::Subtract => fraction(x * q - y * p, p * q),
        Op::Multiply => fraction(x * y, p * q),
        Op::Divide => fraction(x * q, p * y),
    }
}

impl Machine {
    pub fn reply(&mut self, code: u8) -> Option<Payload> {
        let key = Key::decode(code)?;
        self.press(key);
        self.screen.encode()
    }
    pub fn view(&self) -> View {
        self.screen
    }

    fn press(&mut self, key: Key) {
        if key == Key::Read {
            return;
        }
        if key == Key::Clear {
            *self = Self::default();
            return;
        }
        if self.screen.issue == Issue::InputLimit {
            if key != Key::Erase {
                return;
            }
            self.screen.issue = Issue::None;
        } else if self.screen.issue != Issue::None {
            if !matches!(key, Key::Digit(_) | Key::Point | Key::Negate | Key::Erase) {
                return;
            }
            *self = Self::default();
        }
        if let Err(issue) = self.apply(key) {
            if issue == Issue::InputLimit {
                self.screen.issue = issue;
            } else {
                *self = Self {
                    screen: View {
                        issue,
                        replace: true,
                        ..View::default()
                    },
                    repeat: None,
                };
            }
        }
    }
    fn apply(&mut self, key: Key) -> Result<(), Issue> {
        let s = &mut self.screen;
        if key != Key::Equals {
            self.repeat = None;
        }
        match key {
            Key::Digit(_) | Key::Point | Key::Negate | Key::Erase => {
                if s.replace && (key != Key::Negate || s.pending.is_some()) {
                    s.value = Decimal::ZERO;
                }
                s.replace = false;
                s.completed = false;
                let v = &mut s.value;
                match key {
                    Key::Digit(n) => {
                        let next = v.magnitude * 10 + u64::from(n);
                        if v.places == FRACTION || next > MAX {
                            return Err(Issue::InputLimit);
                        }
                        v.magnitude = next;
                        v.places += u8::from(v.point);
                    }
                    Key::Point => v.point = true,
                    Key::Negate => v.negative = !v.negative,
                    Key::Erase => {
                        if v.places == 0 && v.point {
                            v.point = false;
                        } else if v.magnitude == 0 && v.places == 0 {
                            v.negative = false;
                        } else {
                            v.magnitude /= 10;
                            v.places = v.places.saturating_sub(1);
                        }
                    }
                    _ => unreachable!(),
                }
            }
            Key::Apply(op) => {
                if !s.replace
                    && let Some(before) = s.pending
                {
                    s.value = calculate(s.left, before, s.value)?;
                }
                s.pending = Some(op);
                s.left = normalized(s.value);
                s.value = s.left;
                s.replace = true;
                s.completed = false;
            }
            Key::Equals => {
                s.value = if let Some(op) = s.pending {
                    let right = if s.replace {
                        s.left
                    } else {
                        normalized(s.value)
                    };
                    self.repeat = Some((op, right));
                    calculate(s.left, op, right)?
                } else if let Some((op, right)) = self.repeat {
                    calculate(s.value, op, right)?
                } else {
                    normalized(s.value)
                };
                s.left = Decimal::ZERO;
                s.pending = None;
                s.completed = true;
                s.replace = true;
            }
            Key::Percent => {
                let (x, p) = parts(s.value);
                s.value = if matches!(s.pending, Some(Op::Add | Op::Subtract)) {
                    let (y, q) = parts(s.left);
                    fraction(x * y, p * q * 100)?
                } else {
                    fraction(x, p * 100)?
                };
                s.completed = s.pending.is_none();
                s.replace = s.completed;
            }
            Key::Clear | Key::Read => unreachable!(),
        }
        Ok(())
    }
}
