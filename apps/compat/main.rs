//! Separate optional userspace image. No raw foreign instruction is ever
//! a branch destination, and only the RAR shell holds I/O capabilities.
#![no_std]
#![no_main]
#![deny(unsafe_op_in_unsafe_fn)]
mod agent;
#[allow(unused_attributes)]
#[path = "../../services/compat/lib.rs"]
pub mod contract;
mod installed;
#[path = "../../sdk/adaptive/mailport.rs"]
pub mod mailport;
#[allow(unused_attributes)]
#[path = "../../core/adaptive/memory.rs"]
mod memory;
#[path = "../../sdk/adaptive/native.rs"]
pub mod native;
use contract::protocol::{LIMIT, Link};
use native::{abi::*, call, exit};

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    exit()
}

static mut BUFFERS: agent::Buffers = agent::Buffers::EMPTY;
static mut PACKET_DATA: [u8; LIMIT] = [0; LIMIT];

fn probe() {
    #[cfg(rar_seat)]
    for op in 0..=3 {
        assert_eq!(call(SEAT, op, 0), DENIED);
    }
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
    for target in [1, 2, 3, 4, 5, u64::MAX] {
        assert_eq!(call(SEND, target, 1), DENIED);
        assert_eq!(call(RECV, target, 0), DENIED);
    }
    while call(PREEMPTIONS, 0, 0) == 0 {
        core::hint::spin_loop();
    }
    loop {
        match call(RECV, 0, 0) {
            RETRY => native::park(25),
            n => {
                let value = u32::try_from(n).unwrap();
                assert!(mailport::empty());
                assert_eq!(call(SEND, 0, (value.rotate_left(4) ^ 0x52415200).into()), 0);
                break;
            }
        }
    }
}
fn isolation() -> ! {
    mailport::mark();
    // SAFETY: intentionally fault on an unmapped RAR data page. The
    // instruction has no Rust pointer or destination usable on success.
    #[cfg(target_arch = "aarch64")]
    unsafe {
        core::arch::asm!("ldr xzr, [{addr}]",addr=in(reg)EXCHANGE);
    }
    #[cfg(target_arch = "x86_64")]
    unsafe {
        core::arch::asm!("mov rax, [{}]",in(reg)EXCHANGE,out("rax")_);
    }
    exit()
}
#[unsafe(no_mangle)]
#[unsafe(link_section = ".entry")]
pub extern "C" fn _start(id: u64) -> ! {
    assert_eq!(id, 4);
    probe();
    // SAFETY: single entry per boot. These are disjoint zeroed objects in
    // the worker's private RW/NX image. No second execution thread exists.
    let (buffers, scratch) = unsafe {
        (
            &mut *core::ptr::addr_of_mut!(BUFFERS),
            &mut *core::ptr::addr_of_mut!(PACKET_DATA),
        )
    };
    let mut link = Link::new(mailport::Mailport::worker(), scratch, false);
    loop {
        match agent::serve(&mut link, buffers) {
            Ok(agent::Step::Complete) => (),
            Ok(agent::Step::Isolation) => isolation(),
            Ok(agent::Step::Shutdown) => exit(),
            Err(_) => exit(),
        }
    }
}
