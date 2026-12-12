//! Raw RFC 1951 decoder. A length from an archive cannot allocate memory.
//! Decode one exact stream into the caller's exact bounded output slice.
#![forbid(unsafe_code)]
use super::{Error, Result, limit, require};

struct Bits<'a> {
    src: &'a [u8],
    pos: usize,
}
impl Bits<'_> {
    fn read(&mut self, n: usize) -> Result<usize> {
        debug_assert!(n <= 16);
        let start = self.pos / 8;
        if n == 0 {
            return Ok(0);
        }
        if self.pos + n > self.src.len() * 8 {
            return Err(Error::Bounds);
        }
        let mut value = 0usize;
        for (i, &byte) in self.src[start..].iter().take(3).enumerate() {
            value |= usize::from(byte) << (8 * i);
        }
        let shift = self.pos % 8;
        self.pos += n;
        Ok((value >> shift) & ((1 << n) - 1))
    }
    fn align(&mut self) {
        self.pos = self.pos.div_ceil(8) * 8;
    }
}

struct Codes {
    count: [u16; 16],
    sorted: [u16; 288],
    longest: usize,
}
impl Codes {
    fn new(lengths: &[u8], alphabet: bool) -> Result<Self> {
        require(lengths.len() <= 288)?;
        let mut h = Self {
            count: [0; 16],
            sorted: [0; 288],
            longest: 0,
        };
        for &n in lengths {
            let n = usize::from(n);
            require(n <= 15)?;
            if n > 0 {
                h.count[n] += 1;
                h.longest = h.longest.max(n);
            }
        }
        let mut left = 1usize;
        let mut rank = [0usize; 16];
        for i in 1..=h.longest {
            left = (left * 2)
                .checked_sub(h.count[i] as usize)
                .ok_or(Error::Format)?;
            rank[i] = rank[i - 1] + h.count[i - 1] as usize;
        }
        // Code-length alphabet must be complete. A singleton length-1
        // tree and an unused distance alphabet are the only exceptions.
        require(left == 0 || (!alphabet && h.longest <= 1))?;
        for (symbol, &len) in lengths.iter().enumerate() {
            if len != 0 {
                let pos = &mut rank[len as usize];
                h.sorted[*pos] = symbol as u16;
                *pos += 1;
            }
        }
        Ok(h)
    }
    fn symbol(&self, b: &mut Bits<'_>) -> Result<usize> {
        let (mut code, mut first, mut start) = (0, 0, 0);
        for length in 1..=self.longest {
            code = (code << 1) | b.read(1)?;
            let n = self.count[length] as usize;
            if (first..first + n).contains(&code) {
                return Ok(self.sorted[start + code - first] as usize);
            }
            first = (first + n) << 1;
            start += n;
        }
        Err(Error::Format)
    }
}

fn dynamic(b: &mut Bits<'_>) -> Result<(Codes, Codes)> {
    const ORDER: [usize; 19] = [
        16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
    ];
    let lit = 257 + b.read(5)?;
    let dist = 1 + b.read(5)?;
    let codes = 4 + b.read(4)?;
    require(lit <= 286)?;
    let mut alphabet = [0u8; 19];
    for &i in &ORDER[..codes] {
        alphabet[i] = b.read(3)? as u8;
    }
    let tree = Codes::new(&alphabet, true)?;
    let mut lengths = [0u8; 318];
    let mut i = 0;
    while i < lit + dist {
        let (value, times) = match tree.symbol(b)? {
            v @ 0..=15 => (v as u8, 1),
            16 if i > 0 => (lengths[i - 1], 3 + b.read(2)?),
            17 => (0, 3 + b.read(3)?),
            18 => (0, 11 + b.read(7)?),
            _ => return Err(Error::Format),
        };
        require(times <= lit + dist - i)?;
        lengths[i..i + times].fill(value);
        i += times;
    }
    require(lengths[256] != 0)?;
    let distance = Codes::new(&lengths[lit..lit + dist], false)?;
    require(distance.longest > 0 || dist == 1)?;
    Ok((Codes::new(&lengths[..lit], false)?, distance))
}

fn fixed() -> Result<(Codes, Codes)> {
    let mut v = [8; 288];
    v[144..256].fill(9);
    v[256..280].fill(7);
    Ok((Codes::new(&v, false)?, Codes::new(&[5; 32], false)?))
}

fn compressed(
    b: &mut Bits<'_>,
    lit: &Codes,
    dist: &Codes,
    out: &mut [u8],
    at: &mut usize,
) -> Result<()> {
    const LENGTH: [usize; 29] = [
        3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115,
        131, 163, 195, 227, 258,
    ];
    const DIST: [usize; 30] = [
        1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
        2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
    ];
    loop {
        match lit.symbol(b)? {
            256 => return Ok(()),
            c @ 0..=255 => {
                *out.get_mut(*at).ok_or(Error::Bounds)? = c as u8;
                *at += 1;
            }
            code @ 257..=285 => {
                let i = code - 257;
                let extra = if i == 28 {
                    0
                } else {
                    (i / 4).saturating_sub(1)
                };
                let n = LENGTH[i] + b.read(extra)?;
                let k = dist.symbol(b)?;
                let distance =
                    *DIST.get(k).ok_or(Error::Format)? + b.read((k / 2).saturating_sub(1))?;
                require(distance <= *at)?;
                if n > out.len() - *at {
                    return Err(Error::Bounds);
                }
                // Backreferences can overlap, including distance one.
                for _ in 0..n {
                    out[*at] = out[*at - distance];
                    *at += 1;
                }
            }
            _ => return Err(Error::Format),
        }
    }
}

pub const MAX_BLOCKS: usize = 16384;
pub fn decode(src: &[u8], out: &mut [u8]) -> Result<()> {
    decode_bounded(src, out, &mut { MAX_BLOCKS })
}
pub(super) fn decode_bounded(src: &[u8], out: &mut [u8], available: &mut usize) -> Result<()> {
    limit(src.len() <= 4194304 && out.len() <= 4194304)?;
    let mut bits = Bits { src, pos: 0 };
    let mut at = 0;
    let mut fixed_tree = None;
    while *available != 0 {
        *available -= 1;
        let last = bits.read(1)? != 0;
        match bits.read(2)? {
            0 => {
                bits.align();
                let n = bits.read(16)?;
                require(bits.read(16)? ^ n == 0xffff)?;
                let pos = bits.pos / 8;
                if n > src.len() - pos || n > out.len() - at {
                    return Err(Error::Bounds);
                }
                out[at..at + n].copy_from_slice(&src[pos..pos + n]);
                bits.pos += n * 8;
                at += n;
            }
            1 => {
                if fixed_tree.is_none() {
                    fixed_tree = Some(fixed()?);
                }
                let (lit, dist) = fixed_tree.as_ref().ok_or(Error::State)?;
                compressed(&mut bits, lit, dist, out, &mut at)?;
            }
            2 => {
                let (lit, dist) = dynamic(&mut bits)?;
                compressed(&mut bits, &lit, &dist, out, &mut at)?;
            }
            _ => return Err(Error::Format),
        }
        if last {
            require(bits.pos.div_ceil(8) == src.len() && at == out.len())?;
            return Ok(());
        }
    }
    Err(Error::Budget)
}

const fn table() -> [u32; 256] {
    let mut t = [0; 256];
    let mut i = 0;
    while i < 256 {
        let mut x = i as u32;
        let mut j = 0;
        while j < 8 {
            x = if x & 1 != 0 {
                (x >> 1) ^ 0xedb88320
            } else {
                x >> 1
            };
            j += 1;
        }
        t[i] = x;
        i += 1;
    }
    t
}
pub fn crc(bytes: &[u8]) -> u32 {
    const T: [u32; 256] = table();
    !bytes
        .iter()
        .fold(!0u32, |x, &b| (x >> 8) ^ T[((x as u8) ^ b) as usize])
}
