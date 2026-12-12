//! The shell selects a local Notes document. Only the dedicated service
//! touches its adapter. The peer never chooses a path or storage command.
use crate::{
    connected::{
        dhcp::Pool,
        keys,
        link::{Error, Stage},
        paired::{self, Action, Adapter, Enrollment},
        wire::{Frame, Host},
    },
    native::{abi::*, call, exit, line, park, read, ticks, yield_now},
    nic::Port,
    services::{
        connector,
        share::{Feedback, Review},
        terminal::Text,
        tree::Tree,
        ui::Preferences,
    },
    storage, video,
};
use core::fmt::Write;

const POOL: Pool = Pool {
    server: Host {
        mac: SERVICE_MAC,
        ip: [192, 0, 2, 22],
    },
    client: Host {
        mac: CLIENT_MAC,
        ip: [192, 0, 2, 21],
    },
};

const STAGE: u32 = 0x1000;
const SAVE: u32 = 0x2000;
const SAVED: u32 = 0x2001;
const DONE: u32 = 0x3000;
const FAIL: u32 = 0x4000;
const MAX: usize = MAIL_BYTES as usize;

const CHECK: u32 = 0x5000;
const YES: u32 = 0x5001;
const NO: u32 = 0x5002;
const OFFLINE: u32 = 0x5003;
const RELEASE: u32 = 0x5004;

type Outcome<T> = Result<T, Error>;
fn limit(end: u64) -> Outcome<u64> {
    let t = ticks();
    if t < end { Ok(t) } else { Err(Error::Expired) }
}
fn send(to: u64, word: u32, end: u64) -> Outcome<()> {
    let end = end.min(ticks().saturating_add(100));
    loop {
        limit(end)?;
        match call(SEND, to, word.into()) {
            RETRY => yield_now(),
            0 => return limit(end).map(|_| ()),
            _ => return Err(Error::Device),
        }
    }
}
fn try_recv(from: u64, end: u64) -> Outcome<Option<u32>> {
    limit(end)?;
    let word = call(RECV, from, 0);
    limit(end)?;
    if word == RETRY {
        return Ok(None);
    }
    Ok(Some(u32::try_from(word).map_err(|_| Error::Device)?))
}
fn recv(from: u64, end: u64) -> Outcome<u32> {
    loop {
        if let Some(word) = try_recv(from, end)? {
            return Ok(word);
        }
        park((end - limit(end)?).min(10));
    }
}
fn send_time(to: u64, value: u64, end: u64) -> Outcome<()> {
    send(to, (value >> 32) as u32, end)?;
    send(to, value as u32, end)
}
fn recv_time(from: u64, end: u64) -> Outcome<u64> {
    Ok((u64::from(recv(from, end)?) << 32) | u64::from(recv(from, end)?))
}

fn publish(bytes: &[u8]) -> Result<(), Error> {
    if bytes.len() > MAX {
        return Err(Error::Invalid);
    }
    // SAFETY: this fixed RW/NX scratch is shared only by the two roles.
    // No Rust reference to it escapes and messages order ownership.
    for (i, &v) in bytes.iter().enumerate() {
        unsafe {
            (MAIL as *mut u8).add(i).write_volatile(v);
        }
    }
    Ok(())
}

fn take(out: &mut [u8]) -> Result<(), Error> {
    if out.is_empty() || out.len() > MAX {
        return Err(Error::Invalid);
    }
    // SAFETY: copy first, erase, then validate the private copy.
    for (i, v) in out.iter_mut().enumerate() {
        unsafe {
            let at = (MAIL as *mut u8).add(i);
            *v = at.read_volatile();
            at.write_volatile(0);
        }
    }
    Ok(())
}

struct Driver {
    port: Port,
    lease: u64,
    prompted: bool,
}
impl Adapter for Driver {
    fn now(&self) -> u64 {
        ticks()
    }
    fn idle(&mut self) {
        park(1);
    }
    fn receive(&mut self, frame: &mut Frame) -> Result<Option<usize>, Error> {
        self.port.receive(frame).map_err(|_| Error::Device)
    }
    fn send(&mut self, frame: &[u8]) -> Outcome<()> {
        self.port.send(frame).map_err(|_| Error::Device)
    }
    fn review(&mut self, size: u32, digest: &keys::Hash, end: u64) -> Outcome<Option<bool>> {
        if end > self.lease {
            return Err(Error::Expired);
        }
        if !self.prompted {
            self.prompted = true;
            send(0, CHECK, end)?;
            send_time(0, end, end)?;
            send(0, size, end)?;
            for data in digest.chunks_exact(4) {
                send(0, u32::from_be_bytes(data.try_into().unwrap()), end)?;
            }
        }
        match try_recv(0, end)? {
            Some(YES) => Ok(Some(true)),
            Some(NO) => Ok(Some(false)),
            Some(_) => Err(Error::Device),
            None => Ok(None),
        }
    }
    fn commit(&mut self, document: &[u8], end: u64) -> Outcome<()> {
        if end > self.lease || !self.prompted {
            return Err(Error::Invalid);
        }
        limit(end)?;
        publish(document)?;
        send(0, SAVE, end)?;
        send_time(0, end, end)?;
        send(0, document.len() as u32, end)?;
        if recv(0, end)? != SAVED {
            return Err(Error::Device);
        }
        Ok(())
    }
    fn transition(&mut self, stage: Stage) -> Outcome<()> {
        send(0, STAGE + stage as u32, self.lease)
    }
}

struct Body([u8; MAX]);
impl Drop for Body {
    fn drop(&mut self) {
        keys::clear(&mut self.0);
    }
}

fn service(role: u32) -> Outcome<paired::Receipt> {
    let end = ticks().saturating_add(500);
    let lease = recv_time(0, end)?;
    if lease > ticks().saturating_add(6000) {
        return Err(Error::Invalid);
    }
    let end = end.min(lease);
    let input = recv(0, end)?;
    let mut credentials = Enrollment {
        pair: [0; 32],
        local: [0; 32],
    };
    for seed in [&mut credentials.pair, &mut credentials.local] {
        for word in seed.chunks_exact_mut(4) {
            word.copy_from_slice(&recv(0, end)?.to_be_bytes());
        }
    }
    let mut payload = Body([0; MAX]);
    let (mac, action) = match role {
        1 => {
            let bytes = payload.0.get_mut(..input as usize).ok_or(Error::Invalid)?;
            take(bytes)?;
            (CLIENT_MAC, Action::Upload(bytes))
        }
        2 => (SERVICE_MAC, Action::Download(input)),
        _ => return Err(Error::Invalid),
    };
    limit(lease)?;
    let mut device = Driver {
        port: Port::open(mac).ok_or(Error::Device)?,
        lease,
        prompted: false,
    };
    paired::exchange(&mut device, POOL, credentials, action, lease)
}

fn describe(e: Error) -> u32 {
    match e {
        Error::Device => 1,
        Error::Invalid => 2,
        Error::Expired => 3,
        Error::Timeout => 4,
        Error::Closed => 5,
        Error::Discovery => 6,
        Error::Budget => 7,
        Error::Cancelled => 8,
        Error::Authentication => 9,
        Error::Uncertain => 14,
        Error::Transport(_) => 10,
        Error::Secure(_) => 11,
        Error::Policy(_) => 12,
    }
}

/// The shell first retires an idle worker on an offline decision. There
/// must never be a grant probe on that path. Final status is sent only
/// after the worker has lost all access to the adapter.
pub fn worker() -> ! {
    let Ok(role) = recv(0, u64::MAX) else { exit() };
    let words = if role == OFFLINE {
        assert_eq!(call(WIRE, 0, 0), DENIED);
        [OFFLINE, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
    } else {
        let result = service(role);
        let _ = publish(&[0; MAX]);
        let retired = call(LINK, 0, 0) == 0;
        assert_eq!(call(WIRE, 0, 0), DENIED);
        match result {
            Ok(r) if retired => {
                let s = r.stats;
                [
                    DONE,
                    r.reference,
                    r.elapsed,
                    s.tx,
                    s.rx,
                    s.dropped,
                    s.records,
                    s.tcp.retries,
                    s.tcp.out_of_order,
                    s.tcp.duplicates,
                    if r.alert == paired::UPLOAD { 1 } else { 2 },
                ]
            }
            other => [
                FAIL + other.err().map_or(14, describe),
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
            ],
        }
    };
    let end = ticks().saturating_add(500);
    let count = if words[0] == DONE { words.len() } else { 1 };
    for v in &words[..count] {
        if send(0, *v, end).is_err() {
            exit();
        }
    }
    let _ = recv(0, end);
    exit()
}

fn retire(connected: bool, end: u64) -> Outcome<()> {
    if connected && call(LINK, 0, 0) != DENIED {
        return Err(Error::Device);
    }
    send(3, RELEASE, end)?;
    while call(LIVE, 0, 0) & 8 != 0 {
        limit(end)?;
        yield_now();
    }
    if call(SEND, 3, 0) != DEAD || call(RECV, 3, 0) != DEAD || call(WIRE, 0, 0) != DENIED {
        return Err(Error::Device);
    }
    line(b"RAR-LINK:RETIRED");
    Ok(())
}

/// Public test challenges are separate from the ephemeral pairing and
/// endpoint material. No pair seed crosses the controller's output.
fn seed(end: u64) -> Outcome<u32> {
    struct Hex([u8; 8]);
    impl Drop for Hex {
        fn drop(&mut self) {
            keys::clear(&mut self.0);
        }
    }
    let mut value = Hex([0; 8]);
    line(b"RAR-LAB:SEED");
    for byte in &mut value.0 {
        *byte = read(end)
            .filter(u8::is_ascii_hexdigit)
            .ok_or(Error::Invalid)?;
    }
    if read(end) != Some(b'\n') {
        return Err(Error::Invalid);
    }
    limit(end)?;
    let digits = core::str::from_utf8(&value.0).map_err(|_| Error::Invalid)?;
    u32::from_str_radix(digits, 16).map_err(|_| Error::Invalid)
}
struct Words([u32; 16]);
impl Drop for Words {
    fn drop(&mut self) {
        self.0.fill(0);
        core::hint::black_box(&self.0);
    }
}

#[derive(Default)]
struct Progress {
    active: bool,
    possible: bool,
}

fn begin(
    review: &mut Review,
    source: Option<&[u8]>,
    token: u32,
    state: &mut Progress,
) -> Outcome<u64> {
    let end = review.deadline();
    let mut words = Words([0; 16]);
    for word in &mut words.0 {
        *word = seed(end)?;
    }
    let lease = review
        .activate(source, ticks())
        .map_err(|_| Error::Expired)?;
    let (role, input) = if let Some(data) = source {
        publish(data)?;
        (1, data.len() as u32)
    } else {
        (2, token)
    };
    if call(LINK, role, 0) != 0 {
        return Err(Error::Device);
    }
    state.active = true;
    assert_eq!(call(WIRE, 0, 0), DENIED);
    send(3, role as u32, lease)?;
    send_time(3, lease, lease)?;
    send(3, input, lease)?;
    for word in &mut words.0 {
        send(3, *word, lease)?;
        *word = 0;
    }
    Ok(lease)
}

const START: &str = "North pier walk\nRoute  ";
fn note(token: u32) -> Text<MAX> {
    let mut text = Text::<MAX>::new();
    writeln!(&mut text, "{START}{token:08x}").unwrap();
    text.push("Meet by the jetty at nine.\nBring a flask and the red map.\n\nTide samples\n")
        .unwrap();
    for i in 0..512u32 {
        let level = 120 + ((i * 37 + token % 93) % 189);
        writeln!(&mut text, "Point {i:03}  Tide {level:03} cm").unwrap();
    }
    text
}

fn proof(tree: &Tree<'_>) -> u32 {
    let id = tree.resolve(0, "Journal/Field notes").unwrap();
    measured(tree, id);
    id
}
fn measured(tree: &Tree<'_>, id: u32) {
    let data = tree.get(id).unwrap().data;
    let mut result = Text::<128>::new();
    write!(&mut result, "RAR-LINK:FILE={},", data.len()).unwrap();
    for byte in keys::digest(&[data]) {
        write!(&mut result, "{byte:02x}").unwrap();
    }
    line(result.as_str().as_bytes());
}

fn question(review: &mut Review, trigger: &[u8]) -> Outcome<bool> {
    let end = review.deadline();
    let mut first = true;
    let mut paint = true;
    for _ in 0..24 {
        if paint && !video::nearby(review.scene()) {
            return Err(Error::Device);
        }
        limit(end)?;
        line(if first { trigger } else { b"RAR-LAB:DECISION" });
        first = false;
        let mut bytes = [0u8; 11];
        let mut n = 0;
        while n < bytes.len() {
            bytes[n] = read(end).ok_or(Error::Timeout)?;
            n += 1;
            if connector::expected(&bytes[..n]).map_err(|_| Error::Invalid)? == Some(n) {
                break;
            }
        }
        let f = connector::parse(&bytes[..n]).map_err(|_| Error::Invalid)?;
        match review.frame(f, limit(end)?).map_err(|_| Error::Invalid)? {
            Feedback::Answer(yes) => {
                if !video::nearby(review.scene()) {
                    return Err(Error::Device);
                }
                limit(end)?;
                return Ok(yes);
            }
            Feedback::Stale => {
                line(b"RAR-LINK:STALE");
                paint = false;
            }
            Feedback::Draw => paint = true,
        }
    }
    Err(Error::Budget)
}

fn proposal(review: &mut Review, lease: u64, token: u32) -> Outcome<Option<keys::Hash>> {
    let end = recv_time(3, lease)?;
    if end > lease {
        return Err(Error::Expired);
    }
    let size = recv(3, end)?;
    let mut digest = [0; 32];
    let result = (|| {
        for word in digest.chunks_exact_mut(4) {
            word.copy_from_slice(&recv(3, end)?.to_be_bytes());
        }
        review
            .offer(size, digest, end, limit(end)?)
            .map_err(|_| Error::Invalid)?;
        let yes = question(review, b"RAR-LAB:OFFER")?;
        line(if yes {
            b"RAR-LINK:ACCEPT"
        } else {
            b"RAR-LINK:DECLINE"
        });
        send(3, if yes { YES } else { NO }, end)?;
        // Lab observation only. Keep the raw offer out of the trace.
        Ok((!yes).then(|| {
            keys::digest(&[
                b"RAR-LAB-DECLINE-1",
                &token.to_be_bytes(),
                &size.to_be_bytes(),
                &digest,
            ])
        }))
    })();
    keys::clear(&mut digest);
    result
}

fn accept(review: &mut Review, tree: &mut Tree<'_>, folder: u32, lease: u64) -> Outcome<()> {
    let end = recv_time(3, lease)?;
    if end > lease {
        return Err(Error::Expired);
    }
    let size = recv(3, end)? as usize;
    let mut private = Body([0; MAX]);
    let bytes = private.0.get_mut(..size).ok_or(Error::Invalid)?;
    take(bytes)?;
    // The trusted review verifies note text independently of the sender,
    // as well as the approved length, digest and exclusive deadline.
    review
        .start_copy(bytes, end, limit(end)?)
        .map_err(|_| Error::Invalid)?;
    let limit_write = review.deadline();
    limit(limit_write)?;
    tree.create(folder, paired::TITLE, bytes)
        .map_err(|_| Error::Device)?;
    storage::save_before(tree, limit_write).map_err(|_| Error::Uncertain)?;
    review.committed(ticks()).map_err(|_| Error::Uncertain)?;
    line(b"RAR-LINK:COMMITTED");
    // A fixed lab handshake lets the relay simulate losing the receipt
    // strictly after a durable save. It cannot choose fields or retries.
    line(b"RAR-LAB:FENCE");
    if read(limit_write) != Some(b'Y') {
        return Err(Error::Uncertain);
    }
    send(3, SAVED, limit_write).map_err(|_| Error::Uncertain)
}

fn receipt(lease: u64, client: bool) -> Outcome<Text<160>> {
    let reference = recv(3, lease)?;
    let mut counters = [0; 8];
    for value in &mut counters {
        *value = recv(3, lease)?;
    }
    let [elapsed, tx, rx, dropped, records, _, _, _] = counters;
    if elapsed >= 6000
        || !(1..=2048).contains(&tx)
        || !(1..=2048).contains(&rx)
        || dropped > rx
        || records < 4
        || recv(3, lease)? != if client { 1 } else { 2 }
    {
        return Err(Error::Invalid);
    }
    let mut record = Text::<160>::new();
    write!(&mut record, "RAR-LINK:RECEIPT={reference:08x}").unwrap();
    for n in counters {
        write!(&mut record, ",{n}").unwrap();
    }
    Ok(record)
}
fn receive(
    review: &mut Review,
    tree: &mut Tree<'_>,
    folder: u32,
    lease: u64,
    client: bool,
    token: u32,
    state: &mut Progress,
) -> Outcome<bool> {
    let mut declined = None;
    let mut saved = false;
    let mut asked = false;
    let mut last = None;
    loop {
        let message = recv(3, lease)?;
        if message == CHECK && !client && !asked && last == Some(7) {
            asked = true;
            declined = proposal(review, lease, token)?;
        } else if message == SAVE && !client && asked && !saved && last == Some(7) {
            if declined.is_some() {
                return Err(Error::Invalid);
            }
            accept(review, tree, folder, lease)?;
            saved = true;
        } else if (STAGE..=STAGE + 9).contains(&message) {
            let stage = message - STAGE;
            if last.is_some_and(|n| stage <= n) {
                return Err(Error::Invalid);
            }
            if stage == 7 && client {
                state.possible = true;
            }
            last = Some(stage);
            let mut progress = Text::<32>::new();
            write!(&mut progress, "RAR-LINK:STAGE={stage}").unwrap();
            line(progress.as_str().as_bytes());
        } else if message == DONE && (client || saved) && last == Some(9) {
            let record = receipt(lease, client)?;
            retire(true, lease)?;
            review.complete().map_err(|_| Error::Invalid)?;
            line(record.as_str().as_bytes());
            return Ok(true);
        } else if (FAIL + 1..=FAIL + 14).contains(&message) {
            retire(true, lease)?;
            match message - FAIL {
                8 if last == Some(9) && !saved && (client || declined.is_some()) => {
                    review.cancellation().map_err(|_| Error::Invalid)?;
                    line(b"RAR-LINK:CANCELLED");
                    // Match an authenticated refusal after adapter retirement.
                    // Synthetic public notes only. Never log this in a product.
                    if let Some(check) = declined {
                        let mut record = Text::<96>::new();
                        write!(&mut record, "RAR-LINK:REFUSED=").unwrap();
                        for byte in check {
                            write!(&mut record, "{byte:02x}").unwrap();
                        }
                        line(record.as_str().as_bytes());
                    }
                }
                14 => {
                    review.failed(true);
                    line(b"RAR-LINK:UNCERTAIN");
                }
                n if !saved => {
                    review.failed(false);
                    let mut reason = Text::<48>::new();
                    write!(&mut reason, "RAR-LINK:FAILED={n}").unwrap();
                    line(reason.as_str().as_bytes());
                }
                _ => return Err(Error::Uncertain),
            }
            return Ok(false);
        } else {
            return Err(Error::Invalid);
        }
    }
}

fn operate(
    review: &mut Review,
    tree: &mut Tree<'_>,
    folder: u32,
    selected: Option<u32>,
    token: u32,
    state: &mut Progress,
) -> Outcome<bool> {
    line(b"RAR-LINK:PREPARED");
    if !question(review, b"RAR-LAB:LOCAL")? {
        let end = ticks().saturating_add(200);
        send(3, OFFLINE, end)?;
        if recv(3, end)? != OFFLINE {
            return Err(Error::Device);
        }
        retire(false, end)?;
        line(b"RAR-LINK:OFFLINE");
        return Ok(false);
    }
    line(b"RAR-LINK:ALLOWED");
    let lease = begin(
        review,
        selected.map(|id| tree.get(id).unwrap().data),
        token,
        state,
    )?;
    receive(review, tree, folder, lease, selected.is_some(), token, state)
}

/// Quiesce even on incomplete prompts or truncated multi-word messages.
/// Never clear an active publisher's mailbox. OFFLINE also aborts an
/// outstanding adapter review, where it is neither a grant nor a commit.
fn interrupt(active: bool) -> Outcome<()> {
    if active {
        let _ = call(LINK, 0, 0);
    }
    let end = ticks().saturating_add(if active { 1200 } else { 300 });
    if call(LIVE, 0, 0) & 8 != 0 {
        if !active {
            send(3, OFFLINE, end)?;
            if recv(3, end)? != OFFLINE {
                return Err(Error::Device);
            }
            return retire(false, end);
        }
        let _ = call(SEND, 3, OFFLINE.into());
        // Allow at most the remaining bounded service reply to drain.
        // A missing acknowledgement is also covered by the worker timer.
        while call(LIVE, 0, 0) & 8 != 0 {
            limit(end)?;
            match call(RECV, 3, 0) {
                RETRY => park(1),
                DEAD => break,
                value
                    if value == u64::from(OFFLINE)
                        || (u64::from(FAIL)..=u64::from(FAIL + 14)).contains(&value) =>
                {
                    let _ = call(SEND, 3, RELEASE.into());
                }
                _ => yield_now(),
            }
        }
    }
    if call(LIVE, 0, 0) & 8 != 0 || call(SEND, 3, 0) != DEAD || call(RECV, 3, 0) != DEAD {
        return Err(Error::Device);
    }
    line(b"RAR-LINK:RETIRED");
    Ok(())
}

fn independent_reader(received: bool, store: &mut [u8]) {
    let tree = storage::reopen_pair(store, received);
    let folder = tree.resolve(0, "Journal").unwrap();
    assert!(tree.get(folder).unwrap().directory);
    if received {
        assert_eq!(tree.count(), 2);
        proof(&tree);
        line(b"RAR-LINK:REOPENED");
    } else {
        assert_eq!(tree.count(), 1);
        assert_eq!(
            tree.resolve(folder, paired::TITLE),
            Err(crate::services::tree::Error::Missing)
        );
        line(b"RAR-LINK:UNCHANGED");
    }
}

#[inline(never)]
pub fn journey(mode: u8, token: u32) {
    assert_eq!(call(WIRE, 0, 0), DENIED);
    assert_eq!(call(DISK, 0, 0), DENIED);
    let mut store = [0; 65536];
    if matches!(mode, b'T' | b't') {
        independent_reader(mode == b'T', &mut store);
        return;
    }
    let mut tree = Tree::fresh(&mut store).unwrap();
    let folder = tree.mkdir(0, "Journal").unwrap();
    storage::start_session().unwrap();
    storage::save(&tree).unwrap();
    let client = mode == b'L';
    let selected = if client {
        let text = note(token);
        Some(
            tree.create(folder, paired::TITLE, text.as_str().as_bytes())
                .unwrap(),
        )
    } else {
        None
    };
    // Two healthy banks even on a refusal, with no silent repair on mount.
    storage::save(&tree).unwrap();
    let review = Review::new(
        Preferences::STANDARD,
        selected.map(|id| tree.get(id).unwrap().data),
        ticks(),
    )
    .unwrap();
    exchange(tree, folder, selected, token, review, true);
}

/// The native boot has no application worker. Reopen only the authenticated
/// personal documents and close storage before asking about the link.
#[cfg(not(rar_compat))]
#[inline(never)]
pub fn saved_note(token: u32) {
    assert_eq!(call(WIRE, 0, 0), DENIED);
    assert_eq!(call(DISK, 0, 0), DENIED);
    let mut store = [0; 65536];
    let mut scratch = [0; 32768];
    let tree = storage::reopen(&mut store);
    // A posted STOP is not proof that storage retired. The kernel must
    // have removed both endpoints before the note can be selected.
    let end = ticks().saturating_add(300);
    while call(LIVE, 0, 0) & 2 != 0 {
        if ticks() >= end {
            line(b"RAR-LINK:INCOMPLETE");
            exit();
        }
        yield_now();
    }
    assert_eq!(call(SEND, 1, 0), DEAD);
    assert_eq!(call(RECV, 1, 0), DEAD);
    line(b"RAR-LINK:STORAGE-CLOSED");
    let id = tree.resolve(0, "Shared card").unwrap();
    assert_eq!(tree.count(), 6);
    assert_eq!(tree.get(id).unwrap().version, 1);
    let mut notes = crate::services::workspace::Workspace::new(
        u64::from(token) + 1,
        tree,
        &mut scratch,
        id,
        false,
    )
    .unwrap();
    notes.offer_nearby(ticks()).unwrap();
    if !video::share_action(&mut notes) {
        return not_selected();
    }
    let Ok((review, tree, selected)) = notes.take_nearby(ticks()) else {
        return not_selected();
    };
    assert_eq!(id, selected);
    line(b"RAR-LINK:FROM-NOTES");
    exchange(tree, 0, Some(selected), token, review, false);
}

/// Hide the private screen even if the worker refuses to retire.
#[cfg(not(rar_compat))]
fn not_selected() {
    use crate::services::share::{Page, Scene};
    let cancelled = Scene {
        display: crate::services::workspace::PANEL,
        page: Page::Offline,
        prefs: Preferences::STANDARD,
        primary: false,
        pointer: None,
    };
    assert!(video::nearby(cancelled));
    if interrupt(false).is_err() {
        line(b"RAR-LINK:INCOMPLETE");
        exit();
    }
    line(b"RAR-LINK:NOT-SELECTED");
    line(b"RAR-LAB:OUTCOME");
    assert_eq!(read(ticks().saturating_add(500)), Some(b'Y'));
}

#[inline(never)]
fn exchange(
    mut tree: Tree<'_>,
    folder: u32,
    selected: Option<u32>,
    token: u32,
    mut review: Review,
    writable: bool,
) {
    let client = selected.is_some();
    assert!(writable || client);
    let mut state = Progress::default();
    let success = match operate(&mut review, &mut tree, folder, selected, token, &mut state) {
        Ok(saved) => saved,
        Err(error) => {
            if interrupt(state.active).is_err() {
                // Do not overwrite scratch if the publisher could still
                // be using it. The kernel revokes the link on exit.
                line(b"RAR-LINK:INCOMPLETE");
                exit();
            }
            review.interrupted(state.active, state.possible || error == Error::Uncertain);
            line(b"RAR-LINK:INTERRUPTED");
            false
        }
    };
    let _ = publish(&[0; MAX]);
    if writable {
        storage::finish_session();
    }
    if success {
        let id = if let Some(id) = selected {
            measured(&tree, id);
            id
        } else {
            proof(&tree)
        };
        let mut scratch = [0; 32768];
        let w =
            crate::services::workspace::Workspace::new(1, tree, &mut scratch, id, false).unwrap();
        video::shared(
            &w,
            if client {
                paired::UPLOAD
            } else {
                paired::DOWNLOAD
            },
        );
        line(b"RAR-LAB:SHARED");
    } else {
        assert!(video::nearby(review.scene()));
        line(b"RAR-LAB:OUTCOME");
    }
    assert_eq!(read(ticks().saturating_add(500)), Some(b'Y'));
}
