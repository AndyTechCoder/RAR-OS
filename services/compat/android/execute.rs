//! Independent dispatch loops for original code units and RAR plans.
//! They share checked objects, integer semantics and the effect boundary.
#![forbid(unsafe_code)]
use super::{
    super::{
        Error, Result, cpu,
        dex::{
            Code, REGISTERS,
            instruction::{self, Args, Op},
            verify,
        },
    },
    Activity,
    bind::{self, Target},
    plan::{Action, Expression, Source},
};
const DEPTH: usize = 16;
type Words = [i32; REGISTERS];

fn register(r: &Words, slot: u8) -> i32 {
    r[slot as usize]
}
fn read(words: &Words, x: Source) -> i32 {
    match x {
        Source::Slot(r) => register(words, r),
        Source::Literal(n) => n,
    }
}

impl Activity<'_> {
    pub(super) fn ensure(&self, value: i32, ty: u16) -> Result<()> {
        if value == 0 || verify::assignable(&self.app.dex, self.heap.ty(value)?, ty)? {
            Ok(())
        } else {
            Err(Error::Execute)
        }
    }
    fn read_field(&self, owner: i32, index: u16) -> Result<i32> {
        if owner != self.screen.main {
            return Err(Error::Execute);
        }
        self.screen
            .fields
            .get(index as usize)
            .copied()
            .ok_or(Error::InvalidCode)
    }
    fn store(&mut self, owner: i32, index: u16, value: i32) -> Result<()> {
        if owner != self.screen.main {
            return Err(Error::Execute);
        }
        let declaration = self.app.dex.field(index)?;
        if self.app.dex.ty(declaration.kind)?.starts_with(['L', '[']) {
            self.ensure(value, declaration.kind)?;
        }
        self.screen.fields[index as usize] = value;
        Ok(())
    }
    pub(super) fn string(&mut self, value: super::super::Text<384>, literal: bool) -> Result<i32> {
        let ty = self
            .app
            .dex
            .find_type(super::api::STRING)
            .ok_or(Error::InvalidCode)?;
        self.heap.string(ty, value, literal)
    }
    fn filled(&mut self, ty: u16, args: Args, frame: &Words) -> Result<i32> {
        let mut values = [0; super::super::dex::ARRAY_LIMIT];
        let list = args.slice();
        let dst = values.get_mut(..list.len()).ok_or(Error::InvalidCode)?;
        for (value, &reg) in dst.iter_mut().zip(list) {
            *value = register(frame, reg);
        }
        self.heap
            .new_array(&self.app.dex, ty, dst.len() as i32, Some(dst))
    }
    fn native_leaf(&mut self, id: u16, args: &[i32]) -> Result<i32> {
        if !self.library_loaded {
            return Err(Error::Execute);
        }
        let image = self.app.library.as_ref().ok_or(Error::Execute)?;
        let name = bind::symbol(&self.app.dex, id, image)?;
        let mut remaining = self.left.min(self.fuel);
        let before = remaining;
        let needed = image.mapped_bytes() + cpu::memory::STACK_BYTES;
        self.reserve_native(needed)?;
        let result = cpu::numeric_leaf(
            image,
            name.as_str(),
            args.try_into().map_err(|_| Error::Execute)?,
            self.native.get_mut(..needed).ok_or(Error::Memory)?,
            &mut remaining,
        );
        self.native_cost += before - remaining;
        self.charge(before - remaining)?;
        result
    }
    #[inline(never)]
    fn send(&mut self, target: Target, args: Args, frame: &Words, depth: usize) -> Result<i32> {
        let mut params = [0; 5];
        let params = &mut params[..args.slice().len()];
        for (arg, &id) in params.iter_mut().zip(args.slice()) {
            *arg = register(frame, id);
        }
        match target {
            Target::Method(mid) => self.invoke(mid, params, depth + 1),
            Target::Native(mid) => self.native_leaf(mid, params),
            Target::Service(cmd) => {
                if self.event_services >= 256 || self.services >= 65536 {
                    return Err(Error::Budget);
                }
                self.event_services += 1;
                self.services += 1;
                self.service(cmd, params)
            }
        }
    }
    #[inline(never)]
    pub(super) fn invoke(&mut self, id: u16, args: &[i32], depth: usize) -> Result<i32> {
        if depth >= DEPTH {
            return Err(Error::Budget);
        }
        self.frames = self.frames.max(depth + 1);
        let record = self.app.dex.method(id)?;
        let code = record.code.ok_or(Error::InvalidCode)?;
        if record.owner != self.screen.link.class
            || code.ins as usize != args.len()
            || !record.is_static() && args.first() != Some(&self.screen.main)
        {
            return Err(Error::Execute);
        }
        let mut words = [0; REGISTERS];
        words[usize::from(code.registers - code.ins)..code.registers as usize]
            .copy_from_slice(args);
        if self.route().original() {
            self.original(code, words, depth)
        } else {
            self.adapted(self.plan.entry(id)?, words, depth)
        }
    }

    #[inline(never)]
    fn original(&mut self, code: Code<'_>, mut r: Words, depth: usize) -> Result<i32> {
        let mut pc = 0;
        loop {
            let step = instruction::decode(code, pc)?;
            self.charge(1)?;
            pc = step.next;
            match step.op {
                Op::Nop => (),
                Op::Move { to, from, .. } => r[to as usize] = register(&r, from),
                Op::Value(to, x) => r[to as usize] = x,
                Op::Class(to, ty) => r[to as usize] = self.class_literal(ty)?,
                Op::New(to, t) => {
                    r[to as usize] = self.heap.alloc(t, super::heap::Body::Pending)?
                }
                Op::String(to, s) => r[to as usize] = self.string(self.app.dex.string(s)?, true)?,
                Op::Length(to, from) => {
                    r[to as usize] = self.heap.array(register(&r, from), None)?.len() as i32;
                }
                Op::Array { to, length, ty } => {
                    r[to as usize] =
                        self.heap
                            .new_array(&self.app.dex, ty, register(&r, length), None)?;
                }
                Op::Element {
                    put,
                    object,
                    value,
                    array,
                    index,
                } => {
                    let (a, i) = (register(&r, array), register(&r, index));
                    if put {
                        self.heap.store_element(a, i, object, register(&r, value))?;
                    } else {
                        r[value as usize] = self.heap.load_element(a, i, object)?;
                    }
                }
                Op::Field {
                    put,
                    value,
                    owner,
                    index,
                    ..
                } => {
                    let obj = register(&r, owner);
                    if put {
                        self.store(obj, index, register(&r, value))?;
                    } else {
                        r[value as usize] = self.read_field(obj, index)?;
                    }
                }
                Op::Cast(reg, ty) => self.ensure(register(&r, reg), ty)?,
                Op::Jump(dest) => pc = dest,
                Op::If(cond, lhs, rhs, target) => {
                    if cond.test(register(&r, lhs), rhs.map_or(0, |id| register(&r, id))) {
                        pc = target;
                    }
                }
                Op::Neg {
                    to,
                    from,
                    complement,
                } => {
                    let x = register(&r, from);
                    r[to as usize] = if complement { !x } else { x.wrapping_neg() };
                }
                Op::FloatInt(to, from) => {
                    r[to as usize] = super::numeric::to_int(register(&r, from))
                }
                Op::Calc(op, to, a, b) => {
                    r[to as usize] = op.apply(register(&r, a), register(&r, b))?
                }
                Op::Literal(op, to, a, n) => r[to as usize] = op.apply(register(&r, a), n)?,
                Op::Call(..) | Op::Filled(..) => {
                    // Reserve the immediate result consumer before any
                    // effect, just as the fused plan does.
                    let next = instruction::decode(code, pc)?;
                    let recipient = if let Op::Result { to, .. } = next.op {
                        self.charge(1)?;
                        pc = next.next;
                        Some(to)
                    } else {
                        None
                    };
                    let result = match step.op {
                        Op::Call(kind, mid, args) => {
                            self.send(self.app.links.resolve(mid, kind)?, args, &r, depth)?
                        }
                        Op::Filled(ty, args) => self.filled(ty, args, &r)?,
                        _ => return Err(Error::InvalidCode),
                    };
                    if let Some(dst) = recipient {
                        r[dst as usize] = result;
                    }
                }
                Op::Result { .. } => return Err(Error::InvalidCode),
                Op::Return(slot) => return Ok(slot.map_or(0, |(i, _)| register(&r, i))),
            }
        }
    }
    #[inline(never)]
    fn adapted(&mut self, mut pc: u16, mut r: Words, depth: usize) -> Result<i32> {
        loop {
            let step = self.plan.at(pc)?;
            self.charge(step.work.into())?;
            pc += 1;
            match step.action {
                Action::Pass => (),
                Action::Assign(dst, expr) => {
                    r[dst as usize] = match expr {
                        Expression::Read(value) => read(&r, value),
                        Expression::String(id) => self.string(self.app.dex.string(id)?, true)?,
                        Expression::Class(ty) => self.class_literal(ty)?,
                        Expression::Allocate(ty) => {
                            self.heap.alloc(ty, super::heap::Body::Pending)?
                        }
                        Expression::Length(from) => {
                            self.heap.array(register(&r, from), None)?.len() as i32
                        }
                        Expression::Array(ty, n) => {
                            self.heap
                                .new_array(&self.app.dex, ty, register(&r, n), None)?
                        }
                        Expression::Element(a, i, strings) => {
                            self.heap
                                .load_element(register(&r, a), register(&r, i), strings)?
                        }
                        Expression::ReadField(obj, i) => self.read_field(register(&r, obj), i)?,
                        Expression::FloatInt(a) => super::numeric::to_int(register(&r, a)),
                        Expression::Negate(a) => register(&r, a).wrapping_neg(),
                        Expression::Not(a) => !register(&r, a),
                        Expression::Int(op, a, b) => op.apply(register(&r, a), read(&r, b))?,
                    };
                }
                Action::SetElement(a, i, strings, src) => {
                    self.heap.store_element(
                        register(&r, a),
                        register(&r, i),
                        strings,
                        register(&r, src),
                    )?;
                }
                Action::Filled { ty, args, result } => {
                    let value = self.filled(ty, args, &r)?;
                    if let Some(to) = result {
                        r[to as usize] = value;
                    }
                }
                Action::Store(owner, i, src) => {
                    self.store(register(&r, owner), i, register(&r, src))?
                }
                Action::Cast(slot, ty) => self.ensure(register(&r, slot), ty)?,
                Action::Send {
                    target,
                    args,
                    result,
                } => {
                    let value = self.send(target, args, &r, depth)?;
                    if let Some(to) = result {
                        r[to as usize] = value;
                    }
                }
                Action::Goto(label) => pc = label,
                Action::Test(cond, lhs, rhs, label) => {
                    if cond.test(register(&r, lhs), read(&r, rhs)) {
                        pc = label;
                    }
                }
                Action::Finish(slot) => return Ok(slot.map_or(0, |id| register(&r, id))),
            }
        }
    }
}
