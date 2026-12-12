//! Deterministic fault in the disposable development-lab profile only.
//! Neither the guest's connector nor the writer selects a sector or count.
#![forbid(unsafe_code)]
use super::{
    tree::Tree,
    volume::{Block, Error, Sector, Volume},
};

#[derive(PartialEq, Eq)]
enum Point {
    Ready,
    Clearing,
    Cleared,
    Data,
    Interrupted,
    Unexpected,
}

struct Prefix<'a, M> {
    medium: &'a mut M,
    step: Point,
}

impl<M: Block> Block for Prefix<'_, M> {
    fn read(&mut self, lba: u32, out: &mut Sector) -> Result<(), Error> {
        if self.step != Point::Ready {
            self.step = Point::Unexpected;
            return Err(Error::Invalid);
        }
        self.medium.read(lba, out)
    }
    fn write(&mut self, lba: u32, data: &Sector) -> Result<(), Error> {
        match (lba, &self.step) {
            (0, Point::Ready) if data == &[0; 512] => {
                self.medium.write(lba, data)?;
                self.step = Point::Clearing;
            }
            (1, Point::Cleared) if data != &[0; 512] => {
                self.medium.write(lba, data)?;
                self.step = Point::Data;
            }
            (2, Point::Data) => {
                // A real I/O error even on this last flush must not pass
                // as the intentional interruption. No header publication.
                self.medium.flush()?;
                self.step = Point::Interrupted;
                return Err(Error::Io);
            }
            _ => {
                self.step = Point::Unexpected;
                return Err(Error::Invalid);
            }
        }
        Ok(())
    }
    fn flush(&mut self) -> Result<(), Error> {
        if self.step != Point::Clearing {
            self.step = Point::Unexpected;
            return Err(Error::Invalid);
        }
        self.medium.flush()?;
        self.step = Point::Cleared;
        Ok(())
    }
}

/// Return success only when the fault site was reached and the *same*
/// mounted volume has frozen subsequent writes before touching storage.
pub fn interrupt(volume: &mut Volume, disk: &mut impl Block, tree: &Tree<'_>) -> Result<(), Error> {
    if volume.generation() != 2 || volume.read_only() || tree.snapshot().len() <= 496 {
        return Err(Error::Invalid);
    }
    let mut probe = Prefix {
        medium: disk,
        step: Point::Ready,
    };
    if volume.commit(&mut probe, tree, 3) != Err(Error::Uncertain)
        || probe.step != Point::Interrupted
        || volume.generation() != 2
        || !volume.read_only()
        || volume.commit(&mut probe, tree, 4) != Err(Error::ReadOnly)
        || probe.step != Point::Interrupted
    {
        return Err(Error::Invalid);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[derive(Clone, Default)]
    struct TestDisk {
        pages: BTreeMap<u32, Sector>,
        fails: Option<usize>,
        operation: usize,
    }
    impl TestDisk {
        fn next(&mut self) -> Result<(), Error> {
            self.operation += 1;
            if Some(self.operation) == self.fails {
                Err(Error::Io)
            } else {
                Ok(())
            }
        }
    }
    impl Block for TestDisk {
        fn read(&mut self, lba: u32, out: &mut Sector) -> Result<(), Error> {
            self.next()?;
            *out = *self.pages.get(&lba).unwrap_or(&[0; 512]);
            Ok(())
        }
        fn write(&mut self, lba: u32, data: &Sector) -> Result<(), Error> {
            self.next()?;
            self.pages.insert(lba, *data);
            Ok(())
        }
        fn flush(&mut self) -> Result<(), Error> {
            self.next()
        }
    }

    #[test]
    fn exact_prefix_survives_and_real_errors_cannot_masquerade_as_the_test() {
        let mut blank = TestDisk::default();
        let mut bytes = [0; 4096];
        let mut tree = Tree::fresh(&mut bytes).unwrap();
        let id = tree.create(0, "Draft", &[0xa1; 1024]).unwrap();
        let key = [0x7b; 32];
        let mut v = Volume::provision_lab(&mut blank, key).unwrap();
        assert_eq!(interrupt(&mut v, &mut blank, &tree), Err(Error::Invalid));
        assert_eq!(v.commit(&mut blank, &tree, 1), Ok(1));
        tree.write(id, 1, &[0xb2; 1024]).unwrap();
        assert_eq!(v.commit(&mut blank, &tree, 2), Ok(2));
        tree.write(id, 2, &[0xc3; 1024]).unwrap();
        let mut scratch = [0; 4096];
        let mut seen = 0;
        for fault in 0..32 {
            let mut device = blank.clone();
            let (mut active, _) = Volume::mount(&mut device, key, &mut scratch).unwrap();
            device.operation = 0;
            device.fails = Some(fault);
            let result = interrupt(&mut active, &mut device, &tree);
            if fault > 0 && fault <= seen {
                assert_eq!(result, Err(Error::Invalid));
                continue;
            }
            if fault > 0 {
                break;
            }
            seen = device.operation;
            assert!(seen >= 6);
            assert_eq!(result, Ok(()));
            assert_eq!(device.pages[&0], [0; 512]);
            assert_ne!(device.pages[&1], blank.pages[&1]);
            for (&lba, data) in &blank.pages {
                if lba > 1 {
                    assert_eq!(device.pages[&lba], *data);
                }
            }
            let after = device.pages.clone();
            let (mut frozen, count) = Volume::mount(&mut device, key, &mut scratch).unwrap();
            let recovered = Tree::open(&mut scratch, count).unwrap();
            assert!(frozen.read_only());
            assert_eq!(frozen.generation(), 2);
            assert_eq!(recovered.get(id).unwrap().data, &[0xb2; 1024]);
            assert_eq!(
                frozen.commit(&mut device, &recovered, 4),
                Err(Error::ReadOnly)
            );
            assert_eq!(device.pages, after);
        }
    }
}
