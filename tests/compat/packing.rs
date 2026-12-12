//! Original freestanding Packing List. This ELF has a conventional Linux ABI
//! and no RAR dependencies. Its only execution environment here is the checked
//! software CPU. The UI adapter never supplies the list logic.
#![no_std]
#![deny(unsafe_op_in_unsafe_fn)]
use core::arch::{asm, global_asm};

// SAFETY: the initial stack has argc first and is 16-byte aligned. The
// only call uses the C ABI and exit consumes the returned status.
#[cfg(target_arch = "x86_64")]
global_asm!(
    ".section .text.entry,\"ax\",@progbits",
    ".global _start",
    "_start:",
    "mov rdi, [rsp]",
    "call packing",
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
    "bl packing",
    "mov w8, #93",
    "svc #0",
    "brk #0",
);

// SAFETY: callers must keep spans alive and exclusively borrow any output.
// Use only synchronous calls. The ABI cannot retain the buffers.
#[inline(always)]
unsafe fn syscall<const X: usize, const A: usize>(
    fd: isize,
    a: usize,
    b: usize,
    c: usize,
) -> isize {
    let n;
    unsafe {
        #[cfg(target_arch = "x86_64")]
        asm!("mov eax, {id}", "syscall", id=const X, in("rdi") fd,
            in("rsi") a, in("rdx") b, in("r10") c, lateout("rax") n,
            lateout("rcx") _, lateout("r11") _, options(nostack));
        #[cfg(target_arch = "aarch64")]
        asm!("mov w8, #{id}", "svc #0", id=const A, inlateout("x0") fd => n,
            in("x1") a, in("x2") b, in("x3") c, lateout("x8") _, options(nostack));
    }
    n
}

#[inline(never)]
fn read(fd: isize, dst: &mut [u8]) -> Option<usize> {
    // SAFETY: the exclusive destination is valid for dst.len() bytes.
    let n = unsafe { syscall::<0, 63>(fd, dst.as_mut_ptr() as usize, dst.len(), 0) };
    (n as usize <= dst.len()).then_some(n as usize)
}

#[inline(never)]
fn write(fd: isize, mut data: &[u8]) -> bool {
    while !data.is_empty() {
        // SAFETY: data is a live slice over the unwritten suffix only.
        let n = unsafe { syscall::<1, 64>(fd, data.as_ptr() as usize, data.len(), 0) };
        if n <= 0 {
            return false;
        }
        let Some(rest) = data.get(n as usize..) else {
            return false;
        };
        data = rest;
    }
    true
}

#[inline(never)]
fn open(flags: usize) -> isize {
    // SAFETY: fixed, static, NUL-terminated relative name. No search path.
    unsafe { syscall::<257, 56>(-100, c"packing.txt".as_ptr() as usize, flags, 0o600) }
}

#[inline(never)]
fn close(fd: isize) -> bool {
    // SAFETY: scalar argument, descriptor consumed once.
    unsafe { syscall::<3, 57>(fd, 0, 0, 0) == 0 }
}

const SIZE: usize = 125;
const PROMPT: &[u8] = b"toggle N  name N TEXT  show  quit\n> ";
const INVALID: &[u8] = b"Invalid command\n";
const THIRD: &[u8; 32] = if cfg!(version2) {
    b"Bottle                          "
} else {
    b"Water                           "
};

const fn initial() -> [u8; SIZE] {
    let mut file = *b"Packing\n1 [ ] Passport                        \n2 [ ] Charger                         \n3 [ ]                                 \n";
    let mut i = 0;
    while i < THIRD.len() {
        file[92 + i] = THIRD[i];
        i += 1;
    }
    file
}

static mut LIST: [u8; SIZE] = initial();
static mut BLOCK: [u8; 64] = [0; 64];
static mut LINE: [u8; 40] = [0; 40];

/// Check canonical UTF-8 directly, including the first and last scalars.
/// All multibyte sequences are consumed before any bytes are accepted.
#[inline(never)]
fn label(data: &[u8]) -> bool {
    if data.is_empty() || data.len() > 32 {
        return false;
    }
    let mut first = true;
    let mut blank = false;
    let mut bytes = data.iter();
    while let Some(&byte) = bytes.next() {
        let (mut code, count, min) = match byte {
            32..=126 => (byte as u32, 0, 32),
            194..=223 => ((byte & 31) as u32, 1, 160),
            224..=239 => ((byte & 15) as u32, 2, 2048),
            240..=244 => ((byte & 7) as u32, 3, 65536),
            _ => return false,
        };
        for _ in 0..count {
            let Some(&next) = bytes.next() else {
                return false;
            };
            if next & 0xc0 != 0x80 {
                return false;
            }
            code = (code << 6) | u32::from(next & 63);
        }
        if code < min
            || code > 0x10ffff
            || matches!(code, 0xd800..=0xdfff | 0x061c | 0x200e..=0x200f |
                0x2028..=0x202e | 0x2066..=0x2069 | 0xfeff)
        {
            return false;
        }
        blank = matches!(
            code,
            32 | 160 | 0x1680 | 0x2000..=0x200a | 0x202f | 0x205f | 0x3000
        );
        if blank && first {
            return false;
        }
        first = false;
    }
    !blank
}

#[inline(never)]
fn valid(list: &[u8; SIZE]) -> bool {
    if &list[..8] != b"Packing\n" {
        return false;
    }
    let (rows, _) = list[8..].as_chunks::<39>();
    for (row, digit) in rows.iter().zip(b"123") {
        if row[0] != *digit
            || row[1] != b' '
            || row[2] != b'['
            || !matches!(row[3], b' ' | b'x')
            || row[4] != b']'
            || row[5] != b' '
            || row[38] != b'\n'
        {
            return false;
        }
        let mut name = &row[6..38];
        while let [prev @ .., b' '] = name {
            name = prev;
        }
        if !label(name) {
            return false;
        }
    }
    true
}

#[inline(never)]
fn load(list: &mut [u8; SIZE]) -> bool {
    let fd = open(0);
    if fd < 0 {
        return fd == -2;
    }
    let mut rest = list.as_mut_slice();
    while !rest.is_empty() {
        let Some(n) = read(fd, rest) else { break };
        if n == 0 {
            break;
        }
        let Some(next) = rest.get_mut(n..) else {
            return false;
        };
        rest = next;
    }
    let complete = rest.is_empty() && read(fd, &mut [0u8]) == Some(0);
    close(fd) && complete && valid(list)
}

#[inline(never)]
fn save(list: &[u8; SIZE]) -> bool {
    let fd = open(66);
    if fd < 0 {
        return false;
    }
    // SAFETY: seek and sync have only scalar arguments. No truncation.
    let wrote = unsafe { syscall::<8, 62>(fd, 0, 0, 0) == 0 } && write(fd, list);
    let synced = wrote && unsafe { syscall::<74, 82>(fd, 0, 0, 0) == 0 };
    close(fd) && synced
}

enum Effect {
    Invalid,
    Same,
    Changed,
    Quit,
}

#[inline(never)]
fn command(list: &mut [u8; SIZE], line: &[u8]) -> Effect {
    let (index, name) = match line {
        b"quit" => return Effect::Quit,
        b"show" => return Effect::Same,
        [b't', b'o', b'g', b'g', b'l', b'e', b' ', n] => (*n, None),
        [b'n', b'a', b'm', b'e', b' ', n, b' ', text @ ..] if label(text) => (*n, Some(text)),
        _ => return Effect::Invalid,
    };
    let (rows, _) = list[8..].as_chunks_mut::<39>();
    let Some(row) = rows.get_mut(index.wrapping_sub(b'1') as usize) else {
        return Effect::Invalid;
    };
    if let Some(text) = name {
        let mut change = false;
        let mut data = text.iter();
        for dst in &mut row[6..38] {
            let byte = *data.next().unwrap_or(&b' ');
            change |= byte != *dst;
            *dst = byte;
        }
        if !change {
            return Effect::Same;
        }
    } else {
        row[3] ^= b' ' ^ b'x';
    }
    Effect::Changed
}

#[inline(never)]
fn show(list: &[u8; SIZE]) -> bool {
    write(1, list) && write(1, PROMPT)
}

/// # Safety
/// Called once at process startup. There must be no other thread or live
/// reference to LIST, BLOCK or LINE in this address space.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn packing(argc: usize) -> i32 {
    if argc != 1 {
        return 5;
    }
    // SAFETY: one entry into the only process thread. Nothing calls this
    // entry recursively. The three distinct, static arrays never alias.
    let (list, input, line) = unsafe {
        (
            &mut *(&raw mut LIST),
            &mut *(&raw mut BLOCK),
            &mut *(&raw mut LINE),
        )
    };
    if !load(list) {
        write(2, b"Cannot read list\n");
        return 3;
    }
    if !show(list) {
        return 5;
    }
    let mut used = 0usize;
    loop {
        let Some(n) = read(0, input) else { return 5 };
        if n == 0 {
            if used == 0 {
                return 0;
            }
            write(2, INVALID);
            return 2;
        }
        let Some(block) = input.get(..n) else {
            return 5;
        };
        for &byte in block {
            if byte != b'\n' {
                if let Some(dest) = line.get_mut(used) {
                    *dest = byte;
                    used = used.wrapping_add(1);
                }
                continue;
            }
            // Forty bytes is an overflow sentinel. No valid command can
            // exceed seven ASCII prefix bytes plus 32 UTF-8 label bytes.
            let Some(complete) = line.get(..used) else {
                return 5;
            };
            match command(list, complete) {
                Effect::Quit => return 0,
                Effect::Invalid if !write(2, INVALID) => return 5,
                Effect::Changed if !save(list) => {
                    write(2, b"Cannot save list\n");
                    return 4;
                }
                _ => (),
            }
            used = 0;
            if !show(list) {
                return 5;
            }
        }
    }
}
