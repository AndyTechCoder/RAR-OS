//! Trusted session coordinator for the one-shot virtual-board profile.
//! Only the trusted shell may admit a connection, after the local user
//! approves a single job. Giving an offer never grants document access.
//! Callers with an SDK view cannot create a pairing or enroll an account.
#![forbid(unsafe_code)]
use super::{
    broker::{Actor, Broker, Origin, Package},
    dhcp::Pool,
    dns::Zone,
    identity::Provider,
    keys::{self, Hash},
    link::{Allowance, Error, Link, Profile, Role, Stage, Stats},
    mobile::{self, Mobile, Notice, Scope, Ticket},
    offer::{Decision, Offer},
    transfer::{Receive, Send},
    wire::Frame,
};

const SERVICE: [u8; 16] = *b"Device01Service2";
pub const UPLOAD: &str = "Saved on paired device";
pub const DOWNLOAD: &str = "Saved in Journal";
pub const TITLE: &str = "Field notes";

type Result<T> = core::result::Result<T, Error>;

/// A single-owner, nonblocking NIC. The service never receives an address,
/// path, register selector or additional permission from the peer.
pub trait Adapter {
    fn now(&self) -> u64;
    fn idle(&mut self);
    fn receive(&mut self, frame: &mut Frame) -> Result<Option<usize>>;
    fn send(&mut self, frame: &[u8]) -> Result<()>;
    /// Poll the trusted receiver sheet on the authenticated offer. No
    /// response yet means that the transport must keep servicing ACKs.
    fn review(&mut self, size: u32, digest: &Hash, end: u64) -> Result<Option<bool>>;
    fn commit(&mut self, document: &[u8], end: u64) -> Result<()>;
    fn transition(&mut self, stage: Stage) -> Result<()>;
}

pub struct Enrollment {
    pub pair: Hash,
    pub local: Hash,
}
impl Drop for Enrollment {
    fn drop(&mut self) {
        keys::clear(&mut self.pair);
        keys::clear(&mut self.local);
    }
}

fn notify(now: u64, b: &mut Broker, a: Actor, body: &str) -> mobile::Result<()> {
    let end = now.checked_add(500).ok_or(mobile::Error::Clock)?;
    let access = b.consent(now, a, Scope::Notify, end, 1)?;
    let notice = Notice {
        id: 1,
        title: TITLE,
        body,
        at: now,
        until: end,
    };
    b.view(now, a)?.notify(access, notice)?;
    let alert = b.deliver(now)?.ok_or(mobile::Error::Unavailable)?;
    if alert.actor != a
        || alert.id != 1
        || alert.title() != TITLE
        || alert.body() != body
        || b.deliver(now)?.is_some()
    {
        return Err(mobile::Error::Denied);
    }
    b.revoke(now, a, Scope::Notify)?;
    Ok(())
}

pub enum Action<'a> {
    Upload(&'a [u8]),
    Download(u32),
}

enum Job<'a> {
    Sender(Send<'a>, Ticket),
    Receiver(Receive, Provider, u32),
}

pub struct Receipt {
    pub reference: u32,
    pub stats: Stats,
    pub elapsed: u32,
    pub alert: &'static str,
}

fn reference(token: u32) -> [u8; 16] {
    let mut tag = *b"RAR receipt 0000";
    tag[12..].copy_from_slice(&token.to_be_bytes());
    tag
}

pub fn exchange(
    device: &mut impl Adapter,
    pool: Pool,
    fixture: Enrollment,
    action: Action<'_>,
    // Exclusive kernel deadline measured before granting the adapter.
    lease: u64,
) -> Result<Receipt> {
    let role = match action {
        Action::Upload(_) => Role::Client,
        Action::Download(_) => Role::Service,
    };
    if keys::equal(&fixture.pair, &[0; 32])
        || keys::equal(&fixture.local, &[0; 32])
        || keys::equal(&fixture.pair, &fixture.local)
    {
        return Err(Error::Invalid);
    }
    let zone = Zone::new("_rar._tcp.lab.test", "peer.lab.test", pool.server.ip, 9443)?;
    let config = Profile::new(pool, zone, 51012)?;
    let (_, peer) = config.endpoints(role);
    let start = device.now();
    let end = start.checked_add(6000).ok_or(Error::Expired)?.min(lease);
    let mut clock = Window::new(start, end)?;
    if let Action::Upload(data) = &action
        && !(1..=super::transfer::MAX_BYTES).contains(&data.len())
    {
        return Err(Error::Invalid);
    }
    let derive = |purpose: &[u8]| keys::hmac(&fixture.local, &[b"RAR local session v0", purpose]);
    let issuer = || {
        Provider::new(
            SERVICE,
            keys::hmac(&fixture.pair, &[b"RAR identity fixture v0"]),
        )
    };
    let mut b = Broker::new(derive(b"broker"), start).map_err(Error::Policy)?;
    let owner = b
        .enroll(start, derive(b"owner")[..16].try_into().unwrap())
        .map_err(Error::Policy)?;
    let pkg = Package::new(
        Origin::Native,
        &keys::digest(&[b"RAR built in field notes v0"]),
        "rar.notes",
    )
    .map_err(Error::Policy)?;
    b.activate(start, owner).map_err(Error::Policy)?;
    let actor = b.launch(start, pkg, 1).map_err(Error::Policy)?;
    b.focus(start, Some(actor)).map_err(Error::Policy)?;
    b.pair(start, issuer().map_err(Error::Policy)?, peer)
        .map_err(Error::Policy)?;
    let t = b
        .consent(start, actor, Scope::Paired, end, 1)
        .map_err(Error::Policy)?;
    let permit = b
        .transfer(start, actor, t, SERVICE, peer)
        .map_err(Error::Policy)?;
    let mut link = Link::new(
        &mut b,
        permit,
        config,
        role,
        start,
        keys::hmac(&fixture.pair, &[b"RAR transfer TLS PSK v0"]),
        derive(b"link"),
        Allowance::LAB,
        Allowance::LAB,
    )?;
    let mut offer = Offer::new(
        &link,
        role,
        match &action {
            Action::Upload(bytes) => Some(*bytes),
            Action::Download(_) => None,
        },
    )?;
    // This provider is local. It never sees a sign-in request until the
    // authenticated receiver has explicitly approved the proposed copy.
    let mut provider = if role == Role::Service {
        Some(issuer().map_err(Error::Policy)?)
    } else {
        None
    };
    let mut job = None;
    drop(fixture);
    let mut committing = false;
    let result = (|| {
        let mut sent_stage = None;
        let mut frame = [0; 1514];
        // Bound attempts even if a failing timer never advances. The kernel
        // independently revokes the device at either its time or trap limit.
        for _ in 0..65536 {
            clock.check(device.now())?;
            let mut worked = false;
            for _ in 0..4 {
                let Some(n) = device.receive(&mut frame)? else {
                    break;
                };
                let data = frame.get(..n).ok_or(Error::Device)?;
                link.receive(&mut b, clock.check(device.now())?, data)?;
                worked = true;
            }
            let now = clock.check(device.now())?;
            let mut declined = false;
            let done = match &mut job {
                None => {
                    let decision = offer.poll(&mut link, &mut b, now, |size, digest| {
                        if role != Role::Service {
                            return Err(Error::Invalid);
                        }
                        device.review(size, digest, clock.until)
                    })?;
                    let t = clock.check(device.now())?;
                    match decision {
                        Decision::Pending => {}
                        Decision::Declined => declined = true,
                        Decision::Approved => {
                            clock.accept(t)?;
                            job = Some(match action {
                                Action::Upload(data) => {
                                    let access = b
                                        .consent(t, actor, Scope::SignIn, clock.until, 1)
                                        .map_err(Error::Policy)?;
                                    if b.view(t, actor)
                                        .map_err(Error::Policy)?
                                        .subject(access, SERVICE)
                                        .is_ok()
                                    {
                                        return Err(Error::Authentication);
                                    }
                                    Job::Sender(
                                        Send::new(
                                            &mut link, &mut b, t, actor, access, SERVICE, data,
                                        )?,
                                        access,
                                    )
                                }
                                Action::Download(nonce) => {
                                    let approval = offer.take_approval(&link)?;
                                    Job::Receiver(
                                        Receive::new(
                                            &mut link,
                                            &mut b,
                                            t,
                                            SERVICE,
                                            reference(nonce),
                                        )?
                                        .with_approval(approval),
                                        provider.take().ok_or(Error::Invalid)?,
                                        nonce,
                                    )
                                }
                            });
                        }
                    }
                    false
                }
                Some(Job::Sender(tx, _)) => tx.poll(&mut link, &mut b, now)?,
                Some(Job::Receiver(rx, provider, _)) => {
                    rx.poll(&mut link, &mut b, now, provider, |doc| {
                        clock.check(device.now())?;
                        committing = true;
                        device.commit(doc, clock.until)?;
                        clock.check(device.now())?;
                        Ok(())
                    })?
                }
            };
            clock.check(device.now())?;
            if sent_stage != Some(link.stage()) {
                sent_stage = Some(link.stage());
                device.transition(link.stage())?;
            }
            let now = clock.check(device.now())?;
            if declined {
                link.finish(&mut b, now)?;
                return Err(Error::Cancelled);
            }
            if done {
                let (nonce, alert) = match job.as_ref().ok_or(Error::Invalid)? {
                    Job::Sender(tx, access) => {
                        let tag = tx.reference().ok_or(Error::Authentication)?;
                        let n = u32::from_be_bytes(tag[12..].try_into().unwrap());
                        if tag != reference(n) {
                            return Err(Error::Authentication);
                        }
                        b.view(now, actor)
                            .map_err(Error::Policy)?
                            .subject(*access, SERVICE)
                            .map_err(Error::Policy)?;
                        (n, UPLOAD)
                    }
                    Job::Receiver(rx, _, nonce) if rx.accepted() => (*nonce, DOWNLOAD),
                    _ => return Err(Error::Invalid),
                };
                let stats = link.finish(&mut b, now)?;
                if !(stats.lease && stats.neighbour && stats.echo && stats.srv && stats.address)
                    || stats.records < 4
                    || stats.tx == 0
                    || stats.rx == 0
                {
                    return Err(Error::Discovery);
                }
                notify(now, &mut b, actor, alert).map_err(Error::Policy)?;
                clock.check(device.now())?;
                return Ok(Receipt {
                    reference: nonce,
                    stats,
                    elapsed: (now - start) as u32,
                    alert,
                });
            }
            for _ in 0..4 {
                let Some(n) = link.emit(&mut b, clock.check(device.now())?, &mut frame)? else {
                    break;
                };
                clock.check(device.now())?;
                device.send(&frame[..n])?;
                worked = true;
            }
            if !worked {
                device.idle();
            }
        }
        Err(Error::Timeout)
    })();
    // Preserve uncertainty through every exit, including device failures
    // after a complete write and failures during receipt verification.
    let exposed = match &job {
        Some(Job::Sender(tx, _)) => tx.uncertain() || tx.reference().is_some(),
        Some(Job::Receiver(_, _, _)) => committing,
        None => false,
    };
    if exposed && result.is_err() {
        Err(Error::Uncertain)
    } else {
        result
    }
}

struct Window {
    last: u64,
    until: u64,
    lease: u64,
}
impl Window {
    fn new(start: u64, lease: u64) -> Result<Self> {
        if start >= lease {
            return Err(Error::Expired);
        }
        Ok(Self {
            last: start,
            until: start.saturating_add(1200).min(lease),
            lease,
        })
    }
    fn check(&mut self, t: u64) -> Result<u64> {
        if t < self.last || t >= self.lease {
            return Err(Error::Expired);
        }
        if t >= self.until {
            return Err(Error::Timeout);
        }
        self.last = t;
        Ok(t)
    }
    fn accept(&mut self, t: u64) -> Result<()> {
        self.check(t)?;
        self.until = t.saturating_add(1700).min(self.lease);
        Ok(())
    }
}
