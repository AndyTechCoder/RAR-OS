//! Fixed QEMU virt board bootstrap. No user-controlled MMIO or DMA.
//! Addresses come from the reviewed virt-7.2 map. EL1 alone controls MMIO.
use crate::{fatal,shared::Board};
use core::{arch::asm,ptr};

pub const UART:u64=0x0900_0000;
pub const DIST:u64=0x0800_0000;
pub const GIC:u64=0x0801_0000;
pub const PIXELS:u64=0x4500_0000;
pub const SCREEN_SIZE:u64=640*480*4;
pub const FW:u64=0x0902_0000;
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
pub struct Hardware {
    #[cfg(rar_seat)] seat:crate::shared::virt_seat::Pair,
    link:crate::virt_net::Adapter,disk:crate::virtio::Disk, selector:u16, width:u32}
impl Board for Hardware {
    #[cfg(rar_seat)]
    fn start_seat(&mut self)->bool{self.seat.start(&mut crate::virt_seat_io::Ports).is_some()}
    #[cfg(rar_seat)]
    fn poll_seat(&mut self,now:u64,b:&mut crate::shared::seat_gate::Batch)->Option<()>{
        self.seat.poll(&mut crate::virt_seat_io::Ports,now,b)
    }
    #[cfg(rar_seat)]
    fn seat_current(&mut self,now:u64)->bool{self.seat.stable(&mut crate::virt_seat_io::Ports,now)}
    #[cfg(rar_seat)]
    fn stop_seat(&mut self){self.seat.stop(&mut crate::virt_seat_io::Ports);}
    fn input(&mut self)->Option<u8> {
        if read(UART+0x18)&16==0 {Some(read(UART) as u8)} else {None}
    }
    fn output(&mut self,byte:u8) {transmit(byte);}
    fn disk(&mut self,a:u64,b:u64)->u64 {
        self.disk.transfer(a,b).unwrap_or(crate::shared::abi::DENIED)
    }
    fn wire(&mut self,command:crate::shared::wire_gate::Command)->Option<u64>{self.link.apply(command)}
    fn disconnect(&mut self){
        use crate::shared::abi::{MAIL,MAIL_BYTES};
        self.link.close();
        // SAFETY: the supervisor can erase this RW/NX page range in every
        // root. No DMA, live references or concurrent user code.
        for offset in (0..MAIL_BYTES).step_by(8){
            unsafe{((MAIL+offset) as *mut u64).write_volatile(0);}
        }
    }
    fn display(&self)->u64 {u64::from(self.width) | (1u64<<32)}
    fn mode(&mut self,width:u32)->u64 {
        resize(self.selector,width);
        self.width=width;
        self.display()
    }
}

fn fw_bytes<const N:usize>()->[u8;N] {
    core::array::from_fn(|_|unsafe{(FW as *const u8).read_volatile()})
}

/// Enumerate once before EL0. Retain the selector in protected state.
fn framebuffer()->u16 {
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
        unsafe{ptr::write_bytes(PIXELS as *mut u8,0,SCREEN_SIZE as usize);}
        resize(index,640);
        return index;
    }
    fatal("RAMFB-MISSING")
}

/// IRQ masked. fw_cfg only reads the 28-byte configuration and completes
/// a 16-byte descriptor in two fixed supervisor-only pages of coherent RAM.
/// Never lend a pointer into a caller or the exception stack to this device.
fn resize(index:u16,width:u32) {
    if !matches!(width,320|640) || index<0x20 {fatal("RAMFB-MODE");}
    let config=[0,PIXELS as u32,0x34325258,0,width,480,4*width];
    let descriptor=DMA+0x5000;
    let data=DMA+0x6000;
    let control=(u32::from(index)<<16)|8|16;
    for (i,v) in config.into_iter().enumerate(){write(data+4*i as u64,v.to_be());}
    write(descriptor,control.to_be());
    write(descriptor+4,28u32.to_be());
    write(descriptor+8,0);
    write(descriptor+12,(data as u32).to_be());
    unsafe {
        asm!("dsb sy",options(nostack));
        ((FW+16)as *mut u64).write_volatile(descriptor.to_be());
        asm!("dsb sy",options(nostack));
    }
    if read(descriptor)!=0 {fatal("RAMFB-DMA");}
}

pub fn init()->Hardware {
    // Program PL011 once before handing input to the foreground service.
    write(UART+0x30,0);
    write(UART+0x24,13);
    write(UART+0x28,1);
    write(UART+0x2c,0x70);
    write(UART+0x30,0x301);
    Hardware{#[cfg(rar_seat)] seat:crate::shared::virt_seat::Pair::new(),
        link:crate::virt_net::Adapter::new(),disk:crate::virtio::Disk::new(),selector:framebuffer(),width:640}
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
