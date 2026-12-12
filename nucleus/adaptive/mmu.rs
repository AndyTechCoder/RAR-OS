//! ARMv8-A 4 KiB stage-1 tables. Private fixed 39-bit TTBR0 per task.
//! Construction runs only with the MMU off. All frames are lab RAM.
//! No root maps the physical task images, their stacks or table pages as data.
use crate::{fatal, shared::{*,abi::*,elf::{self,BASE,PAGE}},virt};
use core::{arch::asm,ptr};

const POOL:u64=0x41000000;
const TEXT:u64=0x40080000;
const ADDRESS:u64=0x0000_ffff_ffff_f000;
const PAGE_AF:u64=3|(1<<10);
const EL0:u64=1<<6;
const RO:u64=1<<7;
const NORMAL:u64=3<<8;
const DEVICE:u64=1<<2;
const PXN:u64=1<<53;
const UXN:u64=1<<54;
const NX:u64=PXN|UXN;

unsafe extern "C" {
    static __text_end:u8;
    static __ro_end:u8;
    static __image_end:u8;
}

pub fn base(id:usize)->u64 {
    assert!(id<TASKS);
    POOL + STRIDE * id as u64
}

struct Tables { root:u64, next:u64 }

impl Tables {
    /// SAFETY: caller provides an exclusively owned physical interval and
    /// valid permission bits. New page-table frames were zeroed before use.
    unsafe fn add(&mut self,va:u64,pa:u64,len:u64,flags:u64) {
        assert!((va|pa|len)&(PAGE-1)==0 && va+len<=1<<39 && pa+len<=1<<40);
        assert!(flags&NX==NX || flags&RO!=0);
        for off in (0..len).step_by(PAGE as usize) {
            let address=va+off;
            let mut table=self.root;
            for shift in [30,21] {
                let slot=(table+((address>>shift)&511)*8) as *mut u64;
                let entry=unsafe{slot.read()};
                if entry==0 {
                    if self.next>=self.root+IMAGE { fatal("TABLE-CAP"); }
                    unsafe{slot.write(self.next|3);}
                    table=self.next;
                    self.next+=PAGE;
                } else {
                    table=entry&ADDRESS;
                    assert!(entry&3==3 && (self.root+PAGE..self.next).contains(&table));
                }
            }
            let p=(table+((address>>12)&511)*8) as *mut u64;
            if unsafe{p.read()}!=0 {fatal("OVERLAP");}
            unsafe{p.write((pa+off)|PAGE_AF|flags);}
        }
    }

    unsafe fn kernel(&mut self,start:u64,end:u64,flags:u64) {
        unsafe{self.add(start,start,end-start,flags);}
    }
}

pub unsafe fn prepare(id:usize, image:&elf::Image, program:&[u8]) {
    let text_end=ptr::addr_of!(__text_end) as u64;
    let ro_end=ptr::addr_of!(__ro_end) as u64;
    let end=ptr::addr_of!(__image_end) as u64;
    assert!(TEXT<text_end && text_end<=ro_end && ro_end<=end && end<=0x40800000);
    let root=base(id);
    // SAFETY: the fixed task pool ends before display or DMA. No root is active.
    assert!(POOL+TASKS as u64*STRIDE<=virt::PIXELS);
    unsafe{ptr::write_bytes(root as *mut u8,0,STRIDE as usize);}
    let mut t=Tables{root,next:root+PAGE};
    unsafe{
        t.kernel(TEXT,text_end,NORMAL|UXN|RO);
        t.kernel(text_end,ro_end,NORMAL|RO|NX);
        t.kernel(ro_end,end,NORMAL|NX);
        t.kernel(0x40900000,0x40920000,NORMAL|NX);
        t.kernel(0x40940000,0x40960000,NORMAL|NX);
        for i in 0..TASKS {
            t.kernel(base(i)+KERNEL_STACK,base(i)+KERNEL_TOP,NORMAL|NX);
        }
        // Supervisor only. Fixed UART, GICv2 and fw_cfg.
        for addr in [virt::UART,virt::DIST,virt::GIC,virt::FW] {
            t.kernel(addr,addr+PAGE,DEVICE|NX);
        }
        for s in image.segments() {
            let dst=root+IMAGE+s.start-BASE;
            assert!(s.end-s.start<=root+USER_STACK-dst);
            let input=&program[s.offset..s.offset+s.size];
            ptr::copy_nonoverlapping(input.as_ptr(),dst as *mut u8,input.len());
            let mut flags=NORMAL|EL0|PXN;
            if !s.write {flags|=RO;}
            if !s.execute {flags|=UXN;}
            t.add(s.start,dst,s.end-s.start,flags);
        }
        t.add(STACK,root+USER_STACK,TOP-STACK,NORMAL|EL0|NX);
        t.kernel(virt::BLOCK,virt::BLOCK+0x4000,DEVICE|NX);
        t.kernel(virt::DMA,crate::virt_net::END,NORMAL|NX);
        #[cfg(rar_seat)] {
            use crate::shared::virt_seat::{DMA,END_DMA};
            t.kernel(DMA,END_DMA,NORMAL|NX);
        }
        let recipients=if matches!(id,0|3){EL0}else{0};
        t.add(MAIL,POOL+BUFFER+2*PAGE,MAIL_BYTES,NORMAL|recipients|NX);
        if id==3 { t.add(PACKET,POOL+BUFFER+PAGE,PAGE,NORMAL|EL0|NX); }
        if id<=1 { t.add(EXCHANGE,POOL+SHARED,EXCHANGE_SIZE,NORMAL|EL0|NX); }
        if id==1 { t.add(SECTOR,POOL+BUFFER,PAGE,NORMAL|EL0|NX); }
        #[cfg(rar_compat)]
        if matches!(id,0|APP_SLOT){
            assert!(SHARED+APP_BYTES<=BUFFER);
            t.add(APP_EXCHANGE,base(APP_SLOT)+SHARED,APP_BYTES,NORMAL|EL0|NX);
        }
        if id==0 {
            t.add(FRAMEBUFFER,virt::PIXELS,virt::SCREEN_SIZE,NORMAL|EL0|NX);
        }
    }
}

/// MMU and caches start disabled. Enable EL1 write-implies-XN, check stack
/// alignment, 40-bit PA, Inner Shareable WBWA normal memory, no TTBR1 walks.
pub unsafe fn enable() {
    let tcr:u64=25|(1<<8)|(1<<10)|(3<<12)|(25<<16)|(1<<23)|(2<<30)|(2<<32);
    let mut value:u64;
    unsafe {
        asm!("dsb sy","msr mair_el1,{mair}","msr tcr_el1,{tcr}","msr ttbr0_el1,{root}",
             "isb","tlbi vmalle1","ic iallu","dsb sy","isb","mrs {sctlr},sctlr_el1",
             root=in(reg)base(0),mair=in(reg)255u64,tcr=in(reg)tcr,sctlr=out(reg)value,
             options(nostack));
        value|=1|(1<<2)|(1<<3)|(1<<4)|(1<<12)|(1<<19);
        asm!("msr sctlr_el1,{}","isb",in(reg)value,options(nostack));
    }
}

/// Single CPU and no shared ASID lifetime. Flush all translations before
/// returning to the new user context. EL1 mappings are identical in both.
pub unsafe fn activate(id:usize) {
    unsafe{asm!("dsb ish","msr ttbr0_el1,{}","isb","tlbi vmalle1","dsb ish","isb",
                in(reg)base(id),options(nostack));}
}
