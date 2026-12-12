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
// CI runs these standalone fixture suites in full before building the
// cross-service harness. Avoid embedding the entire signed negative
// corpus twice. This switch never gates implementation or portal tests.
#[cfg(all(test, not(rar_composition)))]
#[path = "../../tests/compat/compression.rs"]
mod compression;
pub mod cpu;
pub mod dex;
pub mod dex_hash;
#[cfg(all(test, not(rar_composition)))]
#[path = "../../tests/compat/identity.rs"]
mod identity;
pub mod inflate;
pub mod manifest;
#[cfg(all(test, not(rar_composition)))]
#[path = "../../tests/compat/resources.rs"]
mod resource_tests;
pub mod resources;

pub mod linux;
#[cfg(all(test, not(rar_composition)))]
#[path = "../../tests/compat/process.rs"]
mod process;

#[path = "../../sdk/compat/bridge.rs"]
pub mod bridge;
pub mod session;
#[path = "../../sdk/compat/storage.rs"]
pub mod storage;

#[cfg(all(test, not(rar_composition)))]
#[path = "../../tests/compat/host.rs"]
mod host;

#[path = "../../sdk/compat/view.rs"]
pub mod view;

#[cfg(all(test, not(rar_composition)))]
#[path = "../../tests/compat/activities.rs"]
mod activities;
pub mod android;
#[cfg(all(test, not(rar_composition)))]
#[path = "../../tests/compat/navigation.rs"]
mod navigation;

#[path = "../../sdk/compat/protocol.rs"]
pub mod protocol;

#[cfg(all(test, not(rar_composition)))]
#[path = "../../tests/compat/protocol.rs"]
mod protocol_tests;
