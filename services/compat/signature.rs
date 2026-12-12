//! Public-input RSA verification for an explicitly pinned application
//! certificate. No secret-key API, chain building or trust on first use.
#![forbid(unsafe_code)]
use super::{Digest, Error, Result, digest, limit, read::Reader, require};

const N: usize = 64;
type Integer = [u32; N];

fn decode(bytes: &[u8; 256]) -> Integer {
    core::array::from_fn(|i| {
        let end = 256 - 4 * i;
        u32::from_be_bytes(bytes[end - 4..end].try_into().unwrap())
    })
}
fn less(a: &Integer, b: &Integer) -> bool {
    a.iter().rev().cmp(b.iter().rev()).is_lt()
}
fn reduce(a: &mut Integer, high: u32, n: &Integer) {
    // Input < 2n. At most one subtraction, with an extra carry bit.
    if high == 0 && less(a, n) {
        return;
    }
    let mut borrow = 0u64;
    for (d, &m) in a.iter_mut().zip(n) {
        let value = (1u64 << 32) + u64::from(*d) - u64::from(m) - borrow;
        *d = value as u32;
        borrow = 1 - (value >> 32);
    }
    debug_assert_eq!(borrow, u64::from(high));
}
fn scaled(mut x: Integer, n: &Integer) -> Integer {
    for _ in 0..2048 {
        let mut carry = 0;
        for v in &mut x {
            let bit = *v >> 31;
            *v = (*v << 1) | carry;
            carry = bit;
        }
        reduce(&mut x, carry, n);
    }
    x
}

fn add_row(t: &mut [u32], word: u32, b: &Integer) {
    let mut carry = 0u64;
    for (v, &m) in t.iter_mut().zip(b) {
        // (B-1)^2 + (B-1) + (B-1) = B^2-1 for B=2^32.
        let p = u64::from(word) * u64::from(m) + u64::from(*v) + carry;
        *v = p as u32;
        carry = p >> 32;
    }
    for v in &mut t[N..] {
        if carry == 0 {
            return;
        }
        let p = u64::from(*v) + carry;
        *v = p as u32;
        carry = p >> 32;
    }
    debug_assert_eq!(carry, 0);
}

fn montgomery(a: &Integer, b: &Integer, n: &Integer, factor: u32) -> Integer {
    let mut t = [0u32; 2 * N + 1];
    for (i, &v) in a.iter().enumerate() {
        add_row(&mut t[i..], v, b);
    }
    for i in 0..N {
        let q = t[i].wrapping_mul(factor);
        add_row(&mut t[i..], q, n);
        debug_assert_eq!(t[i], 0);
    }
    let mut out: Integer = t[N..N * 2].try_into().unwrap();
    reduce(&mut out, t[N * 2], n);
    out
}

fn public_operation(n: &Integer, signature: &[u8; 256]) -> Result<[u8; 256]> {
    let a = decode(signature);
    if n[0] & 1 == 0 || n[N - 1] >> 31 != 1 || !less(&a, n) {
        return Err(Error::Signature);
    }
    let mut inv = 1u32;
    for _ in 0..5 {
        inv = inv.wrapping_mul(2u32.wrapping_sub(n[0].wrapping_mul(inv)));
    }
    let factor = inv.wrapping_neg();
    let mut x = scaled(a, n);
    for _ in 0..16 {
        x = montgomery(&x, &x, n, factor);
    }
    // Multiplying by the unscaled signature both adds the last factor
    // and removes the Montgomery representation. e = 2^16+1.
    let plain = montgomery(&x, &a, n, factor);
    let mut bytes = [0; 256];
    for (word, chunk) in plain.iter().rev().zip(bytes.chunks_exact_mut(4)) {
        chunk.copy_from_slice(&word.to_be_bytes());
    }
    Ok(bytes)
}

/// The private test profile enrolls a leaf certificate by its DER digest.
/// The full certificate is checked again when opening each signed package.
pub struct Publisher<'a> {
    id: Digest,
    spki: &'a [u8],
    modulus: Integer,
}
impl<'a> Publisher<'a> {
    pub fn identity(&self) -> Digest {
        self.id
    }
    pub fn public_key(&self) -> &'a [u8] {
        self.spki
    }
    pub fn verify(&self, message: &[&[u8]], signature: &[u8]) -> Result<()> {
        let bytes = public_operation(
            &self.modulus,
            signature.try_into().map_err(|_| Error::Signature)?,
        )?;
        let mut expected = [0xff; 256];
        expected[..2].copy_from_slice(&[0, 1]);
        // Exact DER DigestInfo per RFC 8017. Reject shortened padding,
        // alternate algorithms, absent NULLs and extra suffix bytes.
        expected[204..224].copy_from_slice(&[
            0, 0x30, 0x31, 0x30, 0x0d, 0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 3, 4, 2, 1, 5, 0,
            4, 0x20,
        ]);
        expected[224..].copy_from_slice(&digest(message));
        if expected != bytes {
            return Err(Error::Signature);
        }
        Ok(())
    }

    pub fn open(certificate: &'a [u8], enrolled: &Digest) -> Result<Self> {
        limit((512..=4096).contains(&certificate.len()))?;
        let id = digest(&[certificate]);
        if id != *enrolled || id == [0; 32] {
            return Err(Error::Signature);
        }
        let mut outer = Reader(certificate);
        let mut body = Reader(der(&mut outer, 0x30)?);
        outer.done()?;
        let tbs = body.0;
        let mut t = Reader(der(&mut body, 0x30)?);
        let signed = &tbs[..tbs.len() - body.len()];
        const ALG: &[u8] = &[6, 9, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 1, 1, 11, 5, 0];
        const KEY: &[u8] = &[6, 9, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 1, 1, 1, 5, 0];
        require(der(&mut body, 0x30)? == ALG)?;
        let sig = bits(&mut body)?;
        body.done()?;
        require(der(&mut t, 0xa0)? == [2, 1, 2])?;
        let serial = positive(&mut t)?;
        require(serial.len() <= 20 && der(&mut t, 0x30)? == ALG)?;
        let issuer = der(&mut t, 0x30)?;
        let mut validity = Reader(der(&mut t, 0x30)?);
        for _ in 0..2 {
            let date = der(&mut validity, 0x17)?;
            require(
                date.len() == 13 && date[12] == b'Z' && date[..12].iter().all(u8::is_ascii_digit),
            )?;
        }
        validity.done()?;
        let subject = der(&mut t, 0x30)?;
        require(issuer == subject && !subject.is_empty())?;
        let spki = t.0;
        let mut key = Reader(der(&mut t, 0x30)?);
        let spki = &spki[..spki.len() - t.len()];
        // No CA extensions, external chain, alternate ID or inherited trust.
        t.done()?;
        require(der(&mut key, 0x30)? == KEY)?;
        let mut encoded = Reader(bits(&mut key)?);
        key.done()?;
        let mut rsa = Reader(der(&mut encoded, 0x30)?);
        encoded.done()?;
        let modulus = decode(
            positive(&mut rsa)?
                .try_into()
                .map_err(|_| Error::Unsupported)?,
        );
        require(positive(&mut rsa)? == [1, 0, 1])?;
        rsa.done()?;
        let publisher = Self { id, spki, modulus };
        publisher.verify(&[signed], sig)?;
        Ok(publisher)
    }
}

fn der<'a>(r: &mut Reader<'a>, tag: u8) -> Result<&'a [u8]> {
    require(r.byte()? == tag)?;
    let length = match r.byte()? {
        v @ 0..=127 => usize::from(v),
        0x81 => {
            let n = usize::from(r.byte()?);
            require(n >= 128)?;
            n
        }
        0x82 => {
            let n = usize::from(r.byte()?) * 256 + usize::from(r.byte()?);
            require(n >= 256)?;
            n
        }
        _ => return Err(Error::Format),
    };
    r.take(length)
}
fn bits<'a>(r: &mut Reader<'a>) -> Result<&'a [u8]> {
    let data = der(r, 3)?;
    require(data.first() == Some(&0))?;
    Ok(&data[1..])
}
fn positive<'a>(r: &mut Reader<'a>) -> Result<&'a [u8]> {
    let n = der(r, 2)?;
    require(!n.is_empty() && n[0] < 0x80)?;
    if n[0] != 0 {
        return Ok(n);
    }
    require(n.len() >= 2 && n[1] >= 0x80)?;
    Ok(&n[1..])
}
