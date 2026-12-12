//! Shared no_std workspace services for the adaptive profile.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#[path="../../core/crypto/chacha20poly1305.rs"] pub mod aead;
#[path="../../core/crypto/sha256.rs"] pub mod sha256;
pub mod tree;
pub mod volume;
#[cfg(any(test,rar_interrupted))] #[path="../../tests/adaptive/interruption.rs"] pub mod interruption;
pub mod save_gate;
#[cfg(any(test,rar_compat))] pub mod partition;
#[path="../../core/adaptive/display.rs"] pub mod display;
pub mod editor;
pub mod terminal;
#[path="../../sdk/adaptive/ui.rs"] pub mod ui;
#[cfg(rar_pad)] #[path="../../sdk/adaptive/client.rs"] pub mod client;
#[cfg(rar_pad)] #[path="../../sdk/adaptive/calculator.rs"] pub mod calculator_api;
#[cfg(rar_pad)] pub mod calc;
#[cfg(rar_pad)] pub mod keypad;
#[cfg(all(test,rar_pad))] #[path="../../apps/adaptive/calculator.rs"] pub mod calculator;
#[cfg(all(test,rar_pad))] #[path="../../tests/adaptive/pad.rs"] pub mod pad;
pub mod workspace;
pub mod connector;
pub mod font;
pub mod paint;
pub mod scanout;
pub mod share;
pub mod nearby;
pub mod theme;
pub mod art;
pub mod keyboard;
pub mod layout;
pub mod render;
mod gesture;
pub mod input;
#[cfg(test)] #[path="../../tests/adaptive/session.rs"] mod session;
#[cfg(test)] #[path="../../tests/adaptive/gestures.rs"] mod gestures;
#[cfg(test)] #[path="../../tests/adaptive/sharing.rs"] mod sharing;
