//! Encrypted single-note offer before the sign-in or document protocol.
//! This state never leaves the coordinator and owns no persistent grant.
#![forbid(unsafe_code)]
use super::{
    broker::Broker,
    keys::{self, Hash},
    link::{Error, Link, Role, Stage},
    transfer::MAX_BYTES,
    wire::{dword, put32},
};
type Result<T> = core::result::Result<T, Error>;
const LENGTH: usize = 44;
const ASK: &[u8; 8] = b"RARASK01";
const YES: &[u8; 8] = b"RARYES01";
const NO: &[u8; 8] = b"RARNO001";

#[derive(Clone, Copy, Eq, PartialEq)]
enum Step {
    Request,
    Offer,
    Review,
    Answer,
    Reply(bool),
    Closing,
    Finished,
}

/// The accepted digest remains private to the service until the user
/// has answered. The untrusted peer never supplies a path or label.
pub(super) struct Offer {
    operation: Hash,
    message: [u8; LENGTH],
    reply: [u8; LENGTH],
    next: Step,
    offset: usize,
}
impl Drop for Offer {
    fn drop(&mut self) {
        keys::clear(&mut self.operation);
        keys::clear(&mut self.message);
        keys::clear(&mut self.reply);
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Decision {
    Pending,
    Approved,
    Declined,
}
fn length(n: usize) -> Result<u32> {
    if (1..=MAX_BYTES).contains(&n) {
        Ok(n as u32)
    } else {
        Err(Error::Invalid)
    }
}
fn check(source: &[u8; LENGTH]) -> Result<u32> {
    if &source[..8] != ASK {
        return Err(Error::Invalid);
    }
    length(dword(source, 8) as usize)
}
fn outcome(original: &[u8; LENGTH], response: &[u8; LENGTH]) -> Result<bool> {
    if !keys::equal(&original[8..], &response[8..]) {
        return Err(Error::Authentication);
    }
    match &response[..8] {
        v if v == YES => Ok(true),
        v if v == NO => Ok(false),
        _ => Err(Error::Invalid),
    }
}
impl Offer {
    pub(super) fn new(link: &Link, role: Role, document: Option<&[u8]>) -> Result<Self> {
        if !link.permits_offer(role) {
            return Err(Error::Invalid);
        }
        let mut message = [0; LENGTH];
        let next = match (role, document) {
            (Role::Client, Some(bytes)) => {
                let n = length(bytes.len())?;
                message[..8].copy_from_slice(ASK);
                put32(&mut message, 8, n);
                message[12..].copy_from_slice(&keys::digest(&[bytes]));
                Step::Request
            }
            (Role::Service, None) => Step::Offer,
            _ => return Err(Error::Invalid),
        };
        Ok(Self {
            operation: link.operation(),
            message,
            reply: [0; LENGTH],
            next,
            offset: 0,
        })
    }
    pub(super) fn take_approval(&mut self, link: &Link) -> Result<Approval> {
        if !keys::equal(&self.operation, &link.operation())
            || self.next != Step::Finished
            || self.reply[..8] != *YES
            || !link.ready_for_decision()
        {
            return Err(Error::Authentication);
        }
        let size = check(&self.message)?;
        let digest = self.message[12..].try_into().map_err(|_| Error::Invalid)?;
        keys::clear(&mut self.reply);
        Ok(Approval {
            operation: self.operation,
            size,
            digest,
        })
    }
}

pub(super) struct Approval {
    operation: Hash,
    size: u32,
    digest: Hash,
}
impl Approval {
    pub(super) fn matches(&self, operation: &Hash, size: usize, digest: &[u8]) -> bool {
        keys::equal(operation, &self.operation)
            && size == self.size as usize
            && keys::equal(digest, &self.digest)
    }
}
impl Drop for Approval {
    fn drop(&mut self) {
        keys::clear(&mut self.operation);
        keys::clear(&mut self.digest);
    }
}

impl Offer {
    pub(super) fn poll(
        &mut self,
        link: &mut Link,
        b: &mut Broker,
        now: u64,
        review: impl FnOnce(u32, &Hash) -> Result<Option<bool>>,
    ) -> Result<Decision> {
        if !keys::equal(&self.operation, &link.operation()) {
            return Err(Error::Authentication);
        }
        match self.next {
            Step::Request => {
                if link.remote_closed() {
                    return Err(Error::Closed);
                }
                if link.stage() == Stage::Online && !link.ready_for_decision() {
                    return Err(Error::Invalid);
                }
                self.offset += link.write(b, now, &self.message[self.offset..])?;
                if self.offset == LENGTH {
                    self.advance(Step::Answer);
                }
            }
            Step::Offer => {
                self.offset += link.read(b, now, &mut self.message[self.offset..])?;
                if link.remote_closed() {
                    return Err(Error::Closed);
                }
                if self.offset == LENGTH {
                    check(&self.message)?;
                    if !link.ready_for_decision() {
                        return Err(Error::Invalid);
                    }
                    self.advance(Step::Review);
                }
            }
            Step::Review => {
                // Keep servicing the wire while the user decides. An idle
                // read by itself is not evidence of a clean boundary.
                if link.read(b, now, &mut [0])? != 0 || !link.ready_for_decision() {
                    return Err(Error::Invalid);
                }
                let n = check(&self.message)?;
                let digest = self.message[12..].try_into().map_err(|_| Error::Invalid)?;
                if let Some(allow) = review(n, digest)? {
                    self.reply[8..].copy_from_slice(&self.message[8..]);
                    self.reply[..8].copy_from_slice(if allow { YES } else { NO });
                    self.advance(Step::Reply(allow));
                }
            }
            Step::Reply(accepted) => {
                if !link.ready_for_decision() {
                    return Err(Error::Invalid);
                }
                self.offset += link.write(b, now, &self.reply[self.offset..])?;
                if self.offset == LENGTH {
                    if accepted {
                        self.advance(Step::Finished);
                        return Ok(Decision::Approved);
                    }
                    self.advance(Step::Closing);
                }
            }
            Step::Answer => {
                self.offset += link.read(b, now, &mut self.reply[self.offset..])?;
                if self.offset == LENGTH {
                    if outcome(&self.message, &self.reply)? {
                        if !link.ready_for_decision() {
                            return Err(Error::Invalid);
                        }
                        self.advance(Step::Finished);
                        return Ok(Decision::Approved);
                    }
                    self.advance(Step::Closing);
                } else if link.remote_closed() {
                    return Err(Error::Closed);
                }
            }
            Step::Closing => {
                if link.read(b, now, &mut [0])? != 0 {
                    return Err(Error::Invalid);
                }
                link.close(b, now)?;
                if link.stage() == Stage::Drained {
                    self.advance(Step::Finished);
                    return Ok(Decision::Declined);
                }
            }
            Step::Finished => return Err(Error::Cancelled),
        }
        Ok(Decision::Pending)
    }
    fn advance(&mut self, s: Step) {
        self.next = s;
        self.offset = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn prefixes_and_exact_echo() {
        let mut message = [0; LENGTH];
        message[..8].copy_from_slice(ASK);
        assert_eq!(check(&message), Err(Error::Invalid));
        for n in [1, 2, 12, MAX_BYTES as u32] {
            put32(&mut message, 8, n);
            assert_eq!(check(&message), Ok(n));
            for m in 0..8 {
                let mut bad = message;
                bad[m] ^= 1;
                assert_eq!(check(&bad), Err(Error::Invalid));
            }
            for (word, ok) in [(YES, true), (NO, false)] {
                let mut reply = message;
                reply[..8].copy_from_slice(word);
                assert_eq!(outcome(&message, &reply), Ok(ok));
                for i in 0..LENGTH {
                    let mut altered = reply;
                    altered[i] ^= 1;
                    assert!(outcome(&message, &altered).is_err());
                }
            }
        }
        for n in [MAX_BYTES as u32 + 1, u32::MAX] {
            put32(&mut message, 8, n);
            assert_eq!(check(&message), Err(Error::Invalid));
        }
    }
}
