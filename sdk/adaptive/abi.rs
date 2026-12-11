//! Private v0 trap numbers shared by the ARM64 and x86-64 development images.
pub const YIELD: u64 = 0;
pub const TICKS: u64 = 1;
pub const SEND: u64 = 2;
pub const RECV: u64 = 3;
pub const INPUT: u64 = 4;
pub const OUTPUT: u64 = 5;
pub const DISPLAY: u64 = 6;
pub const LIVE: u64 = 7;
pub const PREEMPTIONS: u64 = 8;
pub const EXIT: u64 = 9;
pub const DENIED: u64 = u64::MAX;
pub const RETRY: u64 = DENIED - 1;
pub const DEAD: u64 = DENIED - 2;
pub const FRAMEBUFFER: u64 = 0x1000000;
pub const STACK: u64 = 0xa00000;
pub const TOP: u64 = 0xd00000;
