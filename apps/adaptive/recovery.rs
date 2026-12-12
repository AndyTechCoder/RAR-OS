//! Only built in the dedicated lab interruption profile. A normal volume
//! mount still requires two healthy banks and rejects a degraded tree.
#![forbid(unsafe_code)]
use super::*;
use crate::services::{font::Cache, layout::Scene, workspace::Failure};

pub(super) const INTERRUPT: u32 = 7;
pub(super) const RECOVER: u32 = 8;
const ORIGINAL: &str = "Meet on deck at nine.\nPermit ";
const NAME: &str = "Harbor log";

pub(super) fn rescue(
    disk: &mut impl Block,
    key: [u8; 32],
    scratch: &mut [u8],
) -> Result<(), Error> {
    let (mut vol, size) = Volume::mount(disk, key, scratch)?;
    if !vol.read_only() || vol.generation() != 2 {
        return Err(Error::Corrupt);
    }
    let t = Tree::open(scratch, size).map_err(|_| Error::Corrupt)?;
    if vol.commit(disk, &t, 4) != Err(Error::ReadOnly) {
        return Err(Error::Invalid);
    }
    outbox(t.snapshot());
    send(0, size as u32);
    if request() != STOP {
        return Err(Error::Invalid);
    }
    Ok(())
}

fn writer<'a>(storage: &'a mut [u8], scratch: &'a mut [u8], challenge: &str) -> Workspace<'a> {
    exchange_fixture().unwrap();
    send(1, INTERRUPT);
    assert_eq!(receive(1), 1);
    let mut t = Tree::fresh(storage).unwrap();
    let id = t.create(ROOT, NAME, ORIGINAL.as_bytes()).unwrap();
    t.create(ROOT, "Crossing", &[b'.'; 1024]).unwrap();
    let mut w = Workspace::new(1, t, scratch, id, false).unwrap();
    w.gallery = id;
    w.save(save).unwrap();
    line(b"RAR-RECOVERY:FIRST");
    w.note.select(ORIGINAL.len(), ORIGINAL.len()).unwrap();
    w.commit_text(1, TOUCH, challenge, ticks()).unwrap();
    w.save(save).unwrap();
    assert_eq!(w.note.version(), 2);
    line(b"RAR-RECOVERY:SECOND");
    let started = ticks();
    w.commit_text(1, TOUCH, "\nWind rising", started).unwrap();
    while !w.due(ticks()) {
        assert!(ticks() - started < 500);
        crate::native::park(1);
    }
    assert_eq!(w.autosave(ticks(), save), Err(Failure::Offline));
    assert!(w.dirty() && w.note.dirty() && !w.due(ticks() + 500));
    // A later edit is possible, but the gate must not issue another write
    // on either the workspace or the shared snapshot transport.
    w.commit_text(1, TOUCH, " slowly.", ticks()).unwrap();
    assert!(w.note.text().ends_with("\nWind rising slowly."));
    assert_eq!(w.save(|_| panic!()), Err(Failure::Offline));
    assert_eq!(SAVES.submit(|| panic!()), Err(FileError::Uncertain));
    line(b"RAR-RECOVERY:OFFLINE-DRAFT");
    finish_session();
    w
}

fn reader<'a>(storage: &'a mut [u8], scratch: &'a mut [u8]) -> Workspace<'a> {
    let t = reopen_with(storage, RECOVER);
    assert_eq!(t.count(), 2);
    let id = t.find(ROOT, NAME).unwrap();
    assert_eq!(
        t.get(t.find(ROOT, "Crossing").unwrap()).unwrap().data,
        &[b'.'; 1024]
    );
    let mut w = Workspace::new(2, t, scratch, id, true).unwrap();
    w.gallery = id;
    assert_eq!(w.note.version(), 2);
    let prior = w.note.text().strip_prefix(ORIGINAL).unwrap().as_bytes();
    assert!(prior.len() == 8 && prior.iter().all(u8::is_ascii_hexdigit));
    let mut report = *b"RAR-DATA:PRIOR=00000000";
    report[15..].copy_from_slice(prior);
    line(&report);
    assert_eq!(
        w.commit_text(1, TOUCH, "change", ticks()),
        Err(Failure::ReadOnly)
    );
    assert_eq!(w.save(|_| panic!()), Err(Failure::ReadOnly));
    assert!(!w.dirty());
    line(b"RAR-RECOVERY:READ-ONLY");
    w
}

#[inline(never)]
pub fn journey(mode: u8, challenge: &[u8]) {
    assert_eq!(call(DISK, 0, 0), DENIED);
    let (mut storage, mut scratch) = ([0; 4096], [0; 4096]);
    let w = match mode {
        b'D' => writer(
            &mut storage,
            &mut scratch,
            core::str::from_utf8(challenge).unwrap(),
        ),
        b'V' => reader(&mut storage, &mut scratch),
        _ => panic!(),
    };
    let screen = Scene::new(&w).g.screen;
    let mut pixels = [0; 320 * 480];
    crate::video::mode(320);
    assert!(crate::services::render::physical(
        &w,
        &mut pixels,
        &mut Cache::new(),
        screen
    ));
    crate::video::scan(w.seat.active(), &pixels, screen);
    line(b"RAR-LAB:RECOVERY-VIEW");
    assert_eq!(read(ticks().saturating_add(500)), Some(b'Y'));
}
