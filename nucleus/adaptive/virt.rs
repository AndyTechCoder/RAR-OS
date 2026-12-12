//! Fixed QEMU virt board bootstrap. No user-controlled MMIO or DMA.
//! Addresses come from the reviewed virt-7.2 map. EL1 retains only UART/GIC.
use crate::{fatal,shared::Board};
use core::{arch::asm,ptr};

pub const UART:u64=0x0900_0000;
pub const DIST:u64=0x0800_0000;
pub const GIC:u64=0x0801_0000;
pub const PIXELS:u64=0x4500_0000;
pub const SCREEN_SIZE:u64=640*480*4;
const FW:u64=0x0902_0000;
const TIMER:u32=30;

// Only constant addresses or bounded offsets internal to this module.
fn read(address:u64)->u32 {unsafe{(address as *const u32).read_volatile()}}
fn write(address:u64,data:u32) {unsafe{(address as *mut u32).write_volatile(data)}}
fn transmit(byte:u8) {
    for _ in 0..100_000 {
        if read(UART+0x18)&32==0 {write(UART,byte as u32);return;}
        core::hint::spin_loop();
    }
}

pub fn record(message:&str) {
    for b in message.bytes().chain([10]) {transmit(b);}
}

pub const BLOCK:u64=0x0a000000;
pub const DMA:u64=0x46000000;
pub struct Hardware {disk:crate::virtio::Disk}
impl Board for Hardware {
    fn input(&mut self)->Option<u8> {
        if read(UART+0x18)&16==0 {Some(read(UART) as u8)} else {None}
    }
    fn output(&mut self,byte:u8) {transmit(byte);}
    fn disk(&mut self,a:u64,b:u64)->u64 {
        self.disk.transfer(a,b).unwrap_or(crate::shared::abi::DENIED)
    }
    fn display(&self)->u64 {640 | (1u64<<32)}
}

fn fw_bytes<const N:usize>()->[u8;N] {
    core::array::from_fn(|_|unsafe{(FW as *const u8).read_volatile()})
}

/// fw_cfg file enumeration and RAMFB configuration run with interrupts masked
/// and identity-mapped RAM before EL0. The board sees one 28-byte read from
/// the bootstrap stack and writes completion to the dedicated DMA descriptor.
fn framebuffer() {
    unsafe{((FW+8)as *mut u16).write_volatile(0x19u16.to_be());}
    let count=u32::from_be_bytes(fw_bytes());
    if count>256 {fatal("FW-COUNT");}
    for _ in 0..count {
        let size=u32::from_be_bytes(fw_bytes());
        let index=u16::from_be_bytes(fw_bytes());
        let _reserved=fw_bytes::<2>();
        let name=fw_bytes::<56>();
        if !name.starts_with(b"etc/ramfb\0") {continue;}
        if size!=28 || index<0x20 {fatal("RAMFB-SIZE");}
        let config:[u32;7]=[0,(PIXELS as u32).to_be(),0x34325258u32.to_be(),0,
                             640u32.to_be(),480u32.to_be(),2560u32.to_be()];
        let control=(u32::from(index)<<16)|8|16;
        let mut dma=[((u64::from(control)<<32)|28).to_be(),(config.as_ptr() as u64).to_be()];
        let descriptor=ptr::addr_of_mut!(dma);
        // DMA register is big endian, writing the low word starts transfer.
        unsafe{
            ptr::write_bytes(PIXELS as *mut u8,0,SCREEN_SIZE as usize);
            asm!("dsb sy",options(nostack));
            ((FW+16)as *mut u64).write_volatile((descriptor as u64).to_be());
            asm!("dsb sy",options(nostack));
            if descriptor.cast::<u32>().read_volatile()!=0 {fatal("RAMFB-DMA");}
        }
        return;
    }
    fatal("RAMFB-MISSING")
}

pub fn init()->Hardware {
    // Program PL011 once before handing input to the foreground service.
    write(UART+0x30,0);
    write(UART+0x24,13);
    write(UART+0x28,1);
    write(UART+0x2c,0x70);
    write(UART+0x30,0x301);
    framebuffer();
    Hardware{disk:crate::virtio::Disk::new()}
}

fn arm_timer() {
    let freq:u64;
    unsafe{asm!("mrs {},cntfrq_el0",out(reg)freq,options(nostack));}
    if !(100..=u32::MAX as u64).contains(&freq) {fatal("CLOCK");}
    unsafe{asm!("msr cntp_tval_el0,{}","msr cntp_ctl_el0,{}","isb",
                in(reg)freq/100,in(reg)1u64,options(nostack));}
}
pub fn enable_interrupts() {
    write(DIST,0);
    write(GIC,0);
    write(DIST+0x180,u32::MAX);
    write(DIST+0x280,u32::MAX);
    write(DIST+0x41c,0x80808080);
    write(DIST+0x100,1<<TIMER);
    write(GIC+4,0xff);
    write(GIC,1);
    write(DIST,1);
    unsafe{asm!("dsb sy","isb",options(nostack));}
    arm_timer();
}
pub fn acknowledge() {
    let token=read(GIC+12);
    if token&0x3ff!=TIMER {fatal("IRQ");}
    arm_timer();
    write(GIC+16,token);
}
