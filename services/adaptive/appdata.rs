//! Adapter for a dedicated, authenticated application-data volume. This
//! private tree has no user-visible file or directory API.
#![forbid(unsafe_code)]
use super::{
    catalog::{MAX_RECORD, Store},
    connected::keys::digest,
    contract::types::{Digest, Error, Result, Text},
    tree::{self, ROOT, Tree},
};

fn name(key: &Digest) -> Result<Text<52>> {
    const DIGITS: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyz234567";
    let mut out = [0; 52];
    for (i, byte) in out.iter_mut().enumerate() {
        let pos = 5 * i;
        let word = (u16::from(key[pos / 8]) << 8) | u16::from(*key.get(pos / 8 + 1).unwrap_or(&0));
        *byte = DIGITS[((word >> (11 - pos % 8)) & 31) as usize];
    }
    Text::new(core::str::from_utf8(&out).map_err(|_| Error::Format)?)
}

pub struct Private<'a, F> {
    tree: Tree<'a>,
    flush: F,
    uncertain: bool,
}
impl<'a, F: FnMut(&Tree<'_>) -> Result<()>> Private<'a, F> {
    pub fn open(tree: Tree<'a>, flush: F) -> Result<Self> {
        let mut count = 0;
        for item in tree.list(ROOT).map_err(|_| Error::Integrity)? {
            if item.directory
                || item.data.len() < 130
                || item.data.len() > MAX_RECORD
                || &item.data[..8] != b"RARAPP00"
                || name(item.data[8..40].try_into().unwrap())?.as_str() != item.name
            {
                return Err(Error::Integrity);
            }
            count += 1;
        }
        if count != tree.count() {
            return Err(Error::Integrity);
        }
        Ok(Self {
            tree,
            flush,
            uncertain: false,
        })
    }
}
impl<F: FnMut(&Tree<'_>) -> Result<()>> Store for Private<'_, F> {
    fn record(&self, key: &Digest) -> Result<Option<&[u8]>> {
        if self.uncertain {
            return Err(Error::Uncertain);
        }
        match self.tree.find(ROOT, name(key)?.as_str()) {
            Ok(id) => Ok(Some(self.tree.get(id).map_err(|_| Error::Integrity)?.data)),
            Err(tree::Error::Missing) => Ok(None),
            _ => Err(Error::Integrity),
        }
    }
    fn publish(&mut self, key: &Digest, old: Option<Digest>, new: &[u8]) -> Result<()> {
        if self.uncertain {
            return Err(Error::Uncertain);
        }
        if new.len() < 130
            || new.len() > MAX_RECORD
            || &new[..8] != b"RARAPP00"
            || &new[8..40] != key
        {
            return Err(Error::Format);
        }
        if self.record(key)?.map(|raw| digest(&[raw])) != old {
            return Err(Error::Stale);
        }
        let path = name(key)?;
        let result = if old.is_none() {
            self.tree.create(ROOT, path.as_str(), new)
        } else {
            let id = self
                .tree
                .find(ROOT, path.as_str())
                .map_err(|_| Error::Integrity)?;
            let revision = self.tree.get(id).map_err(|_| Error::Integrity)?.version;
            self.tree.write(id, revision, new)
        };
        result.map_err(|e| match e {
            tree::Error::Full => Error::Budget,
            tree::Error::Conflict => Error::Stale,
            _ => Error::Integrity,
        })?;
        if (self.flush)(&self.tree).is_err() {
            self.uncertain = true;
            return Err(Error::Uncertain);
        }
        Ok(())
    }
}
