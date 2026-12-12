//! Fixed-point data-flow checks. Each reachable instruction sees a single
//! merged input type environment, including loop backedges. A result can
//! only flow to the instruction immediately following an invoke or a filled array.
#![forbid(unsafe_code)]
use super::{
    Code, Error, File, REGISTERS, Result, UNITS,
    instruction::{self, Args, Condition, Kind, Op},
};

fn check(test: bool) -> Result<()> {
    if test {
        Ok(())
    } else {
        Err(Error::InvalidCode)
    }
}

pub fn assignable(file: &File<'_>, from: u16, to: u16) -> Result<bool> {
    let expected = file.ty(to)?;
    let mut actual = from;
    for _ in 0..=super::CLASSES {
        let src = file.ty(actual)?;
        if actual == to {
            return Ok(true);
        }
        if expected == "Ljava/lang/Object;" && matches!(src.as_bytes()[0], b'L' | b'[') {
            return Ok(true);
        }
        if let Some(class) = file.classes().iter().find(|c| c.kind == actual) {
            if class.interfaces().contains(&to) {
                return Ok(true);
            }
            actual = class.parent;
            continue;
        }
        return Ok(match expected {
            "Landroid/content/Context;" => src == "Landroid/app/Activity;",
            "Landroid/view/View;" => matches!(
                src,
                "Landroid/widget/LinearLayout;"
                    | "Landroid/widget/TextView;"
                    | "Landroid/widget/Button;"
                    | "Landroid/widget/ProgressBar;"
                    | "Landroid/widget/EditText;"
            ),
            "Landroid/widget/TextView;" => {
                matches!(src, "Landroid/widget/Button;" | "Landroid/widget/EditText;")
            }
            "Ljava/lang/CharSequence;" => {
                matches!(src, "Ljava/lang/String;" | "Landroid/text/Editable;")
            }
            _ => false,
        });
    }
    Err(Error::InvalidCode)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Slot {
    Dead,
    Zero,
    Constant,
    Int,
    Float,
    Ref(u16),
    This(u16),
    Fresh(u16, u16),
}
impl Slot {
    fn integer(self) -> bool {
        matches!(self, Self::Zero | Self::Int | Self::Constant)
    }
    fn reference(self) -> bool {
        matches!(self, Self::Ref(_) | Self::This(_) | Self::Zero)
    }
    fn word(self) -> bool {
        self.integer() || self == Self::Float
    }
    fn typed(f: &File<'_>, ty: u16) -> Result<Self> {
        match f.ty(ty)? {
            "I" | "B" | "C" | "Z" | "S" => Ok(Self::Int),
            "F" => Ok(Self::Float),
            "J" | "D" => Err(Error::Unsupported),
            "V" => Err(Error::InvalidCode),
            _ => Ok(Self::Ref(ty)),
        }
    }
    fn component(self, f: &File<'_>) -> Result<Self> {
        let Self::Ref(ty) = self else {
            return Err(Error::InvalidCode);
        };
        match f.ty(ty)? {
            super::STRINGS_TYPE => Ok(Self::Ref(
                f.find_type("Ljava/lang/String;")
                    .ok_or(Error::InvalidCode)?,
            )),
            super::INTS_TYPE => Ok(Self::Int),
            _ => Err(Error::InvalidCode),
        }
    }
    fn accepts(self, file: &File<'_>, source: Self) -> Result<()> {
        check(match self {
            Self::Int => source.integer(),
            Self::Float => matches!(source, Self::Constant | Self::Zero | Self::Float),
            Self::Ref(ty) => match source {
                Self::Zero => true,
                Self::Ref(from) | Self::This(from) => assignable(file, from, ty)?,
                _ => false,
            },
            _ => false,
        })
    }
    fn merge(self, rhs: Self) -> Self {
        if self == rhs {
            return self;
        }
        match (self, rhs) {
            (Self::Zero, a) | (a, Self::Zero) if a.reference() || a.word() => match a {
                Self::This(ty) => Self::Ref(ty),
                other => other,
            },
            (Self::This(x), Self::Ref(y)) | (Self::Ref(x), Self::This(y)) if x == y => Self::Ref(x),
            (Self::Constant, Self::Float) | (Self::Float, Self::Constant) => Self::Float,
            (a, b) if a.integer() && b.integer() => Self::Int,
            _ => Self::Dead,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct State {
    regs: [Slot; REGISTERS],
    pending: Slot,
    constructed: bool,
}
impl State {
    const NEW: Self = Self {
        regs: [Slot::Dead; REGISTERS],
        pending: Slot::Dead,
        constructed: true,
    };
    fn get(&self, id: u8) -> Slot {
        self.regs[id as usize]
    }
    fn set(&mut self, id: u8, t: Slot) {
        self.regs[id as usize] = t;
    }
    fn start(file: &File<'_>, id: u16, code: Code<'_>) -> Result<Self> {
        let m = file.method(id)?;
        let mut state = Self::NEW;
        let mut at = usize::from(code.registers - code.ins);
        if !m.is_static() {
            state.constructed = file.name(id)? != "<init>";
            state.regs[at] = if state.constructed {
                Slot::This(m.owner)
            } else {
                Slot::Fresh(m.owner, u16::MAX)
            };
            at += 1;
        }
        for &ty in file.params(id)? {
            state.regs[at] = Slot::typed(file, ty)?;
            at += 1;
        }
        check(at == code.registers as usize)?;
        Ok(state)
    }
    fn merge(&mut self, rhs: Self) -> Result<bool> {
        check(self.constructed == rhs.constructed)?;
        let old = *self;
        for (a, b) in self.regs.iter_mut().zip(rhs.regs) {
            *a = a.merge(b);
        }
        self.pending = self.pending.merge(rhs.pending);
        Ok(*self != old)
    }
    fn call(
        &mut self,
        file: &File<'_>,
        current: u16,
        kind: Kind,
        id: u16,
        args: Args,
    ) -> Result<()> {
        let caller = file.method(current)?;
        let m = file.method(id)?;
        let params = file.params(id)?;
        let has_receiver = kind != Kind::Static;
        let registers = args.slice();
        check(params.len() + usize::from(has_receiver) == registers.len())?;
        let init = file.name(id)? == "<init>";
        if m.defined() {
            check(
                m.is_static() == !has_receiver
                    && (m.direct() == matches!(kind, Kind::Direct | Kind::Static)),
            )?;
            check(kind != Kind::Interface)?;
            if m.access & 2 != 0 {
                check(caller.owner == m.owner)?;
            }
        }
        if init {
            check(kind == Kind::Direct)?;
        }
        for (&ty, &reg) in params
            .iter()
            .zip(registers.iter().skip(usize::from(has_receiver)))
        {
            Slot::typed(file, ty)?.accepts(file, self.get(reg))?;
        }
        if has_receiver {
            let receiver = self.get(registers[0]);
            if init {
                let Slot::Fresh(ty, at) = receiver else {
                    return Err(Error::InvalidCode);
                };
                let new = if at == u16::MAX {
                    check(
                        !self.constructed
                            && caller.owner == ty
                            && file
                                .classes()
                                .iter()
                                .any(|c| c.kind == ty && c.parent == m.owner),
                    )?;
                    self.constructed = true;
                    Slot::This(ty)
                } else {
                    check(ty == m.owner)?;
                    Slot::Ref(ty)
                };
                for slot in &mut self.regs {
                    if *slot == receiver {
                        *slot = new;
                    }
                }
            } else {
                if kind == Kind::Super {
                    check(
                        receiver == Slot::This(caller.owner)
                            && file
                                .classes()
                                .iter()
                                .any(|c| c.kind == caller.owner && c.parent == m.owner),
                    )?;
                }
                Slot::Ref(m.owner).accepts(file, receiver)?;
            }
        }
        let ret = file.result(id)?;
        if file.ty(ret)? != "V" {
            self.pending = Slot::typed(file, ret)?;
        }
        Ok(())
    }

    fn apply(&mut self, f: &File<'_>, method: u16, off: u16, op: Op) -> Result<()> {
        let pending = core::mem::replace(&mut self.pending, Slot::Dead);
        match op {
            Op::Nop | Op::Jump(_) => (),
            Op::Move { to, from, object } => {
                let ty = self.get(from);
                check(if object {
                    ty.reference() || matches!(ty, Slot::Fresh(..))
                } else {
                    ty.word()
                })?;
                self.set(to, ty);
            }
            Op::Value(to, v) => self.set(to, if v == 0 { Slot::Zero } else { Slot::Constant }),
            Op::String(to, id) => {
                let _ = f.string(id)?;
                self.set(
                    to,
                    Slot::Ref(
                        f.find_type("Ljava/lang/String;")
                            .ok_or(Error::InvalidCode)?,
                    ),
                );
            }
            Op::Class(to, ty) => {
                check(f.ty(ty)?.starts_with('L'))?;
                let class = f.find_type("Ljava/lang/Class;").ok_or(Error::InvalidCode)?;
                self.set(to, Slot::Ref(class));
            }
            Op::New(to, ty) => {
                check(f.ty(ty)?.starts_with('L'))?;
                // Within a loop an earlier uninitialized value from this
                // same allocation site can never alias the new allocation.
                for slot in &mut self.regs {
                    if *slot == Slot::Fresh(ty, off) {
                        *slot = Slot::Dead;
                    }
                }
                self.set(to, Slot::Fresh(ty, off));
            }
            Op::Length(to, from) => {
                self.get(from).component(f)?;
                self.set(to, Slot::Int);
            }
            Op::Array { to, length, ty } => {
                check(self.get(length).integer())?;
                let array = Slot::Ref(ty);
                array.component(f)?;
                self.set(to, array);
            }
            Op::Filled(ty, args) => {
                let array = Slot::Ref(ty);
                let element = array.component(f)?;
                for &r in args.slice() {
                    element.accepts(f, self.get(r))?;
                }
                self.pending = array;
            }
            Op::Element {
                put,
                object,
                value,
                array,
                index,
            } => {
                let element = self.get(array).component(f)?;
                check(element.reference() == object && self.get(index).integer())?;
                if put {
                    element.accepts(f, self.get(value))?;
                } else {
                    self.set(value, element);
                }
            }
            Op::Cast(reg, ty) => {
                check(self.get(reg).reference() && f.ty(ty)?.starts_with('L'))?;
                self.set(reg, Slot::Ref(ty));
            }
            Op::Field {
                put,
                object,
                value,
                owner,
                index,
            } => {
                let field = f.field(index)?;
                check(field.owner == f.method(method)?.owner)?;
                Slot::Ref(field.owner).accepts(f, self.get(owner))?;
                let ty = Slot::typed(f, field.kind)?;
                check(ty.reference() == object)?;
                if put {
                    ty.accepts(f, self.get(value))?;
                } else {
                    self.set(value, ty);
                }
            }
            Op::Call(kind, mid, args) => self.call(f, method, kind, mid, args)?,
            Op::Result { to, object } => {
                check(if object {
                    pending.reference()
                } else {
                    pending.word()
                })?;
                self.set(to, pending);
            }
            Op::Return(slot) => {
                check(self.constructed)?;
                let result = f.result(method)?;
                if let Some((r, obj)) = slot {
                    let ty = Slot::typed(f, result)?;
                    check(ty.reference() == obj)?;
                    ty.accepts(f, self.get(r))?;
                } else {
                    check(f.ty(result)? == "V")?;
                }
            }
            Op::If(cond, x, y, _) => {
                let a = self.get(x);
                let b = y.map_or(Slot::Zero, |r| self.get(r));
                check(
                    (a.integer() && b.integer())
                        || (matches!(cond, Condition::Equal | Condition::NotEqual)
                            && a.reference()
                            && b.reference()),
                )?;
            }
            Op::Neg { to, from, .. } | Op::Literal(_, to, from, _) => {
                check(self.get(from).integer())?;
                self.set(to, Slot::Int);
            }
            Op::FloatInt(to, from) => {
                Slot::Float.accepts(f, self.get(from))?;
                self.set(to, Slot::Int);
            }
            Op::Calc(_, to, a, b) => {
                check(self.get(a).integer() && self.get(b).integer())?;
                self.set(to, Slot::Int);
            }
        }
        Ok(())
    }
}

/// Administration is finite even on a verifier input consisting entirely
/// of loops. Each new incoming environment can only lose precision.
#[inline(never)]
fn method(file: &File<'_>, id: u16, code: Code<'_>, remaining: &mut usize) -> Result<()> {
    let mut start = [false; UNITS];
    let mut result = [false; UNITS];
    let mut pc = 0;
    let mut prior_call = false;
    while (pc as usize) < code.units() {
        let step = instruction::decode(code, pc)?;
        start[pc as usize] = true;
        if matches!(step.op, Op::Result { .. }) {
            check(prior_call)?;
            result[pc as usize] = true;
        }
        prior_call = matches!(step.op, Op::Call(..) | Op::Filled(..));
        pc = step.next;
    }
    check(pc as usize == code.units())?;
    let mut states = [State::NEW; UNITS];
    let mut reached = [false; UNITS];
    let mut dirty = [false; UNITS];
    states[0] = State::start(file, id, code)?;
    reached[0] = true;
    dirty[0] = true;
    let mut earliest = 0;
    while earliest < code.units() {
        let at = earliest;
        earliest += 1;
        if !dirty[at] {
            continue;
        }
        dirty[at] = false;
        *remaining = remaining.checked_sub(1).ok_or(Error::Budget)?;
        let step = instruction::decode(code, at as u16)?;
        let mut env = states[at];
        env.apply(file, id, at as u16, step.op)?;
        let mut edge = |dest: u16, branch: bool| -> Result<()> {
            let dest = dest as usize;
            check(dest < code.units() && start[dest] && !(branch && result[dest]))?;
            let changed = if reached[dest] {
                states[dest].merge(env)?
            } else {
                reached[dest] = true;
                states[dest] = env;
                true
            };
            if changed {
                dirty[dest] = true;
                earliest = earliest.min(dest);
            }
            Ok(())
        };
        match step.op {
            Op::Jump(dest) => edge(dest, true)?,
            Op::Return(_) => (),
            Op::If(_, _, _, dest) => {
                edge(dest, true)?;
                edge(step.next, false)?;
            }
            _ => edge(step.next, false)?,
        }
    }
    check(reached == start)
}

pub fn check_all(file: &File<'_>) -> Result<()> {
    let mut remaining = 65536;
    for (id, record) in file.methods().iter().enumerate() {
        if let Some(code) = record.code {
            method(file, id as u16, code, &mut remaining)?;
        }
    }
    Ok(())
}
