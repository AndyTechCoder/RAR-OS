//! Same native RAR application source on both virtual boards.
#![no_std]
#![no_main]
#![deny(unsafe_op_in_unsafe_fn)]
#[allow(unused_attributes)]
#[path="../../core/adaptive/memory.rs"] mod memory;
#[path="../../sdk/adaptive/native.rs"] pub mod native;
#[allow(dead_code,unused_attributes)]
#[path="../../services/adaptive/lib.rs"] mod services;
#[cfg(target_arch="x86_64")]
#[allow(dead_code)]
#[path="../../services/modern/pio.rs"] mod pio;
#[cfg(target_arch="x86_64")]
#[allow(dead_code)]
#[path="../../services/modern/vault.rs"] mod vault;
#[cfg(target_arch="x86_64")]
pub use services::{sha256,aead as chacha20poly1305};
#[allow(dead_code,unused_attributes)]
#[path="../../services/connected/lib.rs"] pub mod connected;
pub use connected::wire as network;
#[cfg(target_arch="x86_64")]
#[allow(dead_code)]
#[path="../../services/expansion/ne2k.rs"] mod ne2k;
#[cfg(rar_compat)]
pub use services::tree;
#[cfg(rar_compat)]
#[path="../../sdk/compat/mod.rs"] pub mod contract;
#[cfg(rar_compat)]
#[path="../../sdk/adaptive/mailport.rs"] pub mod mailport;
#[cfg(rar_compat)]
#[path="../../tests/compat/monitor.rs"] pub mod monitor;
#[cfg(rar_compat)]
#[path="../../services/adaptive/appdata.rs"] pub mod appdata;
#[cfg(rar_compat)]
#[path="../../services/adaptive/catalog.rs"] pub mod catalog;
#[cfg(rar_compat)]
#[path="../../services/adaptive/library.rs"] pub mod library;
#[cfg(rar_compat)]
#[path="../../services/adaptive/portal.rs"] pub mod portal;
#[cfg(rar_compat)]
#[path="../../services/adaptive/surface.rs"] pub mod surface;
#[cfg(rar_compat)]
#[path="../../services/adaptive/appview.rs"] pub mod appview;
#[cfg(rar_compat)]
#[path="../../services/adaptive/drawer.rs"] pub mod drawer;
#[cfg(rar_compat)]
#[path="../../services/adaptive/launch.rs"] pub mod launch;
#[cfg(rar_compat)]
mod optional;
#[cfg(rar_pad)] mod pad;
mod nic;
mod peer;
mod storage;
mod video;
use native::{abi::*,call,exit,line,read,ticks,yield_now};

#[panic_handler]
fn panic(_: &core::panic::PanicInfo)->! {
    line(b"RAR-PANIC:USER");
    exit()
}

fn worker(id:u64)->! {
    // All workers must be unable to name the display or consume shell input.
    #[cfg(rar_seat)]
    for op in 0..=3{assert_eq!(call(SEAT,op,0),DENIED);}
    assert_eq!(call(DISPLAY,0,0),DENIED);
    assert_eq!(call(MODE,320,0),DENIED);
    assert_eq!(call(IDLE,0,0),DENIED);
    assert_eq!(call(INPUT,0,0),DENIED);
    assert_eq!(call(SEND,2,0),DENIED);
    if id==2 {
        // Deliberately read the exclusive, unmapped stack guard. An instruction
        // in assembly avoids asserting that this is a valid Rust pointer.
        #[cfg(target_arch="aarch64")]
        unsafe{core::arch::asm!("ldr xzr, [{addr}]",addr=in(reg)TOP);}
        #[cfg(target_arch="x86_64")]
        unsafe{core::arch::asm!("mov rax, [{}]",in(reg)TOP,out("rax")_);}
        loop {core::hint::spin_loop();}
    }
    // A compute-bound worker has to be interrupted at least once.
    while call(PREEMPTIONS,0,0)==0 {core::hint::spin_loop();}
    assert_eq!(call(LINK,1,0),DENIED);
    assert_eq!(call(WIRE,0,0),DENIED);
    loop {
        if let Ok(value)=u32::try_from(call(RECV,0,0)){
            let answer=value.rotate_left(id as u32)^0x52415200;
            assert_eq!(call(SEND,0,answer.into()),0);
            if id==1 {storage::service();}
            peer::worker();
        }
        native::park(25);
    }
}

fn probe(id:u64, value:u32)->bool {
    let deadline=ticks().saturating_add(250);
    if call(SEND,id,value.into())!=0 {return false;}
    loop {
        let result=call(RECV,id,0);
        let now=ticks();
        if now>=deadline {return false;}
        if result!=RETRY {
            return result==(value.rotate_left(id as u32)^0x52415200) as u64;
        }
        native::park((deadline-now).min(25));
    }
}

#[unsafe(no_mangle)]
#[unsafe(link_section=".entry")]
pub extern "C" fn _start(id:u64)->! {
    if id!=0 {worker(id);}
    let start=ticks();
    while call(LIVE,0,0)&4!=0 {assert!(ticks()-start<250);yield_now();}
    line(b"RAR-LAB:READY");
    let deadline=ticks()+1000;
    let mut text=*b"RAR-CHALLENGE:00000000";
    for b in &mut text[14..] {
        *b=read(deadline).unwrap();
        assert!(b.is_ascii_hexdigit());
    }
    assert_eq!(read(deadline),Some(b'\n'));
    let mode=read(deadline).unwrap();
    let value=u32::from_str_radix(core::str::from_utf8(&text[14..]).unwrap(),16).unwrap();
    assert!(probe(1,value));
    assert!(probe(3,!value));
    #[cfg(rar_compat)]
    assert!(probe(4,value^0xcafe4711));
    #[cfg(rar_pad)]
    pad::begin(probe(CALCULATOR,value^0x70616430));
    let live=call(LIVE,0,0);
    #[cfg(rar_pad)]
    let live=live&!(1<<CALCULATOR);
    assert_eq!(live,if cfg!(rar_compat){0b11011}else{0b1011});
    assert_eq!(call(SEND,2,0),DENIED);
    line(&text);
    line(b"RAR-APP:IPC-OK");
    #[cfg(rar_pad)]
    assert!(if cfg!(rar_compat){matches!(mode,b'E'|b'e')}else{mode==b'N'});
    #[cfg(all(rar_seat,not(rar_compat)))]
    assert!(matches!(mode,b'M'|b'm'));
    #[cfg(all(rar_seat,rar_compat))]
    assert!(matches!(mode,b'5'..=b'9'|b'0'|b'Y'|b'y'));
    match mode {
        #[cfg(all(rar_seat,not(rar_compat)))]
        b'M'=>video::seat::run(value),
        #[cfg(all(rar_seat,not(rar_compat)))]
        b'm'=>video::seat::reader(),
        #[cfg(all(rar_seat,rar_compat))]
        b'5'..=b'9'|b'0'|b'Y'|b'y'=>optional::session(mode,value),
        #[cfg(rar_compat)]
        b'G'|b'X'|b'g'|b'x'|b'E'|b'e'|b'I'|b'i'|b'K'|b'k'|b'F'|b'f'|b'O'|b'o'|b'Q'|b'q'|b'Z'|b'z'|b'C'|b'c'|b'S'|b's'|b'1'..=b'4'=>optional::session(mode,value),
        #[cfg(not(rar_compat))]
        b'N'=>video::continued(value),
        #[cfg(not(rar_compat))]
        b'U'=>peer::saved_note(value),
        b'B'=>(),
        b'L'|b'H'|b'T'|b't'=>peer::journey(mode,value),
        b'W'=>video::journey(value),
        b'J'=>video::session(value),
        b'A'=>video::reopened(),
        b'P'|b'R'=>storage::journey(mode,&text[14..]),
        #[cfg(rar_interrupted)]
        b'D'|b'V'=>storage::recovery::journey(mode,&text[14..]),
        _=>panic!(),
    }
    line(b"RAR-LAB:COMPLETE");
    exit()
}
