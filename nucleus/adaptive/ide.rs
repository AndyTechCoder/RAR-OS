//! Primary ATA master only, polling, no DMA, reset or interrupt enable.
//! The sole storage role is permitted to manage this entire synthetic disk.
use crate::{input,out};
use super::shared::abi::SECTOR;
use core::arch::asm;

pub fn transfer(op:u64,value:u64)->Option<u64>{
    let byte=u8::try_from(value).ok()?;
    // SAFETY: always entered from the role-1 trap, IF=0, with its own single
    // fixed RW/NX sector page. Only the exact QEMU master port range is used.
    unsafe{
        match op {
            1 if byte==0=>return Some(u64::from(input(0x3f6))),
            2 if byte<=1=>out(0x1f2,byte),
            3=>out(0x1f3,byte),
            4 if byte<64=>out(0x1f4,byte),
            5 if byte==0=>out(0x1f5,0),
            6 if matches!(byte,0xa0|0xe0)=>out(0x1f6,byte),
            7 if matches!(byte,0xec|0x20|0x30|0xe7)=>out(0x1f7,byte),
            8|9 if byte==0=>{
                if input(0x3f6)&0xa9!=8 {return None;}
                for index in 0..256 {
                    let p=(SECTOR as *mut u16).add(index);
                    if op==8 {
                        let word:u16;
                        asm!("in ax,dx",in("dx")0x1f0u16,out("ax")word,options(nostack,preserves_flags));
                        p.write_volatile(word);
                    } else {
                        asm!("out dx,ax",in("dx")0x1f0u16,in("ax")p.read_volatile(),options(nostack,preserves_flags));
                    }
                }
            }
            _=>return None,
        }
    }
    Some(0)
}
