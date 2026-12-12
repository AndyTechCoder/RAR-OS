//! Exercise the real application worker, IPC and grant broker in isolation.
use super::{
    super::{
        catalog::{Consent, REQUEST},
        contract::{
            bridge::Bridge,
            view::{Answer, LocationList, Orientation, Question},
        },
    },
    *,
};
const WIDE: Orientation = Orientation::Landscape;

fn launch(p: &mut Shell<'_>, start: Start) -> u64 {
    for extra in [
        Rights::DOCUMENT,
        Rights::COARSE,
        Rights::PRECISE,
        Rights::NOTIFY,
    ] {
        assert_eq!(
            p.start(start, Rights::VIEW.with(extra), 10000, 8),
            Err(Error::Denied)
        );
    }
    assert_eq!(
        p.start(start, Rights::VIEW, 10000, 8),
        Ok(Delivery::Visible)
    );
    let id = p.catalog().invocation().unwrap();
    assert_eq!(p.catalog().consented(id), Ok(Rights::VIEW));
    assert_eq!(p.catalog().check(id, Rights::COARSE), Err(Error::Denied));
    assert_eq!(p.catalog().check(id, Rights::PRECISE), Err(Error::Denied));
    id
}
fn ask(p: &mut Shell<'_>) -> u64 {
    let Delivery::Prompt(deadline) = activate(p).unwrap() else {
        panic!("no request")
    };
    assert_eq!(p.phase(), Phase::Paused);
    assert!(p.picture().is_err());
    assert_eq!(p.awaiting_location(deadline), Ok(()));
    deadline
}
fn value(p: &mut Shell<'_>) -> String {
    p.picture()
        .unwrap()
        .controls
        .find(3)
        .unwrap()
        .text
        .as_str()
        .to_owned()
}

#[test]
fn one_foreground_location_decision_per_click_on_both_cpus_and_routes() {
    for cpu in CPUS {
        for preference in PREFS {
            lab(move |p| {
                let s = Start {
                    cpu,
                    preference,
                    item: Item::Lookout,
                };
                let id = launch(p, s);
                let route = p.selected().unwrap().route;
                assert_eq!(value(p), "No fix requested");
                for (answer, text) in [
                    (Answer::Deny, "Location declined"),
                    (Answer::Cancel, "Request cancelled"),
                    (Answer::Approximate, "Area · 16000 m"),
                    (Answer::Precise, "Precise · 42 m"),
                    (Answer::Approximate, "Area · 16000 m"),
                ] {
                    let last = p.command(Action::Event(Input::Activate(4)));
                    let deadline = ask(p);
                    assert_eq!(deadline, 3010);
                    assert_eq!(p.deliver(last), Err(Error::Stale));
                    assert_eq!(p.catalog().position(id, true).err(), Some(Error::Denied));
                    assert_eq!(p.catalog().position(id, false).err(), Some(Error::Denied));
                    for invalid in [
                        Action::Resume(WIDE),
                        Action::Stop,
                        Action::Resize(WIDE),
                        Action::Answer(Question { code: 0, ..REQUEST }, answer, WIDE),
                        Action::Answer(
                            Question {
                                names: LocationList::FineCoarse,
                                ..REQUEST
                            },
                            answer,
                            WIDE,
                        ),
                        Action::Answer(REQUEST, Answer::Current, WIDE),
                    ] {
                        assert_eq!(p.act(invalid), Err(Error::State));
                    }
                    assert_eq!(p.awaiting_location(deadline + 1), Err(Error::Stale));
                    let command = p.command(Action::Answer(REQUEST, answer, WIDE));
                    assert_eq!(p.deliver(command), Ok(Delivery::Visible));
                    assert_eq!(p.deliver(command), Err(Error::Stale));
                    assert_eq!(p.awaiting_location(deadline), Err(Error::Stale));
                    assert_eq!(value(p), text);
                    assert_eq!(p.selected().unwrap().route, route);
                    assert_eq!(p.catalog().consented(id), Ok(Rights::VIEW));
                    assert_eq!(p.catalog().position(id, true).err(), Some(Error::Denied));
                    assert_eq!(p.catalog().position(id, false).err(), Some(Error::Denied));
                    assert_eq!(
                        p.act(Action::Resize(Orientation::Portrait)),
                        Ok(Delivery::Visible)
                    );
                    assert_eq!(value(p), text);
                }
                p.catalog().fix(None).unwrap();
                ask(p);
                assert_eq!(
                    p.act(Action::Answer(REQUEST, Answer::Precise, WIDE)),
                    Ok(Delivery::Visible)
                );
                assert_eq!(value(p), "No recent fix");
                assert_eq!(p.catalog().consented(id), Ok(Rights::VIEW));
                finish(p);
                assert_ne!(launch(p, s), id);
                assert_eq!(value(p), "No fix requested");
                finish(p);
            });
        }
    }
}

#[test]
fn expired_and_replaced_location_reviews_cannot_spend_authority() {
    let start = Start {
        cpu: Cpu::Arm64,
        preference: Preference::Automatic,
        item: Item::Lookout,
    };
    for failure in 0..7 {
        lab(move |p| {
            let id = launch(p, start);
            let deadline = ask(p);
            let accept = p.command(Action::Answer(REQUEST, Answer::Precise, WIDE));
            match failure {
                0 => {
                    assert_eq!(p.tick(deadline), Ok(false));
                    assert_eq!(p.deliver(accept), Ok(Delivery::Visible));
                    assert_eq!(value(p), "Request cancelled");
                    assert_eq!(p.catalog().consented(id), Ok(Rights::VIEW));
                    // A stale sample cannot be delivered on the next prompt.
                    ask(p);
                    assert_eq!(p.act(accept.action), Ok(Delivery::Visible));
                    assert_eq!(value(p), "No recent fix");
                    finish(p);
                }
                1 => {
                    p.catalog().revoke(id, Rights::COARSE).unwrap();
                    assert_eq!(p.deliver(accept), Err(Error::Stale));
                    p.discard().unwrap();
                }
                2 => {
                    p.catalog().account(2).unwrap();
                    assert_eq!(p.deliver(accept), Err(Error::Stale));
                    assert!(p.tick(11).unwrap());
                }
                3 => {
                    p.catalog().focus(id, true).unwrap();
                    assert_eq!(p.deliver(accept), Err(Error::Stale));
                    p.discard().unwrap();
                }
                4 => {
                    PEER_LIVE.set(false);
                    assert_eq!(p.deliver(accept), Err(Error::Stale));
                    PEER_LIVE.set(true);
                    p.discard().unwrap();
                }
                5 => {
                    assert!(p.tick(10000).unwrap());
                    assert_eq!(p.deliver(accept), Err(Error::Stale));
                    return;
                }
                _ => finish(p),
            }
            let next = launch(p, start);
            assert_ne!(next, id);
            ask(p);
            assert_eq!(p.deliver(accept), Err(Error::Stale));
            assert_eq!(p.catalog().consented(next), Ok(Rights::VIEW));
            finish(p);
        });
    }
}

#[test]
fn broker_shares_one_read_across_approved_accuracy_levels() {
    let mut gate = Catalog::new(Memory::default(), broker(), 10);
    let s = Start {
        item: Item::Lookout,
        cpu: Cpu::X64,
        preference: Preference::Direct,
    };
    let c = library::review(s).unwrap();
    gate.approve(
        c,
        Consent::Launch {
            rights: Rights::VIEW,
            until: 10000,
            uses: 8,
        },
    )
    .unwrap();
    let id = gate.open(&c.release, c.route).unwrap().invocation;
    for (epoch, precise) in [(2, true), (4, false)] {
        let d = gate.ask_location(id, epoch).unwrap();
        assert_eq!(d, 3010);
        // Two prompts in one tick can have identical deadlines.
        assert_eq!(
            gate.answer_location(id, epoch - 2, d, Answer::Precise),
            Err(Error::Stale)
        );
        assert!(gate.can_display(id, c.route).is_err());
        assert_eq!(
            gate.answer_location(id, epoch, d, Answer::Precise),
            Ok(Answer::Precise)
        );
        assert_eq!(
            gate.answer_location(id, epoch, d, Answer::Precise),
            Err(Error::Stale)
        );
        for _ in 0..4 {
            gate.check(id, Rights::COARSE.with(Rights::PRECISE))
                .unwrap();
        }
        assert_eq!(
            gate.position(id, precise).unwrap().accuracy_m,
            if precise { 42 } else { 16000 }
        );
        assert_eq!(gate.position(id, !precise).err(), Some(Error::Denied));
        assert_eq!(gate.position(id, precise).err(), Some(Error::Denied));
        assert_eq!(gate.consented(id), Ok(Rights::VIEW));
    }
    let d = gate.ask_location(id, 6).unwrap();
    gate.answer_location(id, 6, d, Answer::Approximate).unwrap();
    assert_eq!(gate.position(id, true).err(), Some(Error::Denied));
    gate.time(260).unwrap();
    assert_eq!(gate.position(id, false).err(), Some(Error::Denied));
    gate.end_reading(id).unwrap();
    gate.close(id);
}

#[test]
fn a_failed_or_second_read_cannot_validate_a_replayed_result() {
    use super::super::contract::{
        protocol::{Channel, Message, Stats},
        view::{Node, Surface},
    };
    use core::sync::atomic::{AtomicU64, Ordering::Relaxed};
    static CLOCK: AtomicU64 = AtomicU64::new(10);
    #[derive(Clone, Copy, PartialEq)]
    enum Fault {
        Expire,
        WrongScope,
        Duplicate,
    }
    struct Reader {
        start: Start,
        fault: Fault,
        step: u8,
        id: u64,
        revision: u64,
        rejected: bool,
    }
    impl Channel for Reader {
        fn peer_alive(&self) -> bool {
            true
        }
        fn send(&mut self, m: &Message<'_>) -> Result<()> {
            match m {
                Message::Lease(lease) => {
                    self.id = lease.invocation;
                    self.revision = lease.revision;
                }
                Message::Location(p) => {
                    assert!(self.fault == Fault::Duplicate);
                    assert_eq!(p.accuracy_m, 42);
                }
                Message::Rejected(e) => {
                    assert!(matches!(e, Error::Denied | Error::Revoked));
                    self.rejected = true;
                }
                _ => (),
            }
            Ok(())
        }
        fn receive(&mut self) -> Result<Message<'_>> {
            self.step += 1;
            let c = library::review(self.start)?;
            Ok(match self.step {
                1 => Message::Open(c.release, c.route),
                3 => Message::Prompt(self.id, 2, REQUEST),
                4 => {
                    if self.fault == Fault::Expire {
                        CLOCK.store(260, Relaxed);
                    }
                    Message::Position(self.id, self.fault != Fault::WrongScope)
                }
                5 if self.fault == Fault::Duplicate => Message::Position(self.id, true),
                2 | 5 | 6 => {
                    let opening = self.step == 2;
                    if !opening {
                        assert!(self.rejected);
                    }
                    let mut s = Surface::EMPTY;
                    s.title = Text::new("Lookout")?;
                    s.invocation = self.id;
                    s.phase = Phase::Foreground;
                    s.epoch = if opening { 1 } else { 3 };
                    s.focus = 4;
                    let status = if self.fault == Fault::Duplicate && !opening {
                        "Precise · 42 m"
                    } else {
                        "No fix requested"
                    };
                    for (i, (role, value)) in [
                        (Role::Column, ""),
                        (Role::Label, "Location accuracy"),
                        (Role::Label, status),
                        (Role::Button, "Check location"),
                        (Role::Label, "Nothing saved or sent"),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        s.add(Node {
                            id: i as u32 + 1,
                            parent: u32::from(i != 0),
                            role,
                            text: Text::new(value)?,
                            clickable: role == Role::Button,
                            ..Node::EMPTY
                        })?;
                    }
                    Message::View(
                        s,
                        Stats {
                            translated: 1,
                            revision: self.revision,
                            ..Stats::default()
                        },
                        None,
                    )
                }
                _ => panic!(),
            })
        }
    }
    for fault in [Fault::Expire, Fault::WrongScope, Fault::Duplicate] {
        CLOCK.store(10, Relaxed);
        let gate = Catalog::new(Memory::default(), broker(), 10).with_clock(|| CLOCK.load(Relaxed));
        let start = Start {
            item: Item::Lookout,
            cpu: Cpu::Arm64,
            preference: Preference::Automatic,
        };
        let mut p = Portal::new(
            gate,
            Reader {
                start,
                fault,
                step: 0,
                id: 0,
                revision: 0,
                rejected: false,
            },
        );
        assert_eq!(
            p.start(start, Rights::VIEW, 10000, 8),
            Ok(Delivery::Visible)
        );
        assert_eq!(
            p.act(Action::Event(Input::Activate(4))),
            Ok(Delivery::Prompt(3010))
        );
        assert_eq!(
            p.act(Action::Answer(REQUEST, Answer::Precise, WIDE)),
            Err(Error::State)
        );
        assert!(p.failed());
        assert!(p.picture().is_err());
        assert_eq!(p.catalog().invocation(), None);
        assert!(p.session().is_none());
    }
}
