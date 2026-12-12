//! Removable RAR user service. Only public file and behavior contracts.
//! No host API, allocator, third-party runtime or executable memory.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

#[path = "../../core/crypto/sha256.rs"]
pub mod sha256;
#[path = "../../sdk/compat/types.rs"]
pub mod types;
pub use types::{Cpu, Digest, Error, Origin, Result, Rights, Text};

pub mod read;
pub fn digest(parts: &[&[u8]]) -> Digest {
    let mut hash = sha256::Sha256::new();
    for input in parts {
        hash.update(input).expect("bounded SHA-256");
    }
    hash.finalize()
}

fn require(test: bool) -> Result<()> {
    if test { Ok(()) } else { Err(Error::Format) }
}
fn limit(test: bool) -> Result<()> {
    if test { Ok(()) } else { Err(Error::Budget) }
}
pub mod signature;

#[cfg(test)]
fn bytes(s: &str) -> Vec<u8> {
    let raw = s.trim();
    assert_eq!(raw.len() % 2, 0);
    (0..raw.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&raw[i..i + 2], 16).unwrap())
        .collect()
}
pub mod archive;
#[cfg(test)]
#[path = "../../tests/compat/compression.rs"]
mod compression;
pub mod cpu;
pub mod dex;
pub mod dex_hash;
#[cfg(test)]
#[path = "../../tests/compat/identity.rs"]
mod identity;
pub mod inflate;
pub mod manifest;

pub mod linux;
#[cfg(test)]
#[path = "../../tests/compat/process.rs"]
mod process;

#[path = "../../sdk/compat/bridge.rs"]
pub mod bridge;
pub mod session;
#[path = "../../sdk/compat/storage.rs"]
pub mod storage;

#[cfg(test)]
#[path = "../../tests/compat/host.rs"]
mod host;

#[path = "../../sdk/compat/view.rs"]
pub mod view;

#[cfg(test)]
#[path = "../../tests/compat/activities.rs"]
mod activities;
pub mod android;
#[cfg(test)]
#[path = "../../tests/compat/navigation.rs"]
mod navigation;

#[path = "../../sdk/compat/protocol.rs"]
pub mod protocol;

#[cfg(test)]
#[path = "../../tests/compat/protocol.rs"]
mod protocol_tests;
