//! Link a closed class hierarchy and every call before route selection.
//! Dispatch never treats an application-provided name as a platform method.
#![forbid(unsafe_code)]
use super::{
    super::{
        Error, Result, Text,
        bridge::Unsupported,
        cpu::elf::Image,
        dex::{
            self, File, METHODS,
            instruction::{self, Kind, Op},
        },
        manifest::Manifest,
    },
    api::{self, Api, Life},
};
use core::fmt::Write;

fn check(ok: bool) -> Result<()> {
    if ok { Ok(()) } else { Err(Error::InvalidCode) }
}

#[derive(Clone, Copy, Eq, PartialEq, Debug)]
pub enum Target {
    Method(u16),
    Native(u16),
    Service(Api),
}

#[derive(Clone, Copy)]
struct Link {
    kind: Kind,
    target: Target,
}

#[derive(Clone, Copy)]
pub struct Component {
    pub class: u16,
    pub init: u16,
    pub click: Option<u16>,
    events: [Option<u16>; Life::ALL.len()],
}
impl Component {
    pub fn event(&self, life: Life) -> Option<u16> {
        self.events[life as usize]
    }
    fn declare(d: &File<'_>, descriptor: &str) -> Result<Self> {
        let kind = d.find_type(descriptor).ok_or(Error::InvalidCode)?;
        let class = d
            .classes()
            .iter()
            .find(|c| c.kind == kind)
            .ok_or(Error::InvalidCode)?;
        check(class.public() && d.ty(class.parent)? == api::ACT)?;
        let listens = match class.interfaces() {
            [] => false,
            [i] if d.ty(*i)? == api::CLICK => true,
            _ => return Err(Error::InvalidCode),
        };
        let init = d
            .find_method(kind, "<init>", "()V")
            .ok_or(Error::InvalidCode)?;
        check(d.method(init)?.public())?;
        let click = d.find_method(kind, "onClick", "(Landroid/view/View;)V");
        check(listens == click.is_some())?;
        Ok(Self {
            class: kind,
            init,
            click,
            events: [None; Life::ALL.len()],
        })
    }
}

pub struct Bindings {
    pub home: Component,
    pub detail: Option<Component>,
    calls: [Option<Link>; METHODS],
    pub unsupported: Option<Unsupported>,
}
impl Bindings {
    pub(super) fn requires_table(&self) -> bool {
        self.calls.iter().flatten().any(|link| {
            matches!(
                link.target,
                Target::Service(Api::Inflate | Api::ResourceText | Api::ResourceString)
            )
        })
    }
    fn component(&mut self, owner: u16) -> Result<&mut Component> {
        if owner == self.home.class {
            Ok(&mut self.home)
        } else {
            self.detail
                .as_mut()
                .filter(|c| c.class == owner)
                .ok_or(Error::InvalidCode)
        }
    }
    pub fn resolve(&self, id: u16, kind: Kind) -> Result<Target> {
        let link = self
            .calls
            .get(id as usize)
            .and_then(|v| *v)
            .ok_or(Error::InvalidCode)?;
        check(link.kind == kind)?;
        Ok(link.target)
    }
    pub fn verify(d: &File<'_>, manifest: &Manifest, library: Option<&Image<'_>>) -> Result<Self> {
        let home = Component::declare(d, manifest.descriptor.as_str())?;
        let detail = manifest
            .detail
            .as_ref()
            .map(|s| Component::declare(d, s.as_str()))
            .transpose()?;
        check(
            d.classes().len() == 1 + usize::from(detail.is_some())
                && detail.is_none_or(|c| c.class != home.class),
        )?;
        for id in 0..d.type_count() as u16 {
            if id != home.class && !detail.is_some_and(|c| c.class == id) && !api::known(d.ty(id)?)
            {
                return Err(Error::Unsupported);
            }
        }
        let mut table = Self {
            home,
            detail,
            calls: [None; METHODS],
            unsupported: None,
        };
        let mut libraries = 0;
        let mut natives = 0;
        for (idx, m) in d.methods().iter().enumerate() {
            let id = idx as u16;
            let name = d.name(id)?;
            let sig = d.signature(id)?;
            let link = if !m.defined() {
                let command = Api::resolve(d, id)?;
                libraries += usize::from(command == Api::Library);
                Link {
                    kind: command.kind(),
                    target: Target::Service(command),
                }
            } else {
                let component = table.component(m.owner)?;
                if m.native() {
                    check(m.is_static() && m.private() && sig.as_str() == "(II)I")?;
                    let image = library.ok_or(Error::Unsupported)?;
                    symbol(d, id, image)?;
                    natives += 1;
                    Link {
                        kind: Kind::Static,
                        target: Target::Native(id),
                    }
                } else {
                    let body = m.code.ok_or(Error::InvalidCode)?;
                    if body.ins > 5 {
                        return Err(Error::Unsupported);
                    }
                    if id == component.init {
                        check(m.direct() && !m.is_static())?;
                    } else if Some(id) == component.click {
                        check(m.public() && !m.direct())?;
                    } else if let Some(event) = Life::resolve(name, sig.as_str()) {
                        check(!m.direct() && (m.protected() || m.public()))?;
                        if event == Life::Back {
                            // The private detail uses the standard Back
                            // action. Only the launcher may intercept it.
                            check(m.public() && m.owner == home.class)?;
                        }
                        if event == Life::Permissions {
                            check(m.public() && m.owner == home.class && detail.is_none())?;
                        }
                        if event == Life::Result {
                            check(m.owner == home.class && detail.is_some())?;
                        }
                        check(component.events[event as usize].replace(id).is_none())?;
                    } else {
                        check(!matches!(
                            name,
                            "requestPermissions"
                                | "onRequestPermissionsResult"
                                | "checkSelfPermission"
                        ))?;
                        // No arbitrary overrides of the framework, including
                        // final classes and methods. Allow only private helpers.
                        if !m.private() || name == "<init>" {
                            return Err(Error::Unsupported);
                        }
                        if matches!(d.ty(d.result(id)?)?, "B" | "C" | "S" | "Z") {
                            return Err(Error::Unsupported);
                        }
                        for &ty in d.params(id)? {
                            if matches!(d.ty(ty)?, "B" | "C" | "S" | "Z") {
                                return Err(Error::Unsupported);
                            }
                        }
                    }
                    let kind = if m.is_static() {
                        Kind::Static
                    } else if m.direct() {
                        Kind::Direct
                    } else {
                        Kind::Virtual
                    };
                    Link {
                        kind,
                        target: Target::Method(id),
                    }
                }
            };
            table.calls[idx] = Some(link);
        }
        check(table.home.event(Life::Create).is_some())?;
        if let Some(child) = table.detail {
            check(child.event(Life::Create).is_some() && table.home.event(Life::Result).is_some())?;
        }
        check(if library.is_some() {
            libraries == 1 && natives > 0
        } else {
            libraries == 0 && natives == 0
        })?;
        let requests = table.home.event(Life::Permissions).is_some();
        if requests {
            check(home.click.is_some() && manifest.request.allows(super::super::Rights::COARSE))?;
        }
        dex::verify::check_all(d)?;
        for (id, m) in d.methods().iter().enumerate() {
            let Some(code) = m.code else {
                continue;
            };
            let id = id as u16;
            let mut pc = 0;
            let component = *table.component(m.owner)?;
            let event = Life::ALL
                .into_iter()
                .find(|&x| component.event(x) == Some(id));
            let is_caller = m.owner == home.class;
            let mut calls_super = false;
            while (pc as usize) < code.units() {
                let step = instruction::decode(code, pc)?;
                match step.op {
                    Op::Class(_, ty) => {
                        check(is_caller && detail.is_some_and(|c| c.class == ty))?;
                    }
                    Op::New(_, ty) => {
                        let name = d.ty(ty)?;
                        if !api::allocatable(name) {
                            return Err(Error::Unsupported);
                        }
                        if name == api::METER {
                            table.unsupported = Some(Unsupported::ProgressIndicator);
                        }
                    }
                    Op::Call(kind, mid, _) => {
                        let target = table.resolve(mid, kind)?;
                        match target {
                            // A result timeline and a plain text send
                            // cannot share a v0 response. Refuse linkage
                            // before opening a lease on either engine.
                            Target::Service(Api::Request) => check(requests)?,
                            Target::Service(Api::Send) if detail.is_some() || requests => {
                                return Err(Error::Unsupported);
                            }
                            Target::Service(Api::Base) => check(id == component.init)?,
                            Target::Service(Api::Open | Api::LocalIntent) => {
                                check(is_caller && detail.is_some())?
                            }
                            Target::Service(Api::GetIntent | Api::SetResult) => check(!is_caller)?,
                            Target::Service(Api::GetExtra) => check(detail.is_some())?,
                            Target::Service(Api::Life(which)) => {
                                check(
                                    event == Some(which)
                                        && !calls_super
                                        && (pc == 0
                                            || matches!(which, Life::Back | Life::Permissions)),
                                )?;
                                calls_super = true;
                            }
                            Target::Service(Api::Listener) => check(component.click.is_some())?,
                            Target::Method(callee) => {
                                check(
                                    d.method(callee)?.owner == component.class
                                        && callee != component.init
                                        && Some(callee) != component.click
                                        && !component.events.contains(&Some(callee)),
                                )?;
                            }
                            _ => (),
                        }
                    }
                    _ => (),
                }
                pc = step.next;
            }
            check(event.is_none_or(|which| {
                matches!(which, Life::Back | Life::Permissions) || calls_super
            }))?;
        }
        Ok(table)
    }
}

fn escaped(out: &mut Text<512>, s: &str) -> Result<()> {
    for unit in s.encode_utf16() {
        match unit {
            47 => out.push("_")?,
            95 => out.push("_1")?,
            59 => out.push("_2")?,
            91 => out.push("_3")?,
            48..=57 | 65..=90 | 97..=122 => out
                .write_char(char::from(unit as u8))
                .map_err(|_| Error::Bounds)?,
            _ => write!(out, "_0{unit:04x}").map_err(|_| Error::Bounds)?,
        }
    }
    Ok(())
}

pub fn symbol(d: &File<'_>, id: u16, image: &Image<'_>) -> Result<Text<512>> {
    let method = d.method(id)?;
    let owner = d.ty(method.owner)?;
    let raw = owner
        .strip_prefix('L')
        .and_then(|s| s.strip_suffix(';'))
        .ok_or(Error::Format)?;
    let name = d.name(id)?;
    let mut symbol = Text::new("Java_")?;
    escaped(&mut symbol, raw)?;
    symbol.push("_")?;
    escaped(&mut symbol, name)?;
    let overloaded = d.methods().iter().enumerate().any(|(i, m)| {
        i != id as usize
            && m.native()
            && method.owner == m.owner
            && d.name(i as u16).is_ok_and(|n| n == name)
    });
    if !overloaded && image.export(symbol.as_str()).is_ok() {
        return Ok(symbol);
    }
    symbol.push("__")?;
    for &param in d.params(id)? {
        escaped(&mut symbol, d.ty(param)?)?;
    }
    image.export(symbol.as_str())?;
    Ok(symbol)
}
