//! Single-core RAR Nucleus for the fixed 256 MiB virt-7.2 board.
#![no_std]
#![no_main]
#![deny(unsafe_op_in_unsafe_fn)]
mod shared;
mod mmu;
mod virt;
mod virtio;
mod virt_net;
#[path="../../core/desktop/memory.rs"] mod memory;
use core::{arch::{asm,global_asm},ptr};
use shared::{abi::*,elf,self as common};
use virt::Hardware;

global_asm!(include_str!("vectors.S"));
unsafe extern "C" {fn first(frame:u64)->!;}
static PROGRAM:&[u8]=include_bytes!("/tmp/application.elf");
static mut STATE:Option<Runtime>=None;
struct Runtime {
    cpu:common::Scheduler, image:elf::Image, io:Hardware,
}

// Exactly mirrors vectors.S. Restored registers start zero, including floating
// point and thread-local state. SP_EL1 belongs exclusively to this task.
#[repr(C,align(16))]
struct Frame {
    x:[u64;31], sp:u64, pc:u64, psr:u64, fpcr:u64, fpsr:u64,
    tls:u64, padding:u64, simd:[u128;32],
}
const _:()=assert!(core::mem::size_of::<Frame>()==816 &&
                   core::mem::offset_of!(Frame,simd)==304 && core::mem::offset_of!(Frame,pc)==256);

fn saved(id:usize)->u64 { mmu::base(id)+common::KERNEL_TOP-816 }

fn fatal(code:&str)->! {
    virt::record("RAR-PANIC:ARM64");
    virt::record(code);
    loop {unsafe{asm!("msr daifset,#15","wfi",options(nostack));}}
}
#[panic_handler]
fn panic(_info:&core::panic::PanicInfo)->!{fatal("RUST")}
#[unsafe(no_mangle)]
extern "C" fn bad_vector()->!{fatal("EL1-VECTOR")}

#[unsafe(no_mangle)]
extern "C" fn rust_entry()->! {
    virt::record("RAR-BOOT:AARCH64");
    let image=elf::parse(PROGRAM,183).unwrap_or_else(|_|fatal("ELF"));
    let io=virt::init();
    for id in 0..common::TASKS {
        // SAFETY: QEMU owns a disposable guest RAM allocation from 0x40000000
        // to 0x50000000. No task is live. Each root covers a disjoint 8 MiB.
        unsafe {
            mmu::prepare(id, &image,PROGRAM);
            let f=saved(id) as *mut Frame;
            (*f).x[0]=id as u64;
            (*f).sp=TOP;
            (*f).pc=image.entry;
        }
    }
    unsafe {
        ptr::addr_of_mut!(STATE).write(Some(Runtime{cpu:common::Scheduler::new(),io,image}));
        mmu::enable();
    }
    virt::record("RAR-ADAPTIVE:ARM64");
    virt::enable_interrupts();
    unsafe{first(saved(0))}
}

/// Only lower-EL vector entries call this with IRQs masked. No nested view of
/// STATE can exist. Every task has an EL1 frame at an invariant guarded address.
#[unsafe(no_mangle)]
extern "C" fn dispatch(irq:u64,address:u64)->u64 {
    let r=unsafe{(&mut *ptr::addr_of_mut!(STATE)).as_mut().unwrap()};
    let id=r.cpu.current;
    if address!=saved(id) {fatal("TRAP-STACK");}
    let frame=unsafe{&mut *(address as *mut Frame)};
    if frame.psr & 31 !=0 {fatal("TRAP-ORIGIN");}
    let mut reschedule=true;
    if irq==1 {
        virt::acknowledge();
        r.cpu.interrupt();
    } else {
        let esr:u64;
        unsafe{asm!("mrs {},esr_el1",out(reg)esr,options(nostack));}
        if esr>>26==0x15 && esr&0xffff==0 {
            let op=frame.x[8];
            reschedule=matches!(op,YIELD|EXIT|PARK);
            frame.x[0]=r.cpu.call(op,frame.x[0],frame.x[1],&mut r.io);
        } else {
            let far:u64;
            unsafe{asm!("mrs {},far_el1",out(reg)far,options(nostack));}
            if id==2 && esr>>26==0x24 && esr&0x3c==4 && far==TOP {
                virt::record("RAR-ISOLATION:STACK-GUARD");
            } else {virt::record("RAR-PANIC:APP-FAULT");}
            r.cpu.retire();
        }
    }
    if frame.pc%4!=0 || !r.image.executable(frame.pc) || !(STACK..=TOP).contains(&frame.sp) ||
       frame.sp%16!=0 {
        r.cpu.retire();
        reschedule=true;
    }
    frame.psr &= 0xf0000000;
    r.cpu.reconcile(&mut r.io);
    if !reschedule {return address;}
    let next=loop{
        if let Some(task)=r.cpu.next(){break task;}
        if !r.cpu.running(){
            unsafe{asm!("msr cntp_ctl_el0,xzr","isb",options(nostack));}
            loop{unsafe{asm!("wfi",options(nostack));}}
        }
        // IRQ remains masked. GIC timer pending wakes WFI. Check ISTATUS
        // before consuming the timer so a spurious wake does not count.
        let control:u64;
        unsafe{asm!("dsb sy","wfi","mrs {},cntp_ctl_el0",out(reg)control,options(nostack));}
        if control&4==0 {continue;}
        virt::acknowledge();
        r.cpu.idle_tick();
        r.cpu.reconcile(&mut r.io);
    };
    // Both roots map the identical kernel instructions, state and EL1 stacks.
    if next!=id {unsafe{mmu::activate(next);}}
    saved(next)
}
