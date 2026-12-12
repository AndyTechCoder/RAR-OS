//! All lengths refer to the current enclosing object.
#![forbid(unsafe_code)]
use super::{Error, Result, require};

pub fn region(bytes: &[u8], off: usize, len: usize) -> Result<&[u8]> {
    bytes
        .get(off..)
        .and_then(|tail| tail.get(..len))
        .ok_or(Error::Bounds)
}
pub fn fixed<const N: usize>(bytes: &[u8], off: usize) -> Result<&[u8; N]> {
    region(bytes, off, N)?.try_into().map_err(|_| Error::Bounds)
}
pub fn u16le(bytes: &[u8], off: usize) -> Result<u16> {
    Ok(u16::from_le_bytes(*fixed(bytes, off)?))
}
pub fn u32le(bytes: &[u8], off: usize) -> Result<u32> {
    Ok(u32::from_le_bytes(*fixed(bytes, off)?))
}
pub fn u64le(bytes: &[u8], off: usize) -> Result<u64> {
    Ok(u64::from_le_bytes(*fixed(bytes, off)?))
}
pub fn index(bytes: &[u8], off: usize) -> Result<usize> {
    Ok(u32le(bytes, off)? as usize)
}

#[derive(Clone, Copy)]
pub struct Reader<'a>(pub &'a [u8]);
impl<'a> Reader<'a> {
    pub fn len(&self) -> usize {
        self.0.len()
    }
    pub fn done(self) -> Result<()> {
        require(self.0.is_empty())
    }
    pub fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let head = self.0.get(..n).ok_or(Error::Bounds)?;
        self.0 = &self.0[n..];
        Ok(head)
    }
    pub fn byte(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }
    pub fn word(&mut self) -> Result<u32> {
        u32le(self.take(4)?, 0)
    }
    pub fn piece(&mut self) -> Result<&'a [u8]> {
        let n = self.word()? as usize;
        self.take(n)
    }
    pub fn sequence(&mut self) -> Result<Reader<'a>> {
        Ok(Reader(self.piece()?))
    }
    pub fn only(mut self) -> Result<&'a [u8]> {
        let inner = self.piece()?;
        self.done()?;
        Ok(inner)
    }
}
