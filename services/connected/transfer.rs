//! Single framed request and authenticated application receipt. No arbitrary
//! paths, no automatic retry after uncertain completion.
#![forbid(unsafe_code)]
use super::{
    broker::{Actor, Broker},
    identity::{Provider, REQUEST, RESPONSE},
    keys::{self, Hash},
    link::{Error, Link, Stage},
    mobile::{Service, Ticket},
    wire::{dword, put32},
};
type Result<T> = core::result::Result<T, Error>;
pub const MAX_BYTES: usize = 16384;
const HEADER: usize = 60 + REQUEST;
const RECEIPT: usize = 76 + RESPONSE;

fn unexpected(link: &mut Link, broker: &mut Broker, now: u64) -> Result<()> {
    let mut extra = [0; 1];
    if link.read(broker, now, &mut extra)? != 0 {
        return Err(Error::Invalid);
    }
    Ok(())
}

/// Bare codecs exist only in the transport conformance build.
enum Binding {
    Authorized(super::offer::Approval),
    #[cfg(test)]
    Conformance,
}
impl Binding {
    fn check(&self, operation: &Hash, size: usize, digest: &[u8]) -> Result<()> {
        match self {
            Self::Authorized(a) if a.matches(operation, size, digest) => Ok(()),
            Self::Authorized(_) => Err(Error::Authentication),
            #[cfg(test)]
            Self::Conformance => Ok(()),
        }
    }
}

pub struct Send<'a> {
    header: [u8; HEADER],
    data: &'a [u8],
    sent: usize,
    rotated: bool,
    reply: [u8; RECEIPT],
    received: usize,
    verified: bool,
    failed: bool,
    operation: Hash,
    actor: Actor,
    access: Ticket,
    service: Service,
}
impl Drop for Send<'_> {
    fn drop(&mut self) {
        keys::clear(&mut self.header);
        keys::clear(&mut self.reply);
    }
}
impl<'a> Send<'a> {
    #[cfg(test)]
    pub(super) fn new(
        link: &mut Link,
        broker: &mut Broker,
        now: u64,
        actor: Actor,
        access: Ticket,
        service: Service,
        data: &'a [u8],
    ) -> Result<Self> {
        Self::build(
            link,
            broker,
            now,
            actor,
            access,
            service,
            data,
            Binding::Conformance,
        )
    }
    pub(super) fn approved(
        link: &mut Link,
        broker: &mut Broker,
        now: u64,
        actor: Actor,
        access: Ticket,
        service: Service,
        data: &'a [u8],
        approval: super::offer::Approval,
    ) -> Result<Self> {
        Self::build(
            link,
            broker,
            now,
            actor,
            access,
            service,
            data,
            Binding::Authorized(approval),
        )
    }
    fn build(
        link: &mut Link,
        broker: &mut Broker,
        now: u64,
        actor: Actor,
        access: Ticket,
        service: Service,
        data: &'a [u8],
        binding: Binding,
    ) -> Result<Self> {
        if data.is_empty() || data.len() > MAX_BYTES {
            return Err(Error::Invalid);
        }
        let digest = keys::digest(&[data]);
        binding.check(&link.operation(), data.len(), &digest)?;
        let mut challenge = link.request(broker, now, actor, access, service)?;
        let mut header = [0; HEADER];
        header[..8].copy_from_slice(b"RARDROP0");
        put32(&mut header, 8, data.len() as u32);
        header[12..28].copy_from_slice(&keys::digest(&[&challenge])[..16]);
        header[28..60].copy_from_slice(&digest);
        header[60..].copy_from_slice(&challenge);
        keys::clear(&mut challenge);
        Ok(Self {
            header,
            data,
            sent: 0,
            rotated: false,
            reply: [0; RECEIPT],
            received: 0,
            verified: false,
            failed: false,
            operation: link.operation(),
            actor,
            access,
            service,
        })
    }
    pub fn uncertain(&self) -> bool {
        self.sent != 0 && !self.verified
    }
    pub fn reference(&self) -> Option<[u8; 16]> {
        if self.verified && !self.failed {
            Some(self.reply[60..76].try_into().unwrap())
        } else {
            None
        }
    }
    fn drive(&mut self, link: &mut Link, b: &mut Broker, now: u64) -> Result<bool> {
        if self.sent < HEADER {
            self.sent += link.write(b, now, &self.header[self.sent..])?;
            return Ok(false);
        }
        // Exercise an actual cross-direction rekey in the middle of a
        // request. Neither fragment boundaries nor TLS keys delimit files.
        if !self.rotated {
            self.rotated = link.rotate(b, now)?;
            return Ok(false);
        }
        if self.sent < HEADER + self.data.len() {
            self.sent += link.write(b, now, &self.data[self.sent - HEADER..])?;
            return Ok(false);
        }
        if self.received < RECEIPT {
            self.received += link.read(b, now, &mut self.reply[self.received..])?;
            if self.received < RECEIPT {
                if link.remote_closed() {
                    return Err(Error::Closed);
                }
                return Ok(false);
            }
            if &self.reply[..8] != b"RARGOT00"
                || !keys::equal(&self.reply[8..60], &self.header[8..60])
                || self.reply[60..76] == [0; 16]
            {
                return Err(Error::Authentication);
            }
        }
        unexpected(link, b, now)?;
        link.close(b, now)?;
        if link.stage() == Stage::Drained && !self.verified {
            b.complete(
                now,
                self.actor,
                self.access,
                self.service,
                &self.reply[76..],
            )
            .map_err(Error::Policy)?;
            self.verified = true;
        }
        Ok(self.verified)
    }
    pub fn poll(&mut self, link: &mut Link, b: &mut Broker, now: u64) -> Result<bool> {
        if !keys::equal(&self.operation, &link.operation()) {
            return Err(Error::Policy(super::mobile::Error::Denied));
        }
        if self.failed {
            return Err(Error::Cancelled);
        }
        let result = self.drive(link, b, now);
        if result.is_err() {
            self.failed = true;
            link.cancel();
        }
        result
    }
}

pub struct Receive {
    binding: Binding,
    operation: Hash,
    header: [u8; HEADER],
    data: [u8; MAX_BYTES],
    used: usize,
    length: usize,
    reply: [u8; RECEIPT],
    sent: usize,
    reference: [u8; 16],
    accepted: bool,
    failed: bool,
}
impl Drop for Receive {
    fn drop(&mut self) {
        keys::clear(&mut self.header);
        keys::clear(&mut self.data);
        keys::clear(&mut self.reply);
    }
}
impl Receive {
    #[cfg(test)]
    pub(super) fn new(
        link: &mut Link,
        broker: &mut Broker,
        now: u64,
        service: Service,
        reference: [u8; 16],
    ) -> Result<Self> {
        Self::build(link, broker, now, service, reference, Binding::Conformance)
    }
    pub(super) fn approved(
        link: &mut Link,
        broker: &mut Broker,
        now: u64,
        service: Service,
        reference: [u8; 16],
        approval: super::offer::Approval,
    ) -> Result<Self> {
        Self::build(
            link,
            broker,
            now,
            service,
            reference,
            Binding::Authorized(approval),
        )
    }
    fn build(
        link: &mut Link,
        broker: &mut Broker,
        now: u64,
        service: Service,
        reference: [u8; 16],
        binding: Binding,
    ) -> Result<Self> {
        if reference == [0; 16] {
            return Err(Error::Invalid);
        }
        let operation = link.reserve(broker, now, service)?;
        Ok(Self {
            binding,
            operation,
            header: [0; HEADER],
            data: [0; MAX_BYTES],
            used: 0,
            length: 0,
            reply: [0; RECEIPT],
            sent: 0,
            reference,
            accepted: false,
            failed: false,
        })
    }
    pub fn accepted(&self) -> bool {
        self.accepted
    }
    pub fn digest(&self) -> Option<Hash> {
        self.accepted
            .then(|| self.header[28..60].try_into().unwrap())
    }
    fn drive(
        &mut self,
        link: &mut Link,
        b: &mut Broker,
        now: u64,
        issuer: &mut Provider,
        accept: impl FnOnce(&[u8]) -> Result<()>,
    ) -> Result<bool> {
        if !link.serves(issuer.id) {
            return Err(Error::Authentication);
        }
        if self.used < HEADER {
            self.used += link.read(b, now, &mut self.header[self.used..])?;
            if self.used < HEADER {
                if link.remote_closed() {
                    return Err(Error::Closed);
                }
                return Ok(false);
            }
            self.length = dword(&self.header, 8) as usize;
            if &self.header[..8] != b"RARDROP0"
                || !(1..=MAX_BYTES).contains(&self.length)
                || !keys::equal(
                    &self.header[12..28],
                    &keys::digest(&[&self.header[60..]])[..16],
                )
            {
                return Err(Error::Invalid);
            }
            self.binding
                .check(&self.operation, self.length, &self.header[28..60])?;
        }
        if self.used < HEADER + self.length {
            self.used += link.read(b, now, &mut self.data[self.used - HEADER..self.length])?;
            if self.used < HEADER + self.length {
                if link.remote_closed() {
                    return Err(Error::Closed);
                }
                return Ok(false);
            }
        }
        unexpected(link, b, now)?;
        if !self.accepted {
            if !link.ready_for_decision() {
                return Err(Error::Invalid);
            }
            if !keys::equal(
                &keys::digest(&[&self.data[..self.length]]),
                &self.header[28..60],
            ) {
                return Err(Error::Authentication);
            }
            let mut answer = issuer.answer(&self.header[60..]).map_err(Error::Policy)?;
            if let Err(e) = accept(&self.data[..self.length]) {
                keys::clear(&mut answer);
                return Err(e);
            }
            self.accepted = true;
            self.reply[..8].copy_from_slice(b"RARGOT00");
            self.reply[8..60].copy_from_slice(&self.header[8..60]);
            self.reply[60..76].copy_from_slice(&self.reference);
            self.reply[76..].copy_from_slice(&answer);
            keys::clear(&mut answer);
            keys::clear(&mut self.data[..self.length]);
        }
        if self.sent < RECEIPT {
            self.sent += link.write(b, now, &self.reply[self.sent..])?;
            return Ok(false);
        }
        link.close(b, now)?;
        Ok(link.stage() == Stage::Drained)
    }
    pub fn poll(
        &mut self,
        link: &mut Link,
        b: &mut Broker,
        now: u64,
        issuer: &mut Provider,
        accept: impl FnOnce(&[u8]) -> Result<()>,
    ) -> Result<bool> {
        if !keys::equal(&self.operation, &link.operation()) {
            return Err(Error::Policy(super::mobile::Error::Denied));
        }
        if self.failed {
            return Err(Error::Cancelled);
        }
        let result = self.drive(link, b, now, issuer, accept);
        if result.is_err() {
            self.failed = true;
            link.cancel();
            keys::clear(&mut self.data);
        }
        result
    }
}
