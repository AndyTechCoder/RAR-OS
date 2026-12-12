//! Neutral messages between the trusted shell and the removable worker.
//! A release description never conveys authority by itself.
#![forbid(unsafe_code)]
use super::{
    storage::Files,
    types::{Cpu, Digest, Error, Origin, Result, Rights, Text},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Preference {
    Automatic,
    Direct,
    RequireAdaptation,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Unsupported {
    DeviceControl,
    ProgressIndicator,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Route {
    Native,
    Adapted,
    Direct,
    Fallback(Unsupported),
}
impl Route {
    pub fn original(self) -> bool {
        matches!(self, Self::Direct | Self::Fallback(_))
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Release {
    pub origin: Origin,
    pub issuer: Digest,
    pub name: Text<160>,
    pub version: u32,
    pub source: Digest,
    pub request: Rights,
    pub cpu: Cpu,
}

impl Release {
    pub fn validate(&self) -> Result<()> {
        if self.origin == Origin::Native
            || self.version == 0
            || self.issuer == [0; 32]
            || self.source == [0; 32]
            || !self.request.allows(Rights::VIEW)
            || self.name.as_str().split('.').any(|part| {
                part.is_empty()
                    || !part.as_bytes()[0].is_ascii_alphabetic()
                    || !part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            })
        {
            return Err(Error::Format);
        }
        Ok(())
    }
}

/// Invocation IDs are per-boot counters supplied by the trusted shell.
/// The service never receives a mobile ticket or a persistent account key.
pub struct Opening {
    pub invocation: u64,
    pub ceiling: Rights,
    pub revision: u64,
    pub files: Files,
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub struct Fix {
    pub lat_e7: i32,
    pub lon_e7: i32,
    pub accuracy_m: u32,
    pub measured: u64,
}

pub trait Bridge {
    fn open(&mut self, release: &Release, route: Route) -> Result<Opening>;
    fn check(&mut self, invocation: u64, requested: Rights) -> Result<()>;
    fn commit(&mut self, invocation: u64, revision: u64, files: &Files) -> Result<u64>;
    fn position(&mut self, invocation: u64, precise: bool) -> Result<Fix>;
    fn notify(&mut self, invocation: u64, id: u32, title: &str, body: &str) -> Result<()>;
    fn close(&mut self, invocation: u64);
}
