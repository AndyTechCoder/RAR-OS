//! One round trip over a private, caller-stamped, four-word channel.
//! A finite reply has one absolute deadline, including successful reads.
#![forbid(unsafe_code)]

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum Input {
    Empty,
    Word(u32),
    Closed,
}

pub trait Channel {
    fn ticks(&self) -> u64;
    fn send(&mut self, word: u32) -> bool;
    fn receive(&mut self) -> Input;
    fn park_one(&mut self);
}

pub const LIMIT: u64 = 250;

pub fn exchange(ch: &mut impl Channel, request: u32) -> Option<([u32; 4], u64)> {
    let started = ch.ticks();
    let until = started.checked_add(LIMIT)?;
    if request >> 8 == 0
        || request as u8 == 0
        || ch.receive() != Input::Empty
        || ch.ticks() >= until
        || !ch.send(request)
    {
        return None;
    }
    let mut words = [0; 4];
    for word in &mut words {
        loop {
            if ch.ticks() >= until {
                return None;
            }
            match ch.receive() {
                Input::Closed => return None,
                Input::Empty => {
                    if ch.ticks() >= until {
                        return None;
                    }
                    ch.park_one();
                }
                Input::Word(value) => {
                    *word = value;
                    break;
                }
            }
        }
    }
    if ch.receive() != Input::Empty {
        return None;
    }
    let elapsed = ch.ticks().checked_sub(started)?;
    (elapsed < LIMIT).then_some((words, elapsed))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Default)]
    struct Link {
        now: u64,
        before: bool,
        sent: bool,
        fault: Option<usize>,
        limit: usize,
        ready: u64,
        late: bool,
        reads: usize,
    }
    impl Channel for Link {
        fn ticks(&self) -> u64 {
            self.now
        }
        fn send(&mut self, word: u32) -> bool {
            assert!(!self.sent);
            self.sent = true;
            word == 0x115
        }
        fn receive(&mut self) -> Input {
            if !self.sent {
                return if self.before {
                    Input::Word(0x115)
                } else {
                    Input::Empty
                };
            }
            if self.now < self.ready || self.reads >= self.limit {
                return Input::Empty;
            }
            if self.fault == Some(self.reads) {
                return Input::Closed;
            }
            self.reads += 1;
            if self.late && self.reads == 4 {
                self.now = LIMIT;
            }
            Input::Word(self.reads as u32)
        }
        fn park_one(&mut self) {
            self.now += 1;
        }
    }
    #[test]
    fn one_deadline_covers_every_word_and_the_final_reply() {
        let normal = || Link {
            ready: LIMIT - 1,
            limit: 4,
            ..Link::default()
        };
        assert_eq!(
            exchange(&mut normal(), 0x115),
            Some(([1, 2, 3, 4], LIMIT - 1))
        );
        for n in 0..4 {
            let mut ch = Link {
                limit: n,
                ..normal()
            };
            assert_eq!(exchange(&mut ch, 0x115), None);
            assert_eq!(ch.now, LIMIT);
            let mut ch = Link {
                fault: Some(n),
                ..normal()
            };
            assert_eq!(exchange(&mut ch, 0x115), None);
            assert_eq!(ch.now, LIMIT - 1);
        }
        for mut ch in [
            Link {
                late: true,
                ..normal()
            },
            Link {
                limit: 5,
                ..normal()
            },
            Link {
                ready: LIMIT,
                ..normal()
            },
        ] {
            assert_eq!(exchange(&mut ch, 0x115), None);
            assert!(ch.sent);
        }
        for (mut ch, word) in [
            (
                Link {
                    before: true,
                    ..normal()
                },
                0x115,
            ),
            (
                Link {
                    now: u64::MAX - 3,
                    ..normal()
                },
                0x115,
            ),
            (normal(), 0),
            (normal(), 0x100),
            (normal(), 21),
        ] {
            assert_eq!(exchange(&mut ch, word), None);
            assert!(!ch.sent);
        }
        assert_eq!(exchange(&mut normal(), 0x116), None);
    }
}
