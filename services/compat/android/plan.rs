//! Pure lowering from verified DEX instructions to typed RAR operations.
//! Fuse a call's sole result consumer, pre-bind framework dispatch and
//! replace relative code-unit offsets with direct plan indices. The plan
//! carries no live object references, invocation handles or existing grants.
#![forbid(unsafe_code)]
use super::{
    super::{
        Error, Result,
        dex::{
            self,
            instruction::{self, Args, Arithmetic, Condition, Op},
        },
    },
    Program,
    bind::Target,
};

const EMPTY: u16 = u16::MAX;
const LIMIT: usize = 2048;

#[derive(Clone, Copy)]
pub(super) enum Source {
    Slot(u8),
    Literal(i32),
}
#[derive(Clone, Copy)]
pub(super) enum Expression {
    Read(Source),
    String(u16),
    Class(u16),
    Allocate(u16),
    Length(u8),
    Array(u16, u8),
    Element(u8, u8, bool),
    ReadField(u8, u16),
    FloatInt(u8),
    Negate(u8),
    Not(u8),
    Int(Arithmetic, u8, Source),
}
#[derive(Clone, Copy)]
pub(super) enum Action {
    Pass,
    Assign(u8, Expression),
    Store(u8, u16, u8),
    SetElement(u8, u8, bool, u8),
    Filled {
        ty: u16,
        args: Args,
        result: Option<u8>,
    },
    Cast(u8, u16),
    Send {
        target: Target,
        args: Args,
        result: Option<u8>,
    },
    Goto(u16),
    Test(Condition, u8, Source, u16),
    Finish(Option<u8>),
}
#[derive(Clone, Copy)]
pub(super) struct Instruction {
    pub work: u8,
    pub action: Action,
}
pub struct Plan {
    steps: [Instruction; LIMIT],
    entry: [u16; dex::METHODS],
    len: usize,
}

impl Plan {
    pub const EMPTY: Self = Self {
        steps: [Instruction {
            work: 0,
            action: Action::Pass,
        }; LIMIT],
        entry: [EMPTY; dex::METHODS],
        len: 0,
    };
    pub fn operations(&self) -> usize {
        self.len
    }
    pub(super) fn entry(&self, id: u16) -> Result<u16> {
        self.entry
            .get(id as usize)
            .copied()
            .filter(|&v| v != EMPTY)
            .ok_or(Error::InvalidCode)
    }
    pub(super) fn at(&self, pc: u16) -> Result<Instruction> {
        self.steps[..self.len]
            .get(pc as usize)
            .copied()
            .ok_or(Error::InvalidCode)
    }
    pub fn prepare(&mut self, app: &Program<'_>) -> Result<()> {
        self.len = 0;
        self.entry.fill(EMPTY);
        if app.links.unsupported.is_some() {
            return Err(Error::Unsupported);
        }
        for (id, m) in app.dex.methods().iter().enumerate() {
            if let Some(code) = m.code {
                let start = self.len;
                self.entry[id] = start as u16;
                let mut labels = [EMPTY; dex::UNITS];
                let mut pc = 0;
                while (pc as usize) < code.units() {
                    if self.len == LIMIT {
                        return Err(Error::Budget);
                    }
                    labels[pc as usize] = self.len as u16;
                    let step = instruction::decode(code, pc)?;
                    pc = step.next;
                    let mut work = 1;
                    let action = match step.op {
                        Op::Nop => Action::Pass,
                        Op::Move { to, from, .. } => {
                            Action::Assign(to, Expression::Read(Source::Slot(from)))
                        }
                        Op::Value(to, v) => {
                            Action::Assign(to, Expression::Read(Source::Literal(v)))
                        }
                        Op::String(to, s) => Action::Assign(to, Expression::String(s)),
                        Op::Class(to, ty) => Action::Assign(to, Expression::Class(ty)),
                        Op::New(to, ty) => Action::Assign(to, Expression::Allocate(ty)),
                        Op::Length(to, from) => Action::Assign(to, Expression::Length(from)),
                        Op::Array { to, length, ty } => {
                            Action::Assign(to, Expression::Array(ty, length))
                        }
                        Op::Element {
                            put: true,
                            object,
                            value,
                            array,
                            index,
                        } => Action::SetElement(array, index, object, value),
                        Op::Element {
                            put: false,
                            object,
                            value,
                            array,
                            index,
                        } => Action::Assign(value, Expression::Element(array, index, object)),
                        Op::Cast(r, ty) => Action::Cast(r, ty),
                        Op::Field {
                            put: true,
                            owner,
                            index,
                            value,
                            ..
                        } => Action::Store(owner, index, value),
                        Op::Field {
                            put: false,
                            owner,
                            index,
                            value,
                            ..
                        } => Action::Assign(value, Expression::ReadField(owner, index)),
                        Op::Neg {
                            to,
                            from,
                            complement,
                        } => Action::Assign(
                            to,
                            if complement {
                                Expression::Not(from)
                            } else {
                                Expression::Negate(from)
                            },
                        ),
                        Op::FloatInt(to, from) => Action::Assign(to, Expression::FloatInt(from)),
                        Op::Calc(op, to, a, b) => {
                            Action::Assign(to, Expression::Int(op, a, Source::Slot(b)))
                        }
                        Op::Literal(op, to, a, b) => {
                            Action::Assign(to, Expression::Int(op, a, Source::Literal(b)))
                        }
                        Op::Jump(to) => Action::Goto(to),
                        Op::If(cond, x, y, at) => {
                            Action::Test(cond, x, y.map_or(Source::Literal(0), Source::Slot), at)
                        }
                        Op::Call(..) | Op::Filled(..) => {
                            let next = instruction::decode(code, pc)?;
                            let result = if let Op::Result { to, .. } = next.op {
                                pc = next.next;
                                work += 1;
                                Some(to)
                            } else {
                                None
                            };
                            match step.op {
                                Op::Call(kind, mid, args) => Action::Send {
                                    target: app.links.resolve(mid, kind)?,
                                    args,
                                    result,
                                },
                                Op::Filled(ty, args) => Action::Filled { ty, args, result },
                                _ => return Err(Error::InvalidCode),
                            }
                        }
                        Op::Result { .. } => return Err(Error::InvalidCode),
                        Op::Return(slot) => Action::Finish(slot.map(|(r, _)| r)),
                    };
                    self.steps[self.len] = Instruction { work, action };
                    self.len += 1;
                }
                for step in &mut self.steps[start..self.len] {
                    match &mut step.action {
                        Action::Goto(dst) | Action::Test(_, _, _, dst) => {
                            *dst = labels
                                .get(*dst as usize)
                                .copied()
                                .filter(|&n| n != EMPTY)
                                .ok_or(Error::InvalidCode)?;
                        }
                        _ => (),
                    }
                }
            }
        }
        Ok(())
    }
}
