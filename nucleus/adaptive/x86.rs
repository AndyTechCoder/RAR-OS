//! Reuse the Foundation UEFI adapter, paging and Platform ring transition.
//! Single CPU. Kernel code runs with interrupts masked at every task switch.
#[path="../platform/arch.rs"] mod arch;
#[path="../platform/display.rs"] pub(crate) mod display;
#[allow(dead_code)]
#[path="../platform/model.rs"] mod model;
mod shared;
mod ide;
mod ether;
#[cfg(rar_seat)] mod i8042;

use crate::{boot, fatal, input, model::Mapping, out, paging::Tables, record};
use core::{arch::asm, mem, ptr};
use shared::{abi::*, elf::{self, PAGE, BASE}, *};

#[repr(C)]
#[derive(Clone,Copy)]
pub struct BootHardware {
    pub image_base:u64, pub image_size:u64, pub framebuffer:u64,
    pub framebuffer_bytes:u64, pub pitch:u64, pub format:u64,
}

impl BootHardware {
    pub const EMPTY:Self=Self{image_base:0,image_size:0,framebuffer:0,framebuffer_bytes:0,pitch:0,format:0};
}

// Firmware data is immutable after ExitBootServices. Mutable device
// state belongs to this one kernel runtime, separate from BootInfo.
struct Hardware {
    graphics:BootHardware,
    #[cfg(rar_seat)] devices:ps2::Pair,
}
impl Hardware{
    fn new(graphics:BootHardware)->Self{
        Self{graphics,#[cfg(rar_seat)] devices:ps2::Pair::new()}
    }
}
impl Board for Hardware {
    #[cfg(rar_seat)]
    fn start_seat(&mut self)->bool{
        self.devices.start(&mut i8042::Ports,i8042::Ports.interrupts_masked())
    }
    #[cfg(rar_seat)]
    fn poll_seat(&mut self,now:u64,b:&mut seat_gate::Batch)->Option<()>{
        self.devices.poll(&mut i8042::Ports,now,b)
    }
    #[cfg(rar_seat)]
    fn seat_current(&mut self,now:u64)->bool{
        self.devices.current(&mut i8042::Ports,now)
    }
    #[cfg(rar_seat)]
    fn stop_seat(&mut self){self.devices.stop(&mut i8042::Ports);}
    fn input(&mut self)->Option<u8> {
        // SAFETY: reviewed q35 COM1 receive status and data ports only.
        unsafe { if input(0x3fd)&1==0 {None} else {Some(input(0x3f8))} }
    }
    fn output(&mut self, value:u8) {
        for _ in 0..100_000 {
            // SAFETY: UART transmit only and a strict per-image byte budget.
            if unsafe{input(0x3fd)}&0x20!=0 {unsafe{out(0x3f8,value)};return;}
        }
        fatal("RAR-PANIC:UART")
    }
    fn disk(&mut self,a:u64,b:u64)->u64 {ide::transfer(a,b).unwrap_or(DENIED)}
    fn wire(&mut self,command:wire_gate::Command)->Option<u64>{ether::apply(command)}
    fn disconnect(&mut self){
        ether::close();
        // SAFETY: the supervisor can erase this RW/NX page range in every
        // root. No DMA, live references or concurrent user code.
        for offset in (0..MAIL_BYTES).step_by(8){
            unsafe{((MAIL+offset) as *mut u64).write_volatile(0);}
        }
    }
    fn display(&self)->u64 { self.graphics.pitch | self.graphics.format<<32 }
    fn mode(&mut self,width:u32)->u64 {
        // QEMU stdvga exposes the Bochs VBE extension. Preserve the boot
        // physical base. Only use the first 640x480 pixels of the GOP span.
        if !matches!(width,320|640) || self.graphics.framebuffer_bytes<640*480*4 {return DENIED;}
        fn index(i:u16){
            unsafe{asm!("out dx,ax",in("dx")0x1ceu16,in("ax")i,options(nostack,preserves_flags));}
        }
        fn value(i:u16)->u16{
            index(i);
            let result:u16;
            unsafe{asm!("in ax,dx",in("dx")0x1cfu16,out("ax")result,options(nostack,preserves_flags));}
            result
        }
        if !(0xb0c0..=0xb0c5).contains(&value(0)) {return DENIED;}
        let w=width as u16;
        // Transport is supervisor-only, one CPU, no IRQ interleaving.
        for (i,v) in [(4,0),(1,w),(2,480),(3,32),(6,w),(8,0),(9,0),(4,0x41)] {
            index(i);
            unsafe {asm!("out dx,ax",in("dx")0x1cfu16,in("ax")v,options(nostack,preserves_flags));}
        }
        if value(1)!=w || value(2)!=480 || value(3)!=32 || value(6)!=w || value(4)&1==0 {
            fatal("RAR-PANIC:DISPLAY-MODE");
        }
        self.graphics.pitch=u64::from(width);
        self.graphics.format=1;
        self.display()
    }
}

const POOL:u64=0x400000;
const SAVE:u64=720;
static PROGRAM:&[u8]=include_bytes!("/tmp/application.elf");
#[cfg(rar_compat)]
static WORKER:Option<&[u8]>=Some(include_bytes!("/tmp/runtime.elf"));
#[cfg(not(rar_compat))]
static WORKER:Option<&[u8]>=None;
#[cfg(rar_pad)]
static PAD:Option<&[u8]>=Some(include_bytes!("/tmp/calculator.elf"));
#[cfg(not(rar_pad))]
static PAD:Option<&[u8]>=None;
struct Runtime {
    pool:u64, cpu:Scheduler, images:shared::Images<'static>, io:Hardware,
}

static mut STATE:Option<Runtime>=None;

fn mapping(v:u64,p:u64,len:u64,writable:bool,executable:bool)->Mapping {
    Mapping{virtual_start:v,physical_start:p,pages:len.div_ceil(PAGE),writable,executable}
}

fn root(pool:u64,id:usize)->u64 { pool+id as u64*STRIDE }

/// Only invoked for the fixed, zeroed Foundation arena. User memory is never
/// identity mapped in the final roots. Kernel stack ranges exclude both guards.
unsafe fn prepare(info:&boot::BootInfo, program:&[u8], image:&elf::Image, id:usize) {
    let hw=info.platform;
    let pool=info.arena+POOL;
    let base=root(pool,id);
    let mut tables=unsafe{Tables::new(base)};
    // All tasks use identical supervisor-only mappings while CR3 changes.
    for i in 0..TASKS {
        let v=root(pool,i)+KERNEL_STACK;
        let size=KERNEL_TOP-KERNEL_STACK;
        unsafe{tables.map(mapping(v,v,size,true,false),v,v+size)}
            .unwrap_or_else(|_| fatal("RAR-PANIC:RSP0"));
    }
    for (lo,hi) in [(boot::STACK_GUARD+PAGE,boot::STACK_TOP),(0x161000,boot::EMERGENCY_TOP)] {
        let v=info.arena+lo;
        unsafe{tables.map(mapping(v,v,hi-lo,true,false),v,info.arena+hi)}
            .unwrap_or_else(|_| fatal("RAR-PANIC:KERNEL-STACK"));
    }
    unsafe{boot::map_image(&mut tables,hw.image_base,hw.image_size);}
    for s in image.segments() {
        let dst=base+IMAGE+(s.start-BASE);
        // SAFETY: validated nonoverlapping file slices fit the private 2 MiB
        // area. No user root is active and the initial arena is zeroed.
        unsafe{ptr::copy_nonoverlapping(program.as_ptr().add(s.offset),dst as *mut u8,s.size);
            tables.map_user(mapping(s.start,dst,s.end-s.start,s.write,s.execute),
                            base+IMAGE,base+USER_STACK,false)}
            .unwrap_or_else(|_| fatal("RAR-PANIC:ELF-MAP"));
    }
    let stack=base+USER_STACK;
    unsafe{tables.map_user(mapping(STACK,stack,TOP-STACK,true,false),stack,stack+TOP-STACK,false)}
        .unwrap_or_else(|_| fatal("RAR-PANIC:STACK-MAP"));
    let start=pool+BUFFER+2*PAGE;
    let mail=mapping(MAIL,start,MAIL_BYTES,true,false);
    if matches!(id,0|3) {
        unsafe{tables.map_user(mail,start,start+MAIL_BYTES,false)}
    }else{
        unsafe{tables.map(mail,start,start+MAIL_BYTES)}
    }.unwrap_or_else(|_|fatal("RAR-PANIC:MAIL-MAP"));
    if id<=1 {
        let start=pool+SHARED;
        unsafe{tables.map_user(mapping(EXCHANGE,start,EXCHANGE_SIZE,true,false),start,start+EXCHANGE_SIZE,false)}
            .unwrap_or_else(|_|fatal("RAR-PANIC:TRANSFER-MAP"));
    }
    #[cfg(rar_compat)]
    if matches!(id,0|APP_SLOT) {
        let start=root(pool,APP_SLOT)+SHARED;
        assert!(SHARED+APP_BYTES<=BUFFER);
        unsafe{tables.map_user(mapping(APP_EXCHANGE,start,APP_BYTES,true,false),start,start+APP_BYTES,false)}
            .unwrap_or_else(|_|fatal("RAR-PANIC:APP-MAP"));
    }
    if id==1 {
        let start=pool+BUFFER;
        unsafe{tables.map_user(mapping(SECTOR,start,PAGE,true,false),start,start+PAGE,false)}
            .unwrap_or_else(|_|fatal("RAR-PANIC:SECTOR-MAP"));
    }
    if id==0 {
        unsafe{tables.map_user(mapping(FRAMEBUFFER,hw.framebuffer,hw.framebuffer_bytes,true,false),
                               hw.framebuffer,hw.framebuffer+hw.framebuffer_bytes,true)}
            .unwrap_or_else(|_|fatal("RAR-PANIC:DISPLAY-MAP"));
    }
    // Empty FXSAVE, SysV entry alignment and a synthetic zero return address.
    let saved=base+KERNEL_TOP-SAVE;
    unsafe {
        (saved as *mut u16).write(0x37f);
        ((saved+24) as *mut u32).write(0x1f80);
        ((saved+512) as *mut arch::Trap).write(arch::Trap{rip:image.entry,rdi:id as u64,
            rsp:TOP-8,..arch::Trap::EMPTY});
    }
}

/// SAFETY: single invocation after successful UEFI exit and timer self-test.
pub unsafe fn start(info:&boot::BootInfo)->! {
    if info.arena<0x2000000 || info.platform.image_base<0x2000000 ||
        mem::size_of::<arch::Trap>()!=208 || POOL+STRIDE*TASKS as u64>boot::ARENA_PAGES as u64*PAGE {
        fatal("RAR-PANIC:LAYOUT");
    }
    let images=shared::Images::parse(PROGRAM,WORKER,PAD,62).unwrap_or_else(|_|fatal("RAR-PANIC:ELF"));
    let pool=info.arena+POOL;
    let mut bootstrap=unsafe{Tables::resume(info.arena,info.table_used)};
    for id in 0..TASKS {
        let (program,image)=images.task(id);
        unsafe{prepare(info,program,image,id);}
        for offset in (IMAGE..USER_STACK+TOP-STACK).step_by(PAGE as usize) {
            unsafe{bootstrap.unmap(root(pool,id)+offset)}
                .unwrap_or_else(|_|fatal("RAR-PANIC:RETIRE"));
        }
    }
    for offset in (SHARED..BUFFER+2*PAGE+MAIL_BYTES).step_by(PAGE as usize) {
        unsafe{bootstrap.unmap(pool+offset)}.unwrap_or_else(|_|fatal("RAR-PANIC:TRANSFER-RETIRE"));
    }
    #[cfg(rar_compat)]
    for offset in (SHARED..SHARED+APP_BYTES).step_by(PAGE as usize){
        unsafe{bootstrap.unmap(root(pool,APP_SLOT)+offset)}
            .unwrap_or_else(|_|fatal("RAR-PANIC:APP-RETIRE"));
    }
    // No bootstrap writable executable aliases remain. Never re-enter it.
    unsafe{
        ptr::addr_of_mut!(STATE).write(Some(Runtime{pool,cpu:Scheduler::new(),images,io:Hardware::new(info.platform)}));
        arch::install(info.arena);
        out(0x3f6,2); // nIEN, primary data disk only
    }
    record("RAR-ADAPTIVE:X86-64");
    unsafe{arch::activate(pool,pool+KERNEL_TOP); arch::first(pool+KERNEL_TOP-SAVE)}
}

/// Called only by the existing IF=0 Platform interrupt entry. RSP0 is fixed per
/// slot and no kernel state reference is live across the final assembly return.
pub extern "sysv64" fn trap(frame:*mut arch::Trap,saved:u64)->u64 {
    let r=unsafe{(&mut *ptr::addr_of_mut!(STATE)).as_mut().unwrap()};
    let id=r.cpu.current;
    let top=root(r.pool,id)+KERNEL_TOP;
    if saved!=top-SAVE || frame as u64!=saved+512 {fatal("RAR-PANIC:TRAP-STACK");}
    let f=unsafe{&mut *frame};
    if f.cs!=0x1b || f.ss!=0x23 {fatal("RAR-PANIC:TRAP-ORIGIN");}
    let valid=r.images.x86_frame(id,f.rip,f.rsp,[f.ds,f.es,f.fs,f.gs]);
    #[cfg(any(rar_compat,rar_pad))]
    if valid {r.cpu.sample(f.rsp);}
    let mut reschedule=true;
    match f.vector {
        32 => { unsafe{out(0x20,0x20);} r.cpu.interrupt(); }
        128 if !valid => (),
        128 => {
            reschedule=matches!(f.rax,YIELD|EXIT|PARK);
            f.rax=r.cpu.call(f.rax,f.rdi,f.rsi,&mut r.io);
        }
        2|8|18 => fatal("RAR-PANIC:CPU"),
        0..=31 => {
            let address:u64;
            unsafe {asm!("mov {},cr2",out(reg)address,options(nostack));}
            if id==2 && f.vector==14 && f.error==4 && address==TOP {
                record("RAR-ISOLATION:STACK-GUARD");
            } else if cfg!(rar_compat)&&id==APP_SLOT&&f.vector==14&&f.error==4&&address==EXCHANGE{
                record("RAR-ISOLATION:APP-STORAGE");
            } else if cfg!(rar_pad)&&id==PAD_SLOT&&f.vector==14&&f.error==4&&address==FRAMEBUFFER{
                record("RAR-ISOLATION:NATIVE-DISPLAY");
            } else {record("RAR-PANIC:APP-FAULT");}
            r.cpu.retire();
        }
        _ => fatal("RAR-PANIC:VECTOR"),
    }
    if !valid {r.cpu.retire();}
    f.flags=(f.flags&0xcd5)|0x202;
    #[cfg(rar_compat)]
    if matches!(id,0|shared::APP_SLOT)&&!r.cpu.alive(id){
        // SAFETY: only the two endpoint roots map this fixed RW/NX span.
        // The retiring endpoint is still current and interrupts are masked.
        for offset in (0..APP_BYTES).step_by(8){
            unsafe{((APP_EXCHANGE+offset) as *mut u64).write_volatile(0);}
        }
    }
    r.cpu.reconcile(&mut r.io);
    if !reschedule {return saved;}
    let next=loop{
        if let Some(task)=r.cpu.next(){break task;}
        if !r.cpu.running(){
            loop{unsafe{asm!("hlt",options(nostack));}}
        }
        // Only IRQ0 is unmasked. The dedicated CPL0 timer stub sends EOI
        // without entering Rust. The STI shadow closes the check/sleep race.
        unsafe{asm!("sti","hlt","cli");}
        r.cpu.idle_tick();
        r.cpu.reconcile(&mut r.io);
    };
    let base=root(r.pool,next);
    unsafe{arch::activate(base,base+KERNEL_TOP);}
    base+KERNEL_TOP-SAVE
}
