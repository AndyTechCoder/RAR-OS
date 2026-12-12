//! Independent RAR executable. It receives an event number and returns
//! three words of typed state plus a stamped status, never a drawing.
#![no_std]
#![no_main]
#![deny(unsafe_op_in_unsafe_fn)]

pub mod calculator;
#[path = "../../sdk/adaptive/calculator.rs"]
pub mod calculator_api;
#[path = "../../sdk/adaptive/client.rs"]
pub mod client;
#[allow(unused_attributes)]
#[path = "../../core/adaptive/memory.rs"]
mod memory;
#[path = "../../sdk/adaptive/native.rs"]
pub mod native;

use native::{abi::*, call, exit, park};

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    exit()
}

fn receive() -> u32 {
    loop {
        match call(RECV, 0, 0) {
            RETRY => park(25),
            DEAD => exit(),
            word => return u32::try_from(word).unwrap(),
        }
    }
}

fn check(slot: u64) {
    // This exact executable also runs without the optional worker.
    assert!(matches!(slot, 4 | 5));
    for op in [
        INPUT,
        OUTPUT,
        DISPLAY,
        MODE,
        LIVE,
        IDLE,
        DISK,
        LINK,
        WIRE,
        STACK_SAMPLE,
    ] {
        assert_eq!(call(op, if op == OUTPUT { 65 } else { 0 }, 0), DENIED);
    }
    assert_eq!(call(CLOSE_NATIVE, slot, 0), DENIED);
    for target in [1, 2, 3, 4, 5, 6, u64::MAX] {
        assert_eq!(call(SEND, target, 42), DENIED);
        assert_eq!(call(RECV, target, 0), DENIED);
    }
    while call(PREEMPTIONS, 0, 0) == 0 {
        core::hint::spin_loop();
    }
    let response = receive().rotate_left(slot as u32) ^ 0x52415200;
    assert_eq!(call(SEND, 0, u64::from(response)), 0);
}

fn lab_finish() -> ! {
    // SAFETY: the test ends with a read of the unmapped display address.
    // No Rust pointer is created. Only the fixed lab controller requests
    // this test, after the last independent application action.
    #[cfg(target_arch = "aarch64")]
    unsafe {
        core::arch::asm!("ldr xzr, [{addr}]",addr=in(reg) FRAMEBUFFER);
    }
    #[cfg(target_arch = "x86_64")]
    unsafe {
        core::arch::asm!("mov rax, [{}]",in(reg) FRAMEBUFFER,out("rax") _);
    }
    exit()
}

#[unsafe(no_mangle)]
#[unsafe(link_section = ".entry")]
pub extern "C" fn _start(slot: u64) -> ! {
    use core::sync::atomic::{AtomicBool, Ordering};
    static STARTED: AtomicBool = AtomicBool::new(false);
    // A repeated entry cannot reset the sequence for a live port.
    if STARTED.swap(true, Ordering::Relaxed) {
        exit()
    }
    check(slot);
    let mut port = client::Server::default();
    let mut app = calculator::Machine::default();
    loop {
        let word = receive();
        if word == 0 {
            lab_finish();
        }
        let Ok(reply) = port.serve(word, |event| app.reply(event)) else {
            exit()
        };
        for word in reply {
            if call(SEND, 0, u64::from(word)) != 0 {
                exit();
            }
        }
    }
}
