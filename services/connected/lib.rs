//! Experimental connected profile. No ambient network or account authority.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#[path="../../core/crypto/chacha20poly1305.rs"] pub mod aead;
#[path="../../core/crypto/sha256.rs"] pub mod sha256;
pub mod agreement;
pub mod keys;

#[cfg(test)]
fn hex<const N:usize>(s:&str)->[u8;N]{
    assert_eq!(s.len(),2*N);
    core::array::from_fn(|i|u8::from_str_radix(&s[2*i..2*i+2],16).unwrap())
}

pub mod tls;
pub mod wire;
pub mod tcp;
pub mod dhcp;
pub mod dns;
#[path="../../sdk/connected/mobile.rs"] pub mod mobile;
pub mod identity;
pub mod broker;

pub mod stream;
pub mod link;
pub mod transfer;
#[cfg(test)] #[path="../../tests/connected/pair.rs"] mod pair;
mod offer;
pub mod paired;
