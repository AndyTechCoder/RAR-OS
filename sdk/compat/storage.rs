//! Canonical small private snapshots. No filesystem or cross-app name lookup.
#![forbid(unsafe_code)]
use super::types::{Error, Result, Text};

pub const FILES: usize = 4;
pub const CAPACITY: usize = 4096;
pub const NAME: usize = 48;
pub const SNAPSHOT: usize = 2 + FILES * (3 + NAME + CAPACITY);

pub fn valid(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= NAME
        && !name.starts_with('.')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

#[derive(Clone, Eq, PartialEq)]
pub struct File {
    name: Text<NAME>,
    bytes: [u8; CAPACITY],
    count: usize,
}
impl File {
    const EMPTY: Self = Self {
        name: Text::EMPTY,
        bytes: [0; CAPACITY],
        count: 0,
    };
    pub fn name(&self) -> &str {
        self.name.as_str()
    }
    pub fn data(&self) -> &[u8] {
        &self.bytes[..self.count]
    }
    pub fn truncate(&mut self) {
        self.bytes[..self.count].fill(0);
        self.count = 0;
    }
    pub fn write(&mut self, offset: usize, data: &[u8]) -> Result<()> {
        let end = offset
            .checked_add(data.len())
            .filter(|&i| i <= CAPACITY)
            .ok_or(Error::Bounds)?;
        if !data.is_empty() {
            self.bytes[offset..end].copy_from_slice(data);
            self.count = core::cmp::max(self.count, end);
        }
        Ok(())
    }
}

#[derive(Clone, Eq, PartialEq)]
pub struct Files {
    slots: [File; FILES],
    used: usize,
}
impl Files {
    pub const EMPTY: Self = Self {
        slots: [File::EMPTY; FILES],
        used: 0,
    };
    pub fn clear(&mut self) {
        for v in &mut self.slots[..self.used] {
            v.truncate();
            v.name.clear();
        }
        self.used = 0;
    }
    pub fn len(&self) -> usize {
        self.used
    }
    pub fn is_empty(&self) -> bool {
        self.used == 0
    }
    pub fn find(&self, name: &str) -> Option<usize> {
        self.slots[..self.used]
            .iter()
            .position(|f| f.name() == name)
    }
    pub fn open(&self, i: usize) -> Result<&File> {
        self.slots[..self.used].get(i).ok_or(Error::State)
    }
    pub fn edit(&mut self, i: usize) -> Result<&mut File> {
        self.slots[..self.used].get_mut(i).ok_or(Error::State)
    }
    pub fn create(&mut self, name: &str) -> Result<usize> {
        if !valid(name) || self.find(name).is_some() {
            return Err(Error::Format);
        }
        if self.used >= FILES {
            return Err(Error::Budget);
        }
        let index = self.used;
        self.slots[index].name = Text::new(name)?;
        self.used += 1;
        Ok(index)
    }
    pub fn replace(&mut self, name: &str, data: &[u8]) -> Result<()> {
        if data.len() > CAPACITY {
            return Err(Error::Bounds);
        }
        let id = match self.find(name) {
            Some(i) => i,
            None => self.create(name)?,
        };
        let file = self.edit(id)?;
        file.truncate();
        file.write(0, data)
    }
    pub fn length(&self) -> usize {
        self.slots[..self.used]
            .iter()
            .fold(2, |n, f| n + 3 + f.name.len() + f.count)
    }
    pub fn encode(&self, out: &mut [u8]) -> Result<usize> {
        if out.len() < self.length() {
            return Err(Error::Bounds);
        }
        let mut i = 2;
        out[..2].copy_from_slice(&(self.used as u16).to_le_bytes());
        for f in &self.slots[..self.used] {
            out[i] = f.name.len() as u8;
            out[i + 1..i + 3].copy_from_slice(&(f.count as u16).to_le_bytes());
            i += 3;
            for field in [f.name.as_bytes(), f.data()] {
                out[i..i + field.len()].copy_from_slice(field);
                i += field.len();
            }
        }
        Ok(i)
    }
    pub fn decode(raw: &[u8]) -> Result<Self> {
        if raw.len() < 2 || raw.len() > SNAPSHOT {
            return Err(Error::Bounds);
        }
        let n = usize::from(u16::from_le_bytes([raw[0], raw[1]]));
        if n > FILES {
            return Err(Error::Budget);
        }
        let mut value = Self::EMPTY;
        let mut i = 2;
        for _ in 0..n {
            let h = raw.get(i..i + 3).ok_or(Error::Bounds)?;
            let size = usize::from(u16::from_le_bytes([h[1], h[2]]));
            i += 3;
            let next = i + usize::from(h[0]);
            let name = core::str::from_utf8(raw.get(i..next).ok_or(Error::Bounds)?)
                .map_err(|_| Error::Format)?;
            let slot = value.create(name)?;
            value
                .edit(slot)?
                .write(0, raw.get(next..next + size).ok_or(Error::Bounds)?)?;
            i = next + size;
        }
        if i != raw.len() {
            return Err(Error::Format);
        }
        Ok(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn snapshots_reject_truncation_aliases_and_overflow() {
        let mut s = Files::EMPTY;
        for name in [
            "", "..", ".", "/test", "one/two", "e\\f", ".hidden", " x", "➔", "a\0b",
        ] {
            assert!(s.create(name).is_err());
        }
        let id = s.create("Day.txt").unwrap();
        s.edit(id).unwrap().write(7, b"hi").unwrap();
        assert_eq!(s.open(id).unwrap().data(), b"\0\0\0\0\0\0\0hi");
        s.create("B").unwrap();
        assert!(s.create("B").is_err());
        let mut bytes = [0; SNAPSHOT];
        let n = s.encode(&mut bytes).unwrap();
        for end in 0..n {
            assert!(Files::decode(&bytes[..end]).is_err());
        }
        assert!(Files::decode(&bytes[..n + 1]).is_err());
        assert!(Files::decode(&bytes[..n]).unwrap() == s);
        assert!(Files::decode(&[2, 0, 1, 0, 0, b'A', 1, 0, 0, b'A']).is_err());
        assert!(s.edit(0).unwrap().write(usize::MAX, &[1]).is_err());
        assert!(s.replace("other", &[0; CAPACITY + 1]).is_err());
        assert_eq!(s.len(), 2);
        s.replace("Day.txt", b"x").unwrap();
        s.edit(0).unwrap().write(5, b"z").unwrap();
        assert_eq!(s.open(0).unwrap().data(), b"x\0\0\0\0z");
        s.clear();
        assert!(s == Files::EMPTY);
    }
}
