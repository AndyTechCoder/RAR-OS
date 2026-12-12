//! Fixed NE2000 on ISA I/O 0x300 with IRQ5 masked. All ring policy, timeouts
//! and MAC checking live in the unprivileged user service. No bus mastering.
use super::shared::wire_gate::Command;
use crate::{input,out};
use core::arch::asm;

// Sole CPU, IF cleared before entry, no references outlive the trap.
static mut OWNED:bool=false;
pub fn apply(c:Command)->Option<u64>{
    // SAFETY: Command::parse restricts the register and value. Check the
    // register again at the PIO leaf, even for an internal request.
    unsafe{
        if matches!(c,Command::Start(_)){
            if OWNED||input(0x21)&0x20==0||input(0x300)==0xff{return None;}
            OWNED=true;
            return Some(0);
        }
        if !OWNED{return None;}
        match c{
            Command::Register(r) if r<16=>return Some(u64::from(input(0x300+u16::from(r)))),
            Command::Set(r,b) if r<16=>out(0x300+u16::from(r),b),
            Command::Word=>{
                let value:u16;
                asm!("in ax,dx",in("dx")0x310u16,out("ax")value,options(nostack,preserves_flags));
                return Some(u64::from(value));
            }
            Command::PutWord(word)=>{
                asm!("out dx,ax",in("dx")0x310u16,in("ax")word,options(nostack,preserves_flags));
            }
            Command::Reset=>{let _=input(0x31f);}
            _=>return None,
        }
        Some(0)
    }
}
pub fn close(){
    // SAFETY: the same sole, non-reentrant authority as apply. STOP is
    // best effort and this device is never reassigned during this boot.
    unsafe{
        if OWNED{out(0x300,0x21);OWNED=false;}
    }
}
