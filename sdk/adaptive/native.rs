//! Native register-only calls, no ambient memory, device or syscall handles.
#[path="abi.rs"] pub mod abi;
use abi::*;

#[inline]
pub fn call(op:u64, a:u64, b:u64) -> u64 {
    let result:u64;
    // SAFETY: private v0 gate restores all user registers except the result.
    // The trap never receives a user pointer. Memory clobber remains explicit.
    #[cfg(target_arch="aarch64")]
    unsafe { core::arch::asm!("svc #0", in("x8")op, inlateout("x0")a=>result, in("x1")b); }
    #[cfg(target_arch="x86_64")]
    unsafe { core::arch::asm!("int 0x80",inlateout("rax")op=>result,in("rdi")a,in("rsi")b); }
    result
}

pub fn line(text:&[u8]) {
    for byte in text.iter().copied().chain([b'\n']) {
        // The board caps boot-wide diagnostics. Reaching that cap must
        // never terminate a user session or discard an unsaved draft.
        // Missing evidence still fails the independent lab verifier.
        if call(OUTPUT,u64::from(byte),0)!=0 { return; }
    }
}
pub fn ticks()->u64 {call(TICKS,0,0)}
pub fn yield_now(){call(YIELD,0,0);}
pub fn exit()->! {call(EXIT,0,0);loop{core::hint::spin_loop();}}

pub fn read(deadline:u64)->Option<u8> {
    while ticks()<deadline {
        if let Ok(value)=u8::try_from(call(INPUT,0,0)) {return Some(value);}
        park(1);
    }
    None
}
pub fn park(delay:u64){assert_eq!(call(PARK,delay,0),0);}
