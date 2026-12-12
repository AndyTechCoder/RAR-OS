//! Private, disjoint RAR volumes in one synthetic device. The optional
//! worker is never a principal on this interface.
#![forbid(unsafe_code)]
use super::{
    sha256::sha256,
    tree::{MAX, Tree},
    volume::{Block, Error, Sector, Volume},
};
use core::result::Result;

const STRIDE: u32 = 8192;
const SPAN: u32 = STRIDE / 2;
const _: () = assert!(MAX.div_ceil(496) < SPAN as usize);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Area {
    Documents,
    Apps,
}

impl Area {
    pub fn key(self, root: [u8; 32]) -> Result<[u8; 32], Error> {
        if self == Self::Documents {
            return Ok(root);
        }
        let mut input = [0; 40];
        input[..8].copy_from_slice(b"RARAPPS0");
        input[8..].copy_from_slice(&root);
        sha256(&input).map_err(|_| Error::Invalid)
    }
    fn sector(self, lba: u32) -> Result<u32, Error> {
        if lba >= 2 * STRIDE || lba % STRIDE >= SPAN {
            return Err(Error::Capacity);
        }
        Ok(lba + if self == Self::Documents { 0 } else { SPAN })
    }
    fn part<D: Block>(self, disk: &mut D) -> Part<'_, D> {
        Part(self, disk)
    }
    pub fn provision(self, disk: &mut impl Block, key: [u8; 32]) -> Result<Partition, Error> {
        let volume = Volume::provision_lab(&mut self.part(disk), self.key(key)?)?;
        Ok(Partition { area: self, volume })
    }
    pub fn mount(
        self,
        disk: &mut impl Block,
        key: [u8; 32],
        scratch: &mut [u8],
    ) -> Result<(Partition, usize), Error> {
        let (volume, len) = Volume::mount(&mut self.part(disk), self.key(key)?, scratch)?;
        if volume.read_only() || volume.generation() < 2 {
            return Err(Error::ReadOnly);
        }
        Ok((Partition { area: self, volume }, len))
    }
}

struct Part<'a, D>(Area, &'a mut D);
impl<D: Block> Block for Part<'_, D> {
    fn read(&mut self, lba: u32, out: &mut Sector) -> Result<(), Error> {
        self.1.read(self.0.sector(lba)?, out)
    }
    fn write(&mut self, lba: u32, data: &Sector) -> Result<(), Error> {
        self.1.write(self.0.sector(lba)?, data)
    }
    fn flush(&mut self) -> Result<(), Error> {
        self.1.flush()
    }
}

pub struct Partition {
    area: Area,
    volume: Volume,
}
impl Partition {
    pub fn commit(&mut self, disk: &mut impl Block, tree: &Tree<'_>) -> Result<u64, Error> {
        let next = self
            .volume
            .last_transaction()
            .checked_add(1)
            .ok_or(Error::Capacity)?;
        self.volume.commit(&mut self.area.part(disk), tree, next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    #[derive(Default)]
    struct Drive(BTreeMap<u32, Sector>);
    impl Block for Drive {
        fn read(&mut self, lba: u32, out: &mut Sector) -> Result<(), Error> {
            *out = self.0.get(&lba).copied().unwrap_or([0; 512]);
            Ok(())
        }
        fn write(&mut self, lba: u32, s: &Sector) -> Result<(), Error> {
            self.0.insert(lba, *s);
            Ok(())
        }
        fn flush(&mut self) -> Result<(), Error> {
            Ok(())
        }
    }
    use Area::*;
    const ROOT: [u8; 32] = [0xcd; 32];
    #[test]
    fn disjoint_total_mapping_and_boundaries() {
        let mut seen = vec![false; 2 * STRIDE as usize];
        for a in [Documents, Apps] {
            for i in 0..=2 * STRIDE {
                let result = a.sector(i);
                if i % STRIDE >= SPAN || i >= 2 * STRIDE {
                    assert_eq!(result, Err(Error::Capacity));
                    continue;
                }
                let slot = &mut seen[result.unwrap() as usize];
                assert!(!*slot);
                *slot = true;
            }
            assert!(a.sector(u32::MAX).is_err());
        }
        assert!(seen.iter().all(|v| *v));
        assert_eq!(Documents.key(ROOT), Ok(ROOT));
        assert_ne!(Apps.key(ROOT), Ok(ROOT));
    }
    #[test]
    fn fresh_mount_has_independent_keys_trees_and_transaction_histories() {
        let mut disk = Drive::default();
        let mut data = [0; 512];
        let mut scratch = [0; 512];
        let mut docs = Tree::fresh(&mut data).unwrap();
        let f = docs.create(0, "Document", b"Native note").unwrap();
        let mut home = Documents.provision(&mut disk, ROOT).unwrap();
        let mut apps = Apps.provision(&mut disk, ROOT).unwrap();
        assert_eq!(home.commit(&mut disk, &docs), Ok(1));
        assert_eq!(home.commit(&mut disk, &docs), Ok(2));
        docs.write(f, 1, b"Private app").unwrap();
        assert_eq!(apps.commit(&mut disk, &docs), Ok(1));
        assert!(matches!(
            Apps.mount(&mut disk, ROOT, &mut scratch),
            Err(Error::ReadOnly)
        ));
        assert_eq!(apps.commit(&mut disk, &docs), Ok(2));
        assert_eq!(apps.commit(&mut disk, &docs), Ok(3));
        assert!(Documents.provision(&mut disk, ROOT).is_err());
        assert!(Apps.provision(&mut disk, ROOT).is_err());
        assert!(Apps.mount(&mut disk, [0; 32], &mut scratch).is_err());
        let (mut apps, n) = Apps.mount(&mut disk, ROOT, &mut scratch).unwrap();
        let t = Tree::open(&mut scratch, n).unwrap();
        assert_eq!(t.get(f).unwrap().data, b"Private app");
        assert_eq!(apps.commit(&mut disk, &t), Ok(4));
        let (mut home, n) = Documents.mount(&mut disk, ROOT, &mut scratch).unwrap();
        let t = Tree::open(&mut scratch, n).unwrap();
        assert_eq!(t.get(f).unwrap().data, b"Native note");
        assert_eq!(home.commit(&mut disk, &t), Ok(3));
        let (_, n) = Volume::mount(&mut disk, ROOT, &mut scratch).unwrap();
        assert_eq!(
            Tree::open(&mut scratch, n).unwrap().get(f).unwrap().data,
            b"Native note"
        );
        for lba in [0, 1, STRIDE, STRIDE + 1] {
            let p = disk.0[&lba];
            disk.0.insert(lba + SPAN, p);
        }
        assert!(Apps.mount(&mut disk, ROOT, &mut scratch).is_err());
    }
    #[test]
    fn damaged_older_application_body_never_resumes() {
        let mut disk = Drive::default();
        let mut scratch = [0; 512];
        let mut data = [0; 512];
        let t = Tree::fresh(&mut data).unwrap();
        let mut area = Apps.provision(&mut disk, ROOT).unwrap();
        area.commit(&mut disk, &t).unwrap();
        area.commit(&mut disk, &t).unwrap();
        disk.0.get_mut(&(SPAN + 1)).unwrap()[65] ^= 1;
        assert!(matches!(
            Apps.mount(&mut disk, ROOT, &mut scratch),
            Err(Error::ReadOnly)
        ));
    }
    #[test]
    fn resumes_high_transaction_without_reusing_a_nonce() {
        let mut disk = Drive::default();
        let mut scratch = [0; 512];
        let mut data = [0; 512];
        let t = Tree::fresh(&mut data).unwrap();
        let mut area = Apps.provision(&mut disk, ROOT).unwrap();
        for tx in [12, 47] {
            area.volume
                .commit(&mut Apps.part(&mut disk), &t, tx)
                .unwrap();
        }
        let (mut fresh, _) = Apps.mount(&mut disk, ROOT, &mut scratch).unwrap();
        assert_eq!(fresh.commit(&mut disk, &t), Ok(3));
        assert_eq!(fresh.volume.last_transaction(), 48);
        fresh
            .volume
            .commit(&mut Apps.part(&mut disk), &t, u64::MAX)
            .unwrap();
        let (mut last, _) = Apps.mount(&mut disk, ROOT, &mut scratch).unwrap();
        assert_eq!(last.commit(&mut disk, &t), Err(Error::Capacity));
    }
}
