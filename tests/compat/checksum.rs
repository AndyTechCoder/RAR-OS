//! Original freestanding Linux ABI test application. There is no RAR SDK,
//! operating system runtime, allocator, startup object or platform library.
//! Never run this executable on a host. Only the software CPU consumes it.
#![no_std]
#![deny(unsafe_op_in_unsafe_fn)]
use core::arch::{asm, global_asm};

// SAFETY: enter with the ABI's initial stack. Pass argc to an ordinary C
// function, return its status through exit, and never use a return address
// from the initial stack. Neither entry can fall through into other code.
#[cfg(target_arch = "x86_64")]
global_asm!(
    ".section .text.entry,\"ax\",@progbits",
    ".global _start",
    "_start:",
    "mov rdi, [rsp]",
    "call checksum",
    "mov edi, eax",
    "mov eax, 60",
    "syscall",
    "ud2",
);
#[cfg(target_arch = "aarch64")]
global_asm!(
    ".section .text.entry,\"ax\",%progbits",
    ".global _start",
    "_start:",
    "ldr x0, [sp]",
    "bl checksum",
    "mov w8, #93",
    "svc #0",
    "brk #0",
);

// SAFETY: the only input buffer is the private, exclusive BSS allocation
// below. Reads never exceed its capacity. A returned count is untrusted.
fn read_chunk() -> isize {
    let result: isize;
    let dst = &raw mut BLOCK;
    unsafe {
        #[cfg(target_arch = "x86_64")]
        asm!("mov eax, 0", "syscall", in("rdi") 0usize, in("rsi") dst, in("rdx") 32usize,
            lateout("rax") result, lateout("rcx") _, lateout("r11") _, options(nostack));
        #[cfg(target_arch = "aarch64")]
        asm!("mov w8, #63", "svc #0", inlateout("x0") 0usize => result,
            in("x1") dst, in("x2") 32usize, lateout("x8") _, options(nostack));
    }
    result
}

#[inline(never)]
fn write_all(fd: usize, data: &[u8]) -> bool {
    let mut ptr = data.as_ptr();
    let mut len = data.len();
    while len != 0 {
        let n: isize;
        // SAFETY: [ptr, ptr+len) is a suffix of a live byte slice. The
        // synchronous ABI reads it, returns a count or error, retains no
        // pointer and may clobber RCX/R11 in addition to the result.
        unsafe {
            #[cfg(target_arch = "x86_64")]
            asm!("mov eax, 1", "syscall", in("rdi") fd, in("rsi") ptr, in("rdx") len,
                lateout("rax") n, lateout("rcx") _, lateout("r11") _, options(nostack));
            #[cfg(target_arch = "aarch64")]
            asm!("mov w8, #64", "svc #0", inlateout("x0") fd => n, in("x1") ptr,
                in("x2") len, lateout("x8") _, options(nostack));
        }
        if n <= 0 || n as usize > len {
            return false;
        }
        ptr = ptr.wrapping_add(n as usize);
        len -= n as usize;
    }
    true
}

fn error(status: u32, text: &[u8]) -> u32 {
    if write_all(2, text) { status } else { 74 }
}

static mut BLOCK: [u8; 32] = [0; 32];
static mut BASIS: u32 = if cfg!(version2) { 0x1234_5678 } else { 0x811c_9dc5 };

// SAFETY: a single thread enters once from _start. No signal handlers or
// descendants exist. Raw volatile reads make the data and BSS test explicit.
#[unsafe(no_mangle)]
pub extern "C" fn checksum(argc: usize) -> u32 {
    let bytes = (&raw const BLOCK).cast::<u8>();
    if argc != 1 || unsafe { bytes.read_volatile() } != 0 {
        return error(70, b"Startup failed\n");
    }
    let mut hash = unsafe { (&raw const BASIS).read_volatile() };
    let mut count = 0u8;
    if !write_all(1, b"Text to check\n") {
        return error(74, b"Write failed\n");
    }
    'line: loop {
        match read_chunk() {
            0 => break,
            n @ 1..=32 => {
                for i in 0..n as usize {
                    // SAFETY: 0 <= i < n <= 32 and the read is complete.
                    let b = unsafe { bytes.add(i).read() };
                    if b == b'\n' {
                        break 'line;
                    }
                    let Some(next) = count.checked_add(1) else {
                        return error(65, b"Line exceeds 255 bytes\n");
                    };
                    hash = (hash ^ u32::from(b)).wrapping_mul(0x0100_0193);
                    count = next;
                }
            }
            _ => return error(74, b"Read failed\n"),
        }
    }
    let mut line = *b"00000000  000 bytes\n";
    for v in line[..8].iter_mut().rev() {
        *v = b"0123456789ABCDEF"[(hash & 15) as usize];
        hash >>= 4;
    }
    for v in line[10..13].iter_mut().rev() {
        *v = b'0' | (count % 10);
        count /= 10;
    }
    if write_all(1, &line) {
        0
    } else {
        error(74, b"Write failed\n")
    }
}
