//! Native single-request channel. Exactly four register words come back.
//! There is one owner and no reusable handle or shared receive buffer.
#![forbid(unsafe_code)]

const LAST: u32 = 0x00ff_ffff;

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct Payload {
    pub flags: u8,
    pub data: [u32; 3],
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum Failure {
    Closed,
    Exhausted,
    Invalid,
    NoReply,
    Sequence,
}

pub trait Schema {
    type Event;
    type View;
    fn encode(event: Self::Event) -> Option<u8>;
    fn decode(reply: Payload) -> Option<Self::View>;
}

/// A channel belongs to one native process for the entire boot.
/// A failure cannot be recovered by retrying an ambiguous action.
pub struct Client<T: Schema> {
    next: u32,
    view: Option<T::View>,
}

impl<T: Schema> Default for Client<T> {
    fn default() -> Self {
        Self {
            next: 1,
            view: None,
        }
    }
}

impl<T: Schema> Client<T> {
    pub fn view(&self) -> Option<&T::View> {
        self.view.as_ref()
    }
    pub fn retire(&mut self) {
        self.next = 0;
        self.view = None;
    }
    pub fn retired(&self) -> bool {
        self.next == 0
    }
    pub fn used(&self) -> Option<u32> {
        self.next.checked_sub(1)
    }
    pub fn submit(
        &mut self,
        event: T::Event,
        exchange: impl FnOnce(u32) -> Option<[u32; 4]>,
    ) -> Result<(), Failure> {
        // Retire before leaving this trust domain, even on a failed send.
        let sequence = core::mem::take(&mut self.next);
        self.view = None;
        if sequence == 0 {
            return Err(Failure::Closed);
        }
        if sequence > LAST {
            return Err(Failure::Exhausted);
        }
        let code = T::encode(event)
            .filter(|id| *id != 0)
            .ok_or(Failure::Invalid)?;
        let request = sequence << 8 | u32::from(code);
        let [echo, a, b, c] = exchange(request).ok_or(Failure::NoReply)?;
        if echo >> 8 != sequence {
            return Err(Failure::Sequence);
        }
        let view = T::decode(Payload {
            flags: echo as u8,
            data: [a, b, c],
        })
        .ok_or(Failure::Invalid)?;
        self.next = sequence + 1;
        self.view = Some(view);
        Ok(())
    }
}

pub struct Server {
    next: u32,
}

impl Default for Server {
    fn default() -> Self {
        Self { next: 1 }
    }
}

impl Server {
    pub fn serve(
        &mut self,
        request: u32,
        service: impl FnOnce(u8) -> Option<Payload>,
    ) -> Result<[u32; 4], Failure> {
        let sequence = core::mem::take(&mut self.next);
        if sequence == 0 {
            return Err(Failure::Closed);
        }
        if sequence > LAST {
            return Err(Failure::Exhausted);
        }
        if request >> 8 != sequence {
            return Err(Failure::Sequence);
        }
        let code = request as u8;
        if code == 0 {
            return Err(Failure::Invalid);
        }
        let Payload {
            flags,
            data: [a, b, c],
        } = service(code).ok_or(Failure::Invalid)?;
        self.next = sequence + 1;
        Ok([sequence << 8 | u32::from(flags), a, b, c])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Echo;
    impl Schema for Echo {
        type Event = u8;
        type View = u8;
        fn encode(v: u8) -> Option<u8> {
            Some(v)
        }
        fn decode(value: Payload) -> Option<u8> {
            (value.data == [1, 2, 3]).then_some(value.flags)
        }
    }
    fn echo(n: u8) -> Option<Payload> {
        Some(Payload {
            flags: n,
            data: [1, 2, 3],
        })
    }

    #[test]
    fn invalid_or_unconfirmed_results_retire_without_repeating_the_send() {
        for (bad, failure) in [
            (None, Failure::NoReply),
            (Some([0x101, 1, 2, 3]), Failure::Sequence),
            (Some([0x301, 1, 2, 3]), Failure::Sequence),
            (Some([0x201, 1, 2, 0]), Failure::Invalid),
        ] {
            let mut server = Server::default();
            let mut c = Client::<Echo>::default();
            assert_eq!(c.used(), Some(0));
            c.submit(7, |word| server.serve(word, echo).ok()).unwrap();
            assert_eq!(c.view(), Some(&7));
            assert_eq!(c.used(), Some(1));
            assert_eq!(
                c.submit(1, |word| {
                    assert_eq!(word, 0x201);
                    bad
                }),
                Err(failure)
            );
            assert!(c.view().is_none() && c.retired() && c.used().is_none());
            assert_eq!(c.submit(1, |_| panic!()), Err(Failure::Closed));
        }
        assert_eq!(
            Client::<Echo>::default().submit(0, |_| panic!()),
            Err(Failure::Invalid)
        );
    }

    #[test]
    fn neither_endpoint_wraps_or_dispatches_old_events() {
        for word in [0x001, 0x100, 0x102, 0x200, 0x303, u32::MAX] {
            let mut server = Server::default();
            assert_eq!(server.serve(0x101, echo), Ok([0x101, 1, 2, 3]));
            assert!(server.serve(word, |_| panic!()).is_err());
            assert_eq!(server.serve(0x201, echo), Err(Failure::Closed));
        }
        let mut c = Client::<Echo> {
            next: LAST,
            view: None,
        };
        let mut s = Server { next: LAST };
        c.submit(255, |word| {
            assert_eq!(word, u32::MAX);
            s.serve(word, echo).ok()
        })
        .unwrap();
        assert_eq!(c.view(), Some(&255));
        assert_eq!(c.submit(1, |_| panic!()), Err(Failure::Exhausted));
        assert_eq!(s.serve(1, |_| panic!()), Err(Failure::Exhausted));
        assert!(c.retired() && c.view().is_none());
    }
}
