//! Virtio 1.2 MMIO block, split ring, polled depth one. No interrupts.
//! The reviewed virtual board provides coherent guest RAM and a trusted device.
//! Physical bus mastering and untrusted devices require an IOMMU policy first.
use crate::{shared::abi::SECTOR,virt::{BLOCK,DMA}};
use core::{arch::asm,ptr};
use crate::shared::{abi::RETRY,completion::Completion};

const DESCRIPTORS:u64=DMA;
const AVAILABLE:u64=DMA+0x1000;
const USED:u64=DMA+0x2000;
const HEADER:u64=DMA+0x3000;
const DATA:u64=DMA+0x4000;
const RESULT:u64=HEADER+16;
const FLUSH:u32=1<<9;
const SIZE:u16=8;

fn barrier(){unsafe{asm!("dmb sy",options(nostack));}}
// SAFETY: private helpers called only with aligned, fixed supervisor MMIO or
// RAM addresses in the five permanently reserved DMA pages. One CPU, IRQ off.
fn read32(p:u64)->u32 {unsafe{(p as *const u32).read_volatile()}}
fn write32(p:u64,n:u32){unsafe{(p as *mut u32).write_volatile(n)}}
fn write16(p:u64,n:u16){unsafe{(p as *mut u16).write_volatile(n)}}
fn write64(p:u64,n:u64){unsafe{(p as *mut u64).write_volatile(n)}}
fn descriptor(slot:u64,addr:u64,length:u32,flags:u16,next:u16) {
    let at=DESCRIPTORS+16*slot;
    write64(at,addr);
    write32(at+8,length);
    write16(at+12,flags);
    write16(at+14,next);
}

pub struct Disk {
    mmio:u64,
    sequence:u16,
    generation:u32,
    pending:Completion,
}
impl Disk {
    pub const fn new()->Self{Self{mmio:0,sequence:0,generation:0,pending:Completion::new()}}

    fn initialize(&mut self)->Option<()> {
        for slot in 0..32 {
            let at=BLOCK+slot*512;
            if read32(at)==0x74726976 && read32(at+8)==2 {
                if self.mmio!=0 || read32(at+4)!=2 {return None;}
                self.mmio=at;
            }
        }
        let m=self.mmio;
        if m==0 {return None;}
        write32(m+0x70,0);
        barrier();
        if read32(m+0x70)!=0 {return None;}
        write32(m+0x70,1);
        write32(m+0x70,3);
        write32(m+0x14,0);
        if read32(m+0x10)&(FLUSH|32)!=FLUSH {return None;}
        write32(m+0x14,1);
        if read32(m+0x10)&1==0 {return None;}
        write32(m+0x24,0);
        write32(m+0x20,FLUSH);
        write32(m+0x24,1);
        write32(m+0x20,1);
        write32(m+0x70,11);
        barrier();
        if read32(m+0x70)!=11 {return None;}
        write32(m+0x30,0);
        if read32(m+0x34)<SIZE.into() || read32(m+0x44)!=0 {return None;}
        let generation=read32(m+0xfc);
        if read32(m+0x100)!=16384 || read32(m+0x104)!=0 || read32(m+0xfc)!=generation {
            return None;
        }
        self.generation=generation;
        // Never reuse the pages after a timeout. No DMA before QueueReady.
        unsafe{ptr::write_bytes(DMA as *mut u8,0,0x5000);}
        write16(AVAILABLE,1);
        write32(m+0x38,SIZE.into());
        for (reg,base) in [(0x80,DESCRIPTORS),(0x90,AVAILABLE),(0xa0,USED)] {
            write32(m+reg,base as u32);
            write32(m+reg+4,0);
        }
        barrier();
        write32(m+0x44,1);
        write32(m+0x70,15);
        barrier();
        (read32(m+0x70)==15).then_some(())
    }

    fn stable(&self)->bool {
        let m=self.mmio;
        read32(m+0x70)==15 && read32(m+0xfc)==self.generation &&
        read32(m+0x100)==16384 && read32(m+0x104)==0 &&
        read32(m+0xfc)==self.generation && read32(m+0x60)&2==0
    }

    /// The caller has verified the current task is the sole disk service.
    pub fn transfer(&mut self,operation:u64,lba:u64)->Option<u64> {
        let (now,hz):(u64,u64);
        unsafe{asm!("isb","mrs {},cntpct_el0","mrs {},cntfrq_el0",out(reg)now,out(reg)hz,options(nostack));}
        if self.pending.retired(){return None;}
        let Some(submit)=self.pending.begin(operation,lba,now,hz) else {
            crate::virt::record("RAR-BLOCK:DEADLINE-OR-RETIRED");
            return None;
        };
        if self.mmio==0 {self.initialize()?;}
        let m=self.mmio;
        if !self.stable() {crate::virt::record("RAR-BLOCK:CONFIG");return None;}
        let flush=operation==2;
        let slot=u64::from(self.sequence%SIZE);
        let next=self.sequence.wrapping_add(1);
        if submit {
            write32(HEADER,if flush {4} else {operation as u32});
            write32(HEADER+4,0);
            write64(HEADER+8,lba);
            // SAFETY: only role 1 maps SECTOR. DMA uses a separate bounce page.
            unsafe{
                (RESULT as *mut u8).write_volatile(0xff);
                if operation==1 {
                    ptr::copy_nonoverlapping(SECTOR as *const u8,DATA as *mut u8,512);
                }
            }
            descriptor(0,HEADER,16,1,if flush {2} else {1});
            descriptor(1,DATA,512,if operation==0 {3} else {1},2);
            descriptor(2,RESULT,1,2,0);
            write16(AVAILABLE+4+2*slot,0);
            barrier();
            write16(AVAILABLE+2,next);
            barrier();
            write32(m+0x50,0);
        }
        for _ in 0..128 {
            let done=unsafe{((USED+2) as *const u16).read_volatile()};
            if done==self.sequence {core::hint::spin_loop();continue;}
            barrier();
            let at=USED+4+8*slot;
            if done!=next || read32(at)!=0 || read32(at+4)!=(if operation==0 {513}else{1}) ||
               unsafe{(RESULT as *const u8).read_volatile()}!=0 || !self.stable() {
                crate::virt::record("RAR-BLOCK:COMPLETION");
                return None;
            }
            if operation==0 {
                // Device completion transfers ownership of DATA back to the CPU.
                unsafe{ptr::copy_nonoverlapping(DATA as *const u8,SECTOR as *mut u8,512);}
            }
            self.sequence=next;
            self.pending.accepted(true);
            return Some(0);
        }
        self.pending.accepted(false);
        Some(RETRY)
    }
}
