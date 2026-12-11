//! Shared no_std workspace services for the adaptive profile.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#[path="../../core/crypto/chacha20poly1305.rs"] pub mod aead;
#[path="../../core/crypto/sha256.rs"] pub mod sha256;
pub mod tree;
pub mod volume;
