//! Freestanding compiler support for adaptive images. Never use for MMIO.
//! Each access is volatile so LLVM cannot replace these loops with calls to
//! the very symbols they define. No references or slices into caller memory.
#![cfg_attr(not(test), no_std)]
#![deny(unsafe_op_in_unsafe_fn)]

use core::mem::MaybeUninit;
const WIDTH: usize = 8;
const MASK: usize = WIDTH - 1;

#[inline(always)]
unsafe fn transfer<T>(d: *mut u8, s: *const u8, at: usize) {
    // SAFETY: the caller selected a complete aligned block. Compiler copies
    // may include padding, or storage that has not been initialized at all.
    // No byte of the transferred representation is inspected. Read the whole
    // block before its write so a move needs no non-overlap assumption.
    unsafe {
        let v = s.add(at).cast::<MaybeUninit<T>>().read_volatile();
        d.add(at).cast::<MaybeUninit<T>>().write_volatile(v);
    }
}

#[inline(always)]
unsafe fn forward(d: *mut u8, s: *const u8, n: usize) {
    let mut i = 0;
    // Count groups before touching each span. Since i advances at most
    // n bytes, the word increment cannot wrap. Wrapping arithmetic here
    // keeps panic references out of compiler support with overflow checks.
    // SAFETY: both spans are valid for n bytes and the destination cannot
    // overwrite unread bytes of the source. Equal residues permit a shared
    // prefix, followed only by complete naturally aligned words.
    unsafe {
        if (d.addr() ^ s.addr()) & MASK == 0 {
            let prefix = d.addr().wrapping_neg() & MASK;
            while i < prefix.min(n) {
                transfer::<u8>(d, s, i);
                i += 1;
            }
            for _ in 0..n.saturating_sub(i) / WIDTH {
                transfer::<u64>(d, s, i);
                i = i.wrapping_add(WIDTH);
            }
        }
        while i < n {
            transfer::<u8>(d, s, i);
            i += 1;
        }
    }
}

/// # Safety
/// For nonzero n, d and s cover disjoint writable and readable allocations
/// or subspans of at least n bytes. All offsets must fit in isize.
#[cfg_attr(not(test), unsafe(no_mangle))]
pub unsafe extern "C" fn memcpy(d: *mut u8, s: *const u8, n: usize) -> *mut u8 {
    // SAFETY: disjoint spans by contract.
    unsafe {
        forward(d, s, n);
    }
    d
}

/// # Safety
/// As for memcpy, except that overlap is explicitly permitted.
#[cfg_attr(not(test), unsafe(no_mangle))]
pub unsafe extern "C" fn memmove(d: *mut u8, s: *const u8, n: usize) -> *mut u8 {
    if n == 0 || core::ptr::eq(d, s) {
        return d;
    }
    if d.addr() < s.addr() || d.addr() - s.addr() >= n {
        // SAFETY: disjoint spans or destination comes first.
        unsafe {
            forward(d, s, n);
        }
        return d;
    }
    let mut i = n;
    // SAFETY: the destination begins inside the source. Transfer from the
    // high end, peeling the tail before using aligned, in-bounds words.
    unsafe {
        if (d.addr() ^ s.addr()) & MASK == 0 {
            let tail = d.addr().wrapping_add(n) & MASK;
            let aligned = n.saturating_sub(tail);
            while i > aligned {
                i -= 1;
                transfer::<u8>(d, s, i);
            }
            while i >= WIDTH {
                i -= WIDTH;
                transfer::<u64>(d, s, i);
            }
        }
        while i > 0 {
            i -= 1;
            transfer::<u8>(d, s, i);
        }
    }
    d
}

/// # Safety
/// For nonzero n, d spans at least n writable bytes with valid offsets.
#[cfg_attr(not(test), unsafe(no_mangle))]
pub unsafe extern "C" fn memset(d: *mut u8, value: i32, n: usize) -> *mut u8 {
    let byte = value as u8;
    let repeated = u64::from(byte) * 0x0101_0101_0101_0101;
    let prefix = (d.addr().wrapping_neg() & MASK).min(n);
    let mut i = 0;
    // SAFETY: the first complete word begins at an aligned offset. The
    // short head and tail never touch bytes outside the given span.
    unsafe {
        while i < prefix {
            d.add(i).write_volatile(byte);
            i += 1;
        }
        for _ in 0..n.saturating_sub(i) / WIDTH {
            d.add(i).cast::<u64>().write_volatile(repeated);
            i = i.wrapping_add(WIDTH);
        }
        while i < n {
            d.add(i).write_volatile(byte);
            i += 1;
        }
    }
    d
}

/// # Safety
/// For nonzero n, a and b span at least n readable, initialized bytes.
/// Comparison may stop early. It is unsuitable for secrets.
#[cfg_attr(not(test), unsafe(no_mangle))]
pub unsafe extern "C" fn memcmp(a: *const u8, b: *const u8, n: usize) -> i32 {
    let mut i = 0;
    // SAFETY: only complete, aligned, initialized words may be compared.
    // On a mismatch the byte path determines order regardless of endianness.
    unsafe {
        if (a.addr() | b.addr()) & MASK == 0 {
            for _ in 0..n.saturating_sub(i) / WIDTH {
                let x = a.add(i).cast::<u64>().read_volatile();
                let y = b.add(i).cast::<u64>().read_volatile();
                if x != y {
                    break;
                }
                i = i.wrapping_add(WIDTH);
            }
        }
        while i < n {
            let x = a.add(i).read_volatile();
            let y = b.add(i).read_volatile();
            if x != y {
                return i32::from(x) - i32::from(y);
            }
            i += 1;
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    #[repr(align(16))]
    #[derive(Clone)]
    struct Bytes([u8; 160]);

    fn data() -> Bytes {
        Bytes(core::array::from_fn(|i| (i * 97 + 71) as u8))
    }

    #[test]
    fn all_alignments_copy_compare_and_set_with_canaries() {
        let src = data();
        for d in 8..16 {
            for s in 8..16 {
                for n in 0..=101 {
                    let mut output = Bytes([0xa5; 160]);
                    let mut expected = output.clone();
                    expected.0[d..d + n].copy_from_slice(&src.0[s..s + n]);
                    // SAFETY: n plus either offset is below 160. Separate
                    // arrays. End canaries are included in the comparison.
                    unsafe {
                        let dst = output.0.as_mut_ptr().add(d);
                        let input = src.0.as_ptr().add(s);
                        assert_eq!(memcpy(dst, input, n), dst);
                        assert_eq!(memcmp(dst, input, n), 0);
                    }
                    assert_eq!(output.0, expected.0);
                    for value in [0, -1, 0x12345, -130] {
                        expected.0[d..d + n].fill(value as u8);
                        unsafe {
                            let dst = output.0.as_mut_ptr().add(d);
                            assert_eq!(memset(dst, value, n), dst);
                        }
                        assert_eq!(output.0, expected.0);
                    }
                }
            }
        }
    }

    #[test]
    fn overlapping_moves_both_directions_and_equal_are_exact() {
        let src = data();
        for s in 1..=34 {
            for d in 1..=34 {
                for n in 0..=101 {
                    let mut output = src.clone();
                    let mut expected = src.clone();
                    expected.0.copy_within(s..s + n, d);
                    // SAFETY: all ranges are within the same 160-byte array.
                    unsafe {
                        let p = output.0.as_mut_ptr();
                        assert_eq!(memmove(p.add(d), p.add(s), n), p.add(d));
                    }
                    assert_eq!(output.0, expected.0, "{s} -> {d}, {n}");
                }
            }
        }
    }

    #[test]
    fn compare_first_difference_in_memory_order() {
        let a = data();
        for at in 0..150 {
            let mut b = a.clone();
            b.0[at] ^= 255;
            b.0[at + 1] ^= 255;
            let first = i32::from(a.0[at]) - i32::from(b.0[at]);
            // SAFETY: at, at+1 and the full prefix are initialized.
            unsafe {
                assert_eq!(memcmp(a.0.as_ptr(), b.0.as_ptr(), at), 0);
                assert_eq!(memcmp(a.0.as_ptr(), b.0.as_ptr(), 160), first);
                assert_eq!(memcmp(b.0.as_ptr(), a.0.as_ptr(), 160), -first);
            }
        }
    }

    #[test]
    fn zero_size_and_partially_initialized_storage() {
        let p = core::ptr::null_mut();
        // SAFETY: the zero-size operations cannot dereference either pointer.
        unsafe {
            assert_eq!(memset(p, 1, 0), p);
            assert_eq!(memcpy(p, p, 0), p);
            assert_eq!(memmove(p, p, 0), p);
            assert_eq!(memcmp(p, p, 0), 0);
        }
        let mut src = [MaybeUninit::<u64>::uninit(); 4];
        src[1].write(123);
        let mut dst = [MaybeUninit::<u64>::uninit(); 4];
        // SAFETY: all regions are in bounds. Only inspect the initialized
        // word, first after a disjoint copy and then after an overlapping move.
        unsafe {
            let d = dst.as_mut_ptr().cast::<u8>();
            memcpy(d, src.as_ptr().cast(), 32);
            assert_eq!(d.add(8).cast::<u64>().read(), 123);
            memmove(d.add(8), d, 24);
            assert_eq!(dst[2].assume_init(), 123);
        }
    }
}
