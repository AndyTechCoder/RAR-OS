//! Checked execution of independently signed ELF applications.
#![forbid(unsafe_code)]
pub mod abi;

pub mod io;
mod run;

use super::{
    Error, Origin, Result, Text,
    archive::Statement,
    bridge::{Bridge, Preference, Release, Route, Unsupported},
    cpu::{
        Registers,
        elf::{Format, Image},
        lower::Plan,
        memory::Space,
    },
    digest,
    session::{self, Session},
    signature::Publisher,
};
use abi::Operation;
pub use run::{Costs, Limits, Process, Status};

pub struct Program<'a> {
    image: Image<'a>,
    sidecar: &'a [u8],
    release: Release,
    plan: Plan<Operation>,
}
impl<'a> Program<'a> {
    pub fn admit(elf: &'a [u8], signature: &'a [u8], publisher: &Publisher<'_>) -> Result<Self> {
        let signed = Statement::verify(elf, signature, publisher)?;
        let release = Release {
            issuer: signed.signer(),
            name: Text::new(signed.name())?,
            origin: Origin::Linux,
            source: digest(&[elf]),
            cpu: signed.cpu(),
            version: signed.generation(),
            request: signed.rights(),
        };
        release.validate()?;
        let image = Image::parse(elf, release.cpu, Format::Static)?;
        let plan = Plan::compile(&image)?;
        Ok(Self {
            image,
            sidecar: signature,
            release,
            plan,
        })
    }
    pub fn release(&self) -> Release {
        self.release
    }
    pub fn original(&self) -> &[u8] {
        self.image.original()
    }
    pub fn sidecar(&self) -> &[u8] {
        self.sidecar
    }
    pub fn operations(&self) -> usize {
        self.plan.operations()
    }
    pub fn route(&self, pref: Preference) -> Result<Route> {
        let unsupported = (!self.plan.adaptable()).then_some(Unsupported::DeviceControl);
        session::choose(false, true, pref, unsupported)
    }
    pub fn start<'b>(
        &'b self,
        pref: Preference,
        bridge: &'b mut dyn Bridge,
        data: &'b mut [u8],
        child: Option<&'b mut [u8]>,
        limits: Limits,
    ) -> Result<Process<'b>> {
        run::Process::start(self, pref, bridge, data, child, limits)
    }
    fn step(
        &self,
        direct: bool,
        reg: &mut Registers,
        space: &mut Space<'_>,
        fuel: &mut u64,
    ) -> Result<Option<(Operation, [u64; 6])>> {
        if !direct {
            return self.plan.step(reg, space, fuel);
        }
        self.plan.original(reg, space, fuel)
    }
}
