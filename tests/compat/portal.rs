//! Cross-component checks with the real application engines, broker and
//! authenticated two-bank volume. No guest, external network or host files.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#[allow(unused_attributes)]
#[path = "../../services/connected/lib.rs"]
pub mod connected;
#[allow(unused_attributes)]
#[path = "../../services/compat/lib.rs"]
pub mod contract;
#[expect(
    dead_code,
    reason = "private tree composition excludes the native preferences client"
)]
#[path = "../../services/adaptive/tree.rs"]
pub mod tree;
pub use connected::{aead, sha256};
#[path = "../../services/adaptive/appdata.rs"]
pub mod appdata;
#[path = "../../services/adaptive/catalog.rs"]
pub mod catalog;
#[path = "../../services/adaptive/volume.rs"]
pub mod volume;

#[cfg(test)]
mod tests {
    use super::{
        appdata,
        catalog::*,
        connected::{broker::Broker, mobile::Position},
        contract::{
            Cpu, Digest, Error, Origin, Result, Rights, Text,
            android::{Limits, Plan, Program},
            bridge::*,
            digest,
            storage::Files,
            view::Input,
        },
        tree::Tree,
        volume,
    };
    use std::{
        cell::{Cell, RefCell},
        collections::BTreeMap,
        rc::Rc,
    };

    fn bytes(src: &str) -> Vec<u8> {
        (0..src.trim().len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&src[i..i + 2], 16).unwrap())
            .collect()
    }
    fn pin() -> Digest {
        bytes(include_str!("pinned.hex")).try_into().unwrap()
    }
    fn broker() -> Broker {
        let mut broker = Broker::new([55; 32], 10).unwrap();
        broker.enroll(10, [1; 16]).unwrap();
        broker.enroll(10, [2; 16]).unwrap();
        broker.activate(10, 0).unwrap();
        broker
            .set_fix(
                10,
                Some(Position {
                    lat_e7: 512700001,
                    lon_e7: -1050001,
                    accuracy_m: 42,
                    measured: 10,
                }),
            )
            .unwrap();
        broker
    }
    fn selection(app: &Program<'_>, pref: Preference) -> Choice {
        Choice {
            release: app.release(),
            route: app.route(pref).unwrap(),
        }
    }
    fn allow(app: &Release) -> Consent {
        Consent::Launch {
            rights: app.request,
            until: 500,
            uses: 4,
        }
    }
    fn sample() -> Choice {
        Choice {
            release: Release {
                origin: Origin::Android,
                issuer: pin(),
                name: Text::new("org.example.sample").unwrap(),
                version: 1,
                cpu: Cpu::X64,
                source: [8; 32],
                request: Rights::VIEW
                    .with(Rights::DOCUMENT)
                    .with(Rights::NOTIFY)
                    .with(Rights::COARSE),
            },
            route: Route::Adapted,
        }
    }
    #[derive(Default)]
    struct Memory {
        slots: BTreeMap<Digest, Vec<u8>>,
        stop: Cell<Option<Error>>,
    }
    impl Store for Memory {
        fn record(&self, key: &Digest) -> Result<Option<&[u8]>> {
            Ok(self.slots.get(key).map(Vec::as_slice))
        }
        fn publish(&mut self, key: &Digest, old: Option<Digest>, data: &[u8]) -> Result<()> {
            if self.record(key)?.map(|bytes| digest(&[bytes])) != old {
                return Err(Error::Stale);
            }
            if let Some(fault) = self.stop.take() {
                return Err(fault);
            }
            self.slots.insert(*key, data.to_vec());
            Ok(())
        }
    }
    fn open<S: Store>(catalog: &mut Catalog<S>, choice: Choice) -> Result<Opening> {
        catalog.approve(choice, allow(&choice.release))?;
        catalog.open(&choice.release, choice.route)
    }

    #[test]
    fn native_first_and_no_grant_on_route_or_release_substitution() {
        assert!(matches!(
            select(Some(9), false, || panic!()),
            Ok(Selection::Native(9))
        ));
        assert_eq!(
            select(None::<u32>, false, || panic!()).err(),
            Some(Error::Denied)
        );
        let mut gate = Catalog::new(Memory::default(), broker(), 10);
        let choice = sample();
        for i in 0..8 {
            let mut other = choice;
            let a = &mut other.release;
            match i {
                0 => a.origin = Origin::Linux,
                1 => a.name = Text::new("other.test").unwrap(),
                2 => a.issuer[0] ^= 1,
                3 => a.source[1] ^= 1,
                4 => a.version += 1,
                5 => a.request = Rights::VIEW,
                6 => a.cpu = Cpu::Arm64,
                _ => other.route = Route::Direct,
            }
            gate.approve(choice, allow(&choice.release)).unwrap();
            assert_eq!(gate.open(a, other.route).err(), Some(Error::Policy));
            assert_eq!(
                gate.open(&choice.release, choice.route).err(),
                Some(Error::Denied)
            );
            assert!(gate.store().slots.is_empty());
        }
        let receipt = open(&mut gate, choice).unwrap();
        assert!(gate.can_display(receipt.invocation, Route::Direct).is_err());
        gate.can_display(receipt.invocation, choice.route).unwrap();
        gate.time(500).unwrap();
        assert_eq!(
            gate.can_display(receipt.invocation, choice.route),
            Err(Error::Revoked)
        );
        assert_eq!(
            gate.check(receipt.invocation, Rights::VIEW),
            Err(Error::Stale)
        );
        assert_eq!(gate.time(499), Err(Error::Revoked));
        assert!(gate.frozen());
    }

    #[test]
    fn account_publisher_version_revision_and_commit_failure() {
        let mut gate = Catalog::new(Memory::default(), broker(), 10);
        let choice = sample();
        let mut lease = open(&mut gate, choice).unwrap();
        lease.files.replace("note", b"Private for A").unwrap();
        assert_eq!(gate.commit(lease.invocation, 1, &lease.files), Ok(2));
        assert_eq!(
            gate.commit(lease.invocation, 1, &lease.files),
            Err(Error::Stale)
        );
        gate.account(1).unwrap();
        assert_eq!(
            gate.check(lease.invocation, Rights::DOCUMENT),
            Err(Error::Stale)
        );
        let owner_b = open(&mut gate, choice).unwrap();
        assert!(owner_b.files.is_empty());
        gate.account(0).unwrap();
        let mut other = choice;
        other.release.issuer[0] ^= 1;
        let b = open(&mut gate, other).unwrap();
        assert!(b.files.is_empty());
        gate.close(b.invocation);
        let a = open(&mut gate, choice).unwrap();
        let mut next = choice;
        next.release.version = 2;
        next.release.source[0] = 75;
        let update = Consent::Update {
            current: a.invocation,
            retain: choice.release.request,
        };
        other.release.version = 2;
        assert_eq!(gate.approve(other, update), Err(Error::Signature));
        gate.store().stop.set(Some(Error::Budget));
        gate.approve(next, update).unwrap();
        assert_eq!(
            gate.open(&next.release, next.route).err(),
            Some(Error::Budget)
        );
        gate.check(a.invocation, Rights::VIEW).unwrap();
        gate.approve(next, update).unwrap();
        gate.revoke(a.invocation, Rights::NOTIFY).unwrap();
        assert_eq!(
            gate.open(&next.release, next.route).err(),
            Some(Error::Stale)
        );
        let retained = choice.release.request.without(Rights::NOTIFY);
        gate.approve(
            next,
            Consent::Update {
                current: a.invocation,
                retain: retained,
            },
        )
        .unwrap();
        let b = gate.open(&next.release, next.route).unwrap();
        assert!(a.files == b.files);
        assert_eq!(b.revision, 3);
        assert_eq!(gate.commit(a.invocation, 2, &a.files), Err(Error::Stale));
        gate.close(a.invocation);
        assert_eq!(gate.invocation(), Some(b.invocation));
        assert_eq!(
            gate.notify(b.invocation, 1, "blocked", "body"),
            Err(Error::Denied)
        );
        gate.close(b.invocation);
        assert_eq!(open(&mut gate, choice).err(), Some(Error::Rollback));
        let mut changed = next;
        changed.release.source = [0x32; 32];
        assert_eq!(open(&mut gate, changed).err(), Some(Error::Integrity));
        let current = open(&mut gate, next).unwrap();
        assert_eq!(current.files.open(0).unwrap().data(), b"Private for A");
        gate.store().stop.set(Some(Error::Uncertain));
        assert_eq!(
            gate.commit(current.invocation, current.revision, &current.files),
            Err(Error::Uncertain)
        );
        assert!(gate.frozen());
        assert_eq!(open(&mut gate, next).err(), Some(Error::Uncertain));
    }

    struct Connection(Rc<RefCell<Catalog<Memory>>>);
    impl Bridge for Connection {
        fn open(&mut self, r: &Release, route: Route) -> Result<Opening> {
            self.0.borrow_mut().open(r, route)
        }
        fn check(&mut self, id: u64, rights: Rights) -> Result<()> {
            self.0.borrow_mut().check(id, rights)
        }
        fn commit(&mut self, id: u64, rev: u64, f: &Files) -> Result<u64> {
            self.0.borrow_mut().commit(id, rev, f)
        }
        fn position(&mut self, id: u64, precise: bool) -> Result<Fix> {
            self.0.borrow_mut().position(id, precise)
        }
        fn notify(&mut self, id: u64, n: u32, t: &str, b: &str) -> Result<()> {
            self.0.borrow_mut().notify(id, n, t, b)
        }
        fn close(&mut self, id: u64) {
            self.0.borrow_mut().close(id);
        }
    }
    #[test]
    fn actual_running_upgrade_rotates_actors_without_replenishing_uses() {
        let portal = Rc::new(RefCell::new(Catalog::new(Memory::default(), broker(), 10)));
        let mut old = Connection(portal.clone());
        let mut fresh = Connection(portal.clone());
        let first = bytes(include_str!("trail.hex"));
        let second = bytes(include_str!("trail2.hex"));
        let (mut dex, mut dex2, mut scratch, mut scratch2) =
            ([0; 8192], [0; 8192], [0; 8192], [0; 8192]);
        let v1 = Program::admit(&first, &pin(), Cpu::X64, &mut dex, &mut scratch).unwrap();
        let v2 = Program::admit(&second, &pin(), Cpu::Arm64, &mut dex2, &mut scratch2).unwrap();
        let (mut memory, mut other) = (vec![0; 80000], vec![0; 80000]);
        let (mut plan, mut copy) = (Plan::EMPTY, Plan::EMPTY);
        let rights = v1.release().request;
        portal
            .borrow_mut()
            .approve(
                selection(&v1, Preference::Direct),
                Consent::Launch {
                    rights,
                    until: 500,
                    uses: 2,
                },
            )
            .unwrap();
        let mut a = v1
            .start(
                Preference::Direct,
                &mut old,
                &mut memory,
                &mut plan,
                Limits::MAX,
            )
            .unwrap();
        let id = a.invocation();
        let event = a.view().event(Input::Activate(a.view().focus));
        a.deliver(event).unwrap();
        assert_eq!(a.view().nodes()[2].text.as_str(), "1");
        assert_eq!(a.revision(), 2);
        portal
            .borrow_mut()
            .approve(
                selection(&v2, Preference::Automatic),
                Consent::Update {
                    current: id,
                    retain: rights,
                },
            )
            .unwrap();
        let mut b = v2
            .start(
                Preference::Automatic,
                &mut fresh,
                &mut other,
                &mut copy,
                Limits::MAX,
            )
            .unwrap();
        let next = b.invocation();
        assert_ne!(id, next);
        assert_eq!(b.view().nodes()[2].text.as_str(), "1");
        assert_eq!(
            b.view().nodes()[4].text.as_str(),
            "Approximate location available"
        );
        assert!(portal.borrow_mut().notice(next).unwrap().is_none());
        assert!(matches!(
            portal.borrow_mut().position(next, false),
            Err(Error::Denied)
        ));
        assert_eq!(b.deliver(event), Err(Error::Stale));
        assert_eq!(a.deliver(a.view().event(Input::Next)), Err(Error::Stale));
        assert_eq!(portal.borrow().invocation(), Some(next));
        b.deliver(b.view().event(Input::Activate(b.view().focus)))
            .unwrap();
        assert_eq!(b.view().nodes()[2].text.as_str(), "3");
        let notice = portal.borrow_mut().notice(next).unwrap().unwrap();
        assert_eq!(
            (notice.title(), notice.body()),
            ("Walking log", "Distance saved")
        );
        b.deliver(b.view().event(Input::Activate(b.view().focus)))
            .unwrap();
        assert_eq!(b.view().nodes()[2].text.as_str(), "5");
        assert!(portal.borrow_mut().notice(next).unwrap().is_none());
        portal.borrow_mut().account(1).unwrap();
        assert_eq!(b.resize(), Err(Error::Stale));
    }

    struct Medium(Vec<volume::Sector>);
    impl volume::Block for Medium {
        fn read(
            &mut self,
            lba: u32,
            out: &mut volume::Sector,
        ) -> core::result::Result<(), volume::Error> {
            *out = *self.0.get(lba as usize).ok_or(volume::Error::Io)?;
            Ok(())
        }
        fn write(
            &mut self,
            lba: u32,
            data: &volume::Sector,
        ) -> core::result::Result<(), volume::Error> {
            *self.0.get_mut(lba as usize).ok_or(volume::Error::Io)? = *data;
            Ok(())
        }
        fn flush(&mut self) -> core::result::Result<(), volume::Error> {
            Ok(())
        }
    }
    #[test]
    fn encrypted_records_survive_a_new_mount_but_no_grant_or_actor_does() {
        let mut disk = Medium(vec![[0; 512]; 16384]);
        let key = [77; 32];
        let mut v = volume::Volume::provision_lab(&mut disk, key).unwrap();
        let mut scratch = vec![0; 131072];
        let choice = sample();
        {
            let tree = Tree::fresh(&mut scratch).unwrap();
            let private = appdata::Private::open(tree, |tree| {
                v.commit(&mut disk, tree, v.generation() + 1)
                    .map_err(|_| Error::Uncertain)?;
                Ok(())
            })
            .unwrap();
            let mut gate = Catalog::new(private, broker(), 10);
            let mut a = open(&mut gate, choice).unwrap();
            for (i, bytes) in [b"private beta".as_slice(), b"verified private data"]
                .into_iter()
                .enumerate()
            {
                a.files.replace("record", bytes).unwrap();
                assert_eq!(
                    gate.commit(a.invocation, i as u64 + 1, &a.files),
                    Ok(i as u64 + 2)
                );
            }
        }
        assert!(!disk.0.iter().any(|s| s.windows(7).any(|v| v == b"private")));
        scratch.fill(0);
        let (_, n) = volume::Volume::mount(&mut disk, key, &mut scratch).unwrap();
        let private =
            appdata::Private::open(Tree::open(&mut scratch, n).unwrap(), |_| Err(Error::Denied))
                .unwrap();
        let mut gate = Catalog::new(private, broker(), 10);
        assert_eq!(gate.invocation(), None);
        assert_eq!(
            gate.open(&choice.release, choice.route).err(),
            Some(Error::Denied)
        );
        let rights = Rights::VIEW.with(Rights::DOCUMENT);
        gate.approve(
            choice,
            Consent::Launch {
                rights,
                until: 50,
                uses: 1,
            },
        )
        .unwrap();
        let b = gate.open(&choice.release, choice.route).unwrap();
        assert_eq!(b.files.open(0).unwrap().data(), b"verified private data");
        assert_eq!(b.revision, 3);
        assert_eq!(gate.check(b.invocation, Rights::NOTIFY), Err(Error::Denied));
    }
}
