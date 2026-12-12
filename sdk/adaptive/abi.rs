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
pub const DISK:u64=10;
pub const EXCHANGE:u64=0x1a00000;
pub const EXCHANGE_SIZE:u64=1024*1024;
pub const SECTOR:u64=0x1c00000;
pub const MODE:u64=11;
pub const PARK:u64=12;
pub const IDLE:u64=13;
pub const LINK:u64=14;
pub const WIRE:u64=15;
pub const MAIL:u64=0x1f00000;
pub const MAIL_BYTES:u64=16384;
// ARM virtio copies through a fixed page. The ISA PIO board has none.
#[cfg(target_arch="aarch64")]
pub const PACKET:u64=0x1e00000;
pub const CLIENT_MAC:[u8;6]=[2,0x52,0x41,0x52,7,1];
pub const SERVICE_MAC:[u8;6]=[2,0x52,0x41,0x52,7,2];

#[cfg(rar_compat)]
pub const APP_EXCHANGE:u64=0x1800000;
#[cfg(rar_compat)]
pub const APP_BYTES:u64=65536;
#[cfg(rar_pad)]
pub const CALCULATOR:u64=4+cfg!(rar_compat) as u64;
#[cfg(any(rar_compat,rar_pad))]
pub const STACK_SAMPLE:u64=16;
#[cfg(rar_pad)]
pub const CLOSE_NATIVE:u64=17;
#[cfg(rar_seat)]
pub const SEAT:u64=18;
