//! Synchronous private preference transactions. A commit publishes one
//! canonical replacement. No read, edit or notification repeats a commit.
#![forbid(unsafe_code)]
use super::{
    super::{
        Error, Result, Rights, Text, digest,
        read::{Reader, u16le},
        session::Session,
        storage::CAPACITY,
    },
    heap::Heap,
};
use core::fmt::Write;

const KEYS: usize = 16;
type Key = Text<64>;

#[derive(Clone, Copy, Eq, PartialEq, Debug)]
pub enum Value {
    Number(i32),
    String(Text<384>),
}
#[derive(Clone, Copy)]
struct Pair {
    key: Key,
    value: Value,
}
impl Pair {
    const EMPTY: Self = Self {
        key: Key::EMPTY,
        value: Value::Number(0),
    };
}

struct Map {
    data: [Pair; KEYS],
    len: usize,
}
impl Map {
    const EMPTY: Self = Self {
        data: [Pair::EMPTY; KEYS],
        len: 0,
    };
    fn get(&self, key: &str) -> Option<Value> {
        self.data[..self.len]
            .iter()
            .find(|p| p.key.as_str() == key)
            .map(|p| p.value)
    }
    fn set(&mut self, new: Pair) -> Result<()> {
        match self.data[..self.len].binary_search_by(|p| p.key.as_str().cmp(new.key.as_str())) {
            Ok(i) => self.data[i] = new,
            Err(i) => {
                if self.len == KEYS {
                    return Err(Error::Budget);
                }
                self.data.copy_within(i..self.len, i + 1);
                self.data[i] = new;
                self.len += 1;
            }
        }
        Ok(())
    }
    fn encode(&self, output: &mut [u8]) -> Result<usize> {
        let mut cursor = 0;
        let mut put = |src: &[u8]| -> Result<()> {
            let end = cursor + src.len();
            output
                .get_mut(cursor..end)
                .ok_or(Error::Budget)?
                .copy_from_slice(src);
            cursor = end;
            Ok(())
        };
        put(b"RARPREF0")?;
        put(&[self.len as u8])?;
        for p in &self.data[..self.len] {
            put(&[p.key.len() as u8])?;
            put(p.key.as_bytes())?;
            match p.value {
                Value::Number(n) => {
                    put(&[1])?;
                    put(&n.to_le_bytes())?;
                }
                Value::String(text) => {
                    put(&[2])?;
                    put(&(text.len() as u16).to_le_bytes())?;
                    put(text.as_bytes())?;
                }
            }
        }
        Ok(cursor)
    }
    fn parse(data: &[u8]) -> Result<Self> {
        let mut r = Reader(data);
        if r.take(8)? != b"RARPREF0" {
            return Err(Error::Format);
        }
        let count = r.byte()? as usize;
        if count > KEYS {
            return Err(Error::Budget);
        }
        let mut map = Self::EMPTY;
        for i in 0..count {
            let n = r.byte()? as usize;
            let key = Key::new(core::str::from_utf8(r.take(n)?).map_err(|_| Error::Format)?)?;
            if i > 0 && map.data[i - 1].key.as_str() >= key.as_str() {
                return Err(Error::Format);
            }
            let value = match r.byte()? {
                1 => Value::Number(r.word()? as i32),
                2 => {
                    let len = usize::from(u16le(r.take(2)?, 0)?);
                    let s = core::str::from_utf8(r.take(len)?).map_err(|_| Error::Format)?;
                    Value::String(Text::new(s)?)
                }
                _ => return Err(Error::Format),
            };
            map.data[i] = Pair { key, value };
        }
        r.done()?;
        map.len = count;
        Ok(map)
    }
}

pub struct Preferences {
    name: Text<48>,
    changes: [(i32, Pair); KEYS],
}

impl Preferences {
    pub fn namespace(descriptor: &str) -> Result<Text<48>> {
        let mut name = Text::new("prefs-")?;
        for b in &digest(&[b"RAR activity preferences\0", descriptor.as_bytes()])[..20] {
            write!(&mut name, "{b:02x}").map_err(|_| Error::Bounds)?;
        }
        Ok(name)
    }
    pub fn new(name: Text<48>) -> Self {
        Self {
            name,
            changes: [(0, Pair::EMPTY); KEYS],
        }
    }
    // All staged pairs share one fixed budget. Their owner is a live,
    // generation-specific Editor reference private to one activity.
    pub fn select(&mut self, name: Text<48>) {
        self.name = name;
    }
    pub fn gc(&mut self, heap: &Heap) {
        for pair in &mut self.changes {
            if pair.0 != 0 && !heap.live(pair.0) {
                *pair = (0, Pair::EMPTY);
            }
        }
    }
    fn read(&self, session: &Session<'_>) -> Result<Map> {
        let files = session.files();
        match files.find(self.name.as_str()) {
            Some(id) => Map::parse(files.open(id)?.data()),
            None => Ok(Map::EMPTY),
        }
    }
    pub fn get(&self, s: &mut Session<'_>, key: &str) -> Result<Option<Value>> {
        if !s.allowed(Rights::DOCUMENT)? {
            return Ok(None);
        }
        if key.len() > 64 {
            return Err(Error::Bounds);
        }
        Ok(self.read(s)?.get(key))
    }
    pub fn put(&mut self, editor: i32, key: &str, value: Value) -> Result<()> {
        let slot = self
            .changes
            .iter()
            .position(|(owner, p)| *owner == editor && p.key.as_str() == key)
            .or_else(|| self.changes.iter().position(|(owner, _)| *owner == 0))
            .ok_or(Error::Budget)?;
        self.changes[slot] = (
            editor,
            Pair {
                key: Key::new(key)?,
                value,
            },
        );
        Ok(())
    }
    pub fn commit(&mut self, s: &mut Session<'_>, editor: i32) -> Result<bool> {
        if !s.allowed(Rights::DOCUMENT)? {
            return Ok(false);
        }
        let mut image = self.read(s)?;
        let mut dirty = false;
        for (owner, pair) in &self.changes {
            if *owner == editor {
                image.set(*pair)?;
                dirty = true;
            }
        }
        if !dirty {
            return Ok(true);
        }
        let mut output = [0; CAPACITY];
        let n = image.encode(&mut output)?;
        s.change().replace(self.name.as_str(), &output[..n])?;
        s.flush()?;
        self.changes
            .iter_mut()
            .filter(|(owner, _)| *owner == editor)
            .for_each(|change| *change = (0, Pair::EMPTY));
        Ok(true)
    }
    pub fn clear(&mut self) {
        self.changes.fill((0, Pair::EMPTY));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn canonical_snapshot_and_readback() {
        let mut image = Map::EMPTY;
        let mut out = [0; CAPACITY];
        let value = Value::String(Text::new("météo").unwrap());
        for key in ["last", "first", "last"] {
            image
                .set(Pair {
                    key: Key::new(key).unwrap(),
                    value,
                })
                .unwrap();
        }
        image
            .set(Pair {
                key: Key::new("first").unwrap(),
                value: Value::Number(-8),
            })
            .unwrap();
        let n = image.encode(&mut out).unwrap();
        let map = Map::parse(&out[..n]).unwrap();
        assert_eq!(map.len, 2);
        assert_eq!(map.get("last"), Some(value));
        assert_eq!(map.get("first"), Some(Value::Number(-8)));
        for i in 0..n {
            assert!(Map::parse(&out[..i]).is_err());
        }
        assert!(Map::parse(&out[..n + 1]).is_err());
        out[10] = b'z';
        assert!(Map::parse(&out[..n]).is_err());
    }
}
