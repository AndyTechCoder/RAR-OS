//! Exercise the existing RAR PIO driver against the M7 frame bound.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
pub mod network{
    pub const MIN_FRAME:usize=60;
    pub const MAX_FRAME:usize=1514;
}
#[path="../../services/expansion/ne2k.rs"]
pub mod device;
