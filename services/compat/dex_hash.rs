//! DEX legacy header checks only. SHA-1 is not a signing or trust mechanism.
#![forbid(unsafe_code)]
pub fn sha1(data: &[u8]) -> [u8; 20] {
    fn block(h: &mut [u32; 5], block: &[u8]) {
        let mut w = [0u32; 80];
        for (v, bytes) in w.iter_mut().zip(block.chunks_exact(4)) {
            *v = u32::from_be_bytes(bytes.try_into().unwrap());
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = *h;
        for (i, m) in w.into_iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | (!b & d), 0x5a827999),
                20..=39 => (b ^ c ^ d, 0x6ed9eba1),
                40..=59 => ((b & c) | (c & d) | (b & d), 0x8f1bbcdc),
                _ => (b ^ c ^ d, 0xca62c1d6),
            };
            let v = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(m);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = v;
        }
        for (i, v) in h.iter_mut().zip([a, b, c, d, e]) {
            *i = i.wrapping_add(v);
        }
    }
    let mut h = [0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476, 0xc3d2e1f0];
    let mut chunks = data.chunks_exact(64);
    for bytes in &mut chunks {
        block(&mut h, bytes);
    }
    let rest = chunks.remainder();
    let mut tail = [0; 128];
    let size = if rest.len() < 56 { 64 } else { 128 };
    tail[..rest.len()].copy_from_slice(rest);
    tail[rest.len()] = 128;
    tail[size - 8..size].copy_from_slice(&(data.len() as u64).wrapping_mul(8).to_be_bytes());
    for bytes in tail[..size].chunks_exact(64) {
        block(&mut h, bytes);
    }
    let mut out = [0; 20];
    for (bytes, v) in out.chunks_exact_mut(4).zip(h) {
        bytes.copy_from_slice(&v.to_be_bytes());
    }
    out
}

pub fn adler(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for piece in data.chunks(4096) {
        for &v in piece {
            a += u32::from(v);
            b += a;
        }
        a %= 65521;
        b %= 65521;
    }
    (b << 16) | a
}

#[cfg(test)]
mod tests {
    use super::super::bytes;
    use super::*;
    #[test]
    fn format_checksums() {
        for (s, expected) in [
            ("", "da39a3ee5e6b4b0d3255bfef95601890afd80709"),
            ("abc", "a9993e364706816aba3e25717850c26c9cd0d89d"),
            (
                "abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq",
                "84983e441c3bd26ebaae4aa1f95129e5e54670f1",
            ),
        ] {
            assert_eq!(sha1(s.as_bytes()).as_slice(), bytes(expected));
        }
        assert_eq!(
            sha1(&vec![b'a'; 1000000]).as_slice(),
            bytes("34aa973cd4c4daa4f61eeb2bdbad27316534016f")
        );
        assert_eq!(adler(b"Wikipedia"), 0x11e60398);
        let _ = adler(&vec![255; 1048576]);
    }
}
