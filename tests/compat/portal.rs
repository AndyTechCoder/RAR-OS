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
    pub(super) fn broker() -> Broker {
        let mut broker = Broker::new([55; 32], 10).unwrap();
        broker.enroll(10, [1; 16]).unwrap();
        broker.enroll(10, [2; 16]).unwrap();
        // Slot 1 is reserved for lab refusal tests. Only 0 and 2 are visible.
        assert_eq!(broker.enroll(10, [3; 16]).unwrap(), 2);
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
    #[derive(Clone, Default)]
    pub(super) struct Memory {
        slots: BTreeMap<Digest, Vec<u8>>,
        pub(super) stop: Cell<Option<Error>>,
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
        assert_eq!(gate.invocation(), None);
        assert_eq!(
            gate.can_display(receipt.invocation, choice.route),
            Err(Error::Stale)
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
        let old;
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
            old = a.invocation;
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
        assert!(b.invocation > old);
        assert_eq!(gate.commit(old, b.revision, &b.files), Err(Error::Stale));
        assert_eq!(gate.can_display(old, choice.route), Err(Error::Stale));
        let mut view = super::contract::view::Surface::EMPTY;
        view.invocation = b.invocation;
        view.epoch = 1;
        view.phase = super::contract::view::Phase::Foreground;
        let mut delayed = view.event(Input::Next);
        delayed.invocation = old;
        assert_eq!(view.accepts(&delayed), Err(Error::Stale));
        gate.close(old);
        assert_eq!(gate.invocation(), Some(b.invocation));
        assert_eq!(gate.check(b.invocation, Rights::NOTIFY), Err(Error::Denied));
    }

    #[test]
    fn idle_expiry_releases_both_approvals_and_running_slots() {
        let mut gate = Catalog::new(Memory::default(), broker(), 10);
        let choice = sample();
        let permit = |until| Consent::Launch {
            rights: choice.release.request,
            until,
            uses: 2,
        };
        gate.approve(choice, permit(12)).unwrap();
        gate.time(12).unwrap();
        gate.approve(choice, permit(15)).unwrap();
        let first = gate.open(&choice.release, choice.route).unwrap();
        gate.time(15).unwrap();
        gate.approve(choice, permit(25)).unwrap();
        let second = gate.open(&choice.release, choice.route).unwrap();
        assert_ne!(first.invocation, second.invocation);
        let mut next = choice;
        next.release.version += 1;
        gate.approve(
            next,
            Consent::Update {
                current: second.invocation,
                retain: choice.release.request,
            },
        )
        .unwrap();
        gate.time(25).unwrap();
        open(&mut gate, choice).unwrap();
    }

    #[test]
    fn consent_must_cover_the_authenticated_read() {
        use core::sync::atomic::{AtomicU64, Ordering::Relaxed};
        static CLOCK: AtomicU64 = AtomicU64::new(10);
        struct Slow(Memory);
        impl Store for Slow {
            fn record(&self, key: &Digest) -> Result<Option<&[u8]>> {
                CLOCK.store(500, Relaxed);
                self.0.record(key)
            }
            fn publish(&mut self, _: &Digest, _: Option<Digest>, _: &[u8]) -> Result<()> {
                panic!("write after expiry");
            }
        }
        for populated in [true, false] {
            CLOCK.store(10, Relaxed);
            let choice = sample();
            let mut first = Catalog::new(Memory::default(), broker(), 10);
            if populated {
                open(&mut first, choice).unwrap();
            }
            let mut gate = Catalog::new(Slow(first.into_store()), broker(), 10)
                .with_clock(|| CLOCK.load(Relaxed));
            assert_eq!(open(&mut gate, choice).err(), Some(Error::Stale));
            assert_eq!(gate.invocation(), None);
        }
    }

    #[test]
    fn expiry_during_a_durable_write_suppresses_the_receipt_without_replay() {
        use core::sync::atomic::{AtomicU64, Ordering::Relaxed};
        static CLOCK: AtomicU64 = AtomicU64::new(10);
        struct Slow(Memory);
        impl Store for Slow {
            fn record(&self, key: &Digest) -> Result<Option<&[u8]>> {
                self.0.record(key)
            }
            fn publish(&mut self, key: &Digest, old: Option<Digest>, bytes: &[u8]) -> Result<()> {
                self.0.publish(key, old, bytes)?;
                if old.is_some() {
                    CLOCK.store(510, Relaxed);
                }
                Ok(())
            }
        }
        let mut gate =
            Catalog::new(Slow(Memory::default()), broker(), 10).with_clock(|| CLOCK.load(Relaxed));
        let choice = sample();
        let mut lease = open(&mut gate, choice).unwrap();
        lease.files.replace("ok", b"confirmed").unwrap();
        assert_eq!(
            gate.commit(lease.invocation, lease.revision, &lease.files),
            Err(Error::Revoked)
        );
        assert_eq!(gate.invocation(), None);
        assert_eq!(
            gate.commit(lease.invocation, lease.revision, &lease.files),
            Err(Error::Stale)
        );
        gate.approve(
            choice,
            Consent::Launch {
                rights: choice.release.request,
                until: 600,
                uses: 1,
            },
        )
        .unwrap();
        let next = gate.open(&choice.release, choice.route).unwrap();
        assert_eq!(next.revision, 2);
        assert_eq!(next.files.open(0).unwrap().data(), b"confirmed");
    }

    #[test]
    fn the_trusted_shell_controls_mobile_and_display_across_lifecycle_changes() {
        let src = bytes(include_str!("afterpause.hex"));
        let (mut dex, mut scratch, mut plan) = ([0; 8192], [0; 8192], Plan::EMPTY);
        let app = Program::admit(&src, &pin(), Cpu::X64, &mut dex, &mut scratch).unwrap();
        for pref in [Preference::Automatic, Preference::Direct] {
            let portal = Rc::new(RefCell::new(Catalog::new(Memory::default(), broker(), 10)));
            let mut link = Connection(portal.clone());
            let mut space = vec![0; 80000];
            let choice = selection(&app, pref);
            portal
                .borrow_mut()
                .approve(
                    choice,
                    Consent::Launch {
                        rights: choice.release.request,
                        until: 500,
                        uses: 2,
                    },
                )
                .unwrap();
            let mut a = app
                .start(pref, &mut link, &mut space, &mut plan, Limits::MAX)
                .unwrap();
            let id = a.invocation();
            portal.borrow_mut().focus(id, false).unwrap();
            a.pause().unwrap();
            a.stop().unwrap();
            let hidden = || {
                let mut gate = portal.borrow_mut();
                assert_eq!(gate.can_display(id, choice.route), Err(Error::Revoked));
                assert_eq!(gate.check(id, Rights::VIEW), Ok(()));
                assert!(matches!(gate.position(id, false), Err(Error::Denied)));
                assert_eq!(gate.notify(id, 1, "Hidden", "test"), Err(Error::Denied));
            };
            hidden();
            // A resume in the worker cannot restore trusted focus.
            a.resume().unwrap();
            hidden();
            portal.borrow_mut().focus(id, true).unwrap();
            portal.borrow_mut().can_display(id, choice.route).unwrap();
            assert!(portal.borrow_mut().position(id, false).is_ok());
            assert!(matches!(
                portal.borrow_mut().position(id, false),
                Err(Error::Denied)
            ));
            portal.borrow_mut().focus(id, false).unwrap();
            a.finish().unwrap();
            assert_eq!(portal.borrow().invocation(), None);
        }
    }

    #[test]
    fn short_process_publishes_its_final_batch_only_with_a_valid_lease() {
        use super::contract::{linux, signature::Publisher};
        let leaf = bytes(include_str!("leaf.hex"));
        let publisher = Publisher::open(&leaf, &pin()).unwrap();
        let binary = bytes(include_str!("familyx.hex"));
        let signature = bytes(include_str!("familyx_sig.hex"));
        let app = linux::Program::admit(&binary, &signature, &publisher).unwrap();
        for locked in [false, true] {
            let portal = Rc::new(RefCell::new(Catalog::new(Memory::default(), broker(), 10)));
            let mut link = Connection(portal.clone());
            let mut space = vec![0; 163840];
            let mut copy = vec![0; 163840];
            let choice = Choice {
                release: app.release(),
                route: Route::Adapted,
            };
            portal
                .borrow_mut()
                .approve(choice, allow(&choice.release))
                .unwrap();
            let mut process = app
                .start(
                    Preference::Automatic,
                    &mut link,
                    &mut space,
                    Some(&mut copy),
                    linux::Limits::MAX,
                )
                .unwrap();
            assert_eq!(process.pump(131072), Ok(linux::Status::Exited(0)));
            assert_eq!(process.input(b"late"), Err(Error::Closed));
            if locked {
                portal.borrow_mut().lock();
            }
            let auth = portal
                .borrow_mut()
                .can_display(process.invocation(), process.route());
            assert_eq!(auth.is_ok(), !locked);
            if auth.is_ok() {
                assert_eq!(process.terminal().stdout(), b"ABC");
            }
            drop(process);
            assert_eq!(portal.borrow().invocation(), None);
        }
    }
}

#[path = "../../apps/compat/agent.rs"]
pub mod agent;
#[path = "../../apps/compat/installed.rs"]
pub mod installed;
#[path = "../../services/adaptive/library.rs"]
pub mod library;

#[cfg(test)]
mod conversations;
#[path = "../../services/adaptive/portal.rs"]
pub mod portal;

#[path = "../../services/adaptive/appview.rs"]
pub mod appview;
#[path = "../../services/adaptive/drawer.rs"]
pub mod drawer;
#[path = "../../services/adaptive/launch.rs"]
pub mod launch;
#[allow(unused_attributes)]
#[path = "../../services/adaptive/lib.rs"]
pub mod services;
#[path = "../../services/adaptive/surface.rs"]
pub mod surface;

pub mod monitor;
