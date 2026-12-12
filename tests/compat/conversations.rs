//! The actual optional worker and shell, separated by two bounded pipes.
//! Only canonical bytes cross a direction. There is no shared service double.
use super::{
    agent::{self, Buffers, Step},
    catalog::Catalog,
    contract::{
        Cpu, Error, Result, Rights, Text,
        bridge::{Preference, Route, Unsupported},
        digest,
        protocol::{Action, Item, LIMIT, Link, Port, Start, State},
        view::{Input, Phase, Role},
    },
    library,
    portal::{Delivery, Portal},
    tests::{Memory, broker},
};
use std::{
    sync::mpsc::{Receiver, SyncSender, sync_channel},
    thread,
    time::Duration,
};

// Independent board liveness is sampled on the shell thread. A test
// can withdraw it without breaking the pipe that checks cleanup.
std::thread_local! {
    static PEER_LIVE:std::cell::Cell<bool>=const {std::cell::Cell::new(true)};
}
struct Endpoint {
    rx: Receiver<Vec<u8>>,
    tx: SyncSender<Vec<u8>>,
}
impl Port for Endpoint {
    fn peer_alive(&self) -> bool {
        PEER_LIVE.get()
    }
    fn put(&mut self, data: &[u8]) -> Result<()> {
        self.tx.try_send(data.to_vec()).map_err(|_| Error::Closed)
    }
    fn get(&mut self, out: &mut [u8]) -> Result<usize> {
        let value = self
            .rx
            .recv_timeout(Duration::from_secs(20))
            .map_err(|_| Error::Closed)?;
        let n = value.len();
        out[..n].copy_from_slice(&value);
        Ok(n)
    }
}
type Shell<'a> = Portal<Memory, Link<'a, Endpoint>>;

fn lab(work: impl FnOnce(&mut Shell<'_>) + Send + 'static) {
    lab_with(Memory::default(), work);
}
fn lab_with(store: Memory, work: impl FnOnce(&mut Shell<'_>) + Send + 'static) {
    lab_link(store, false, work)
}
fn lab_link(store: Memory, lose_worker: bool, work: impl FnOnce(&mut Shell<'_>) + Send + 'static) {
    let (sx, wr) = sync_channel(1);
    let (wx, sr) = sync_channel(1);
    let worker = thread::Builder::new()
        .stack_size(3 << 20)
        .spawn(move || {
            let mut page = [0; LIMIT];
            let mut link = Link::new(Endpoint { rx: wr, tx: wx }, &mut page, false);
            let mut buffers = Buffers::EMPTY;
            loop {
                match agent::serve(&mut link, &mut buffers) {
                    Ok(Step::Complete) => (),
                    Ok(Step::Isolation) => break false,
                    Ok(Step::Shutdown) => break true,
                    Err(Error::Closed) if lose_worker => break false,
                    other => panic!("worker failure: {other:?}"),
                }
            }
        })
        .unwrap();
    let shell = thread::Builder::new()
        .stack_size(3 << 20)
        .spawn(move || {
            let mut page = [0; LIMIT];
            let link = Link::new(Endpoint { rx: sr, tx: sx }, &mut page, true);
            let mut portal = Portal::new(Catalog::new(store, broker(), 10), link);
            work(&mut portal);
            assert_eq!(portal.failed(), lose_worker);
            if lose_worker {
                assert!(!PEER_LIVE.get() && portal.session().is_none());
                return false;
            }
            assert!(portal.exchanges() > 0);
            if portal.retired() {
                true
            } else {
                portal.isolate().unwrap();
                false
            }
        })
        .unwrap();
    assert_eq!(shell.join().unwrap(), worker.join().unwrap());
}
fn begin(p: &mut Shell<'_>, s: Start) {
    let choice = library::review(s).unwrap();
    assert_eq!(
        p.start(s, choice.release.request, 500, 4),
        Ok(Delivery::Visible),
        "{s:?}"
    );
    assert_eq!(p.selected().unwrap().release, choice.release);
    assert_eq!(p.selected().unwrap().route, choice.route);
    assert!(p.picture().unwrap().stats.instructions > 0);
}
fn activate(p: &mut Shell<'_>) -> Result<Delivery> {
    let id = p
        .picture()?
        .controls
        .nodes()
        .iter()
        .find(|node| node.role == Role::Button)
        .unwrap()
        .id;
    p.act(Action::Event(Input::Activate(id)))
}
fn finish(p: &mut Shell<'_>) {
    assert_eq!(p.act(Action::Finish), Ok(Delivery::Finished));
    assert!(p.picture().is_err());
    assert_eq!(p.catalog().invocation(), None);
}
const CPUS: [Cpu; 2] = [Cpu::X64, Cpu::Arm64];
const PREFS: [Preference; 2] = [Preference::Automatic, Preference::Direct];

#[test]
fn activity_end_to_end_on_both_routes_and_cpus() {
    for cpu in CPUS {
        for preference in PREFS {
            lab(move |p| {
                let s = Start {
                    cpu,
                    preference,
                    item: Item::Trail,
                };
                begin(p, s);
                let old = p.command(Action::Event(Input::Next));
                assert_eq!(
                    p.act(Action::Resize(crate::contract::view::Orientation::Portrait)),
                    Ok(Delivery::Visible)
                );
                assert_eq!(p.deliver(old), Err(Error::Stale));
                assert_eq!(activate(p), Ok(Delivery::Visible));
                assert_eq!(p.picture().unwrap().controls.nodes()[2].text.as_str(), "1");
                let n = p.catalog().notice(old.invocation).unwrap().unwrap();
                assert_eq!((n.title(), n.body()), ("Walking log", "Distance saved"));
                assert_eq!(p.act(Action::Pause), Ok(Delivery::Hidden(Phase::Paused)));
                assert!(p.picture().is_err());
                assert_eq!(p.act(Action::Stop), Ok(Delivery::Hidden(Phase::Stopped)));
                assert_eq!(
                    p.act(Action::Resume(crate::contract::view::Orientation::Portrait)),
                    Ok(Delivery::Visible)
                );
                let rights = p.selected().unwrap().release.request;
                let choice = Start {
                    item: Item::Update,
                    preference: Preference::Automatic,
                    ..s
                };
                assert_eq!(p.update(choice, rights), Ok(Delivery::Visible));
                assert_eq!(p.deliver(old), Err(Error::Stale));
                assert_eq!(p.picture().unwrap().controls.nodes()[2].text.as_str(), "1");
                assert_eq!(activate(p), Ok(Delivery::Visible));
                assert_eq!(p.picture().unwrap().controls.nodes()[2].text.as_str(), "3");
                assert!(p.picture().unwrap().stats.native > 0);
                finish(p);
                assert_eq!(
                    p.start(s, rights, 500, 1),
                    Ok(Delivery::Refused(Error::Rollback))
                );
                let s = Start {
                    item: Item::Pages,
                    ..s
                };
                begin(p, s);
                assert_eq!(activate(p), Ok(Delivery::Visible));
                let bar = &p.picture().unwrap().controls.nodes()[3];
                assert_eq!((bar.role, bar.value, bar.maximum), (Role::Progress, 5, 100));
                assert_eq!(
                    p.selected().unwrap().route,
                    if preference == Preference::Automatic {
                        Route::Fallback(Unsupported::ProgressIndicator)
                    } else {
                        Route::Direct
                    }
                );
                finish(p);
                let s = Start {
                    item: Item::Card,
                    ..s
                };
                begin(p, s);
                let edit = p.picture().unwrap().controls.focus;
                let text = Text::new("Café · 水").unwrap();
                p.act(Action::Event(Input::Replace(edit, text))).unwrap();
                activate(p).unwrap();
                assert_eq!(
                    p.picture().unwrap().controls.nodes()[1].text.as_str(),
                    "Saved card"
                );
                p.act(Action::Event(Input::Back)).unwrap();
                assert_eq!(p.picture().unwrap().controls.nodes()[2].text, text);
                finish(p);
                begin(p, s);
                assert_eq!(p.picture().unwrap().controls.nodes()[2].text, text);
                finish(p);
            });
        }
    }
}

#[test]
fn private_process_console_clone_and_framebuffer() {
    for cpu in CPUS {
        for preference in PREFS {
            lab(move |p| {
                let s = Start {
                    cpu,
                    preference,
                    item: Item::Journal,
                };
                assert_eq!(p.start(s, Rights::VIEW, 500, 1), Ok(Delivery::Visible));
                assert_eq!(p.picture().unwrap().state(), Some(State::Exit(23)));
                assert!(
                    p.picture()
                        .unwrap()
                        .stdout()
                        .ends_with(b"Cannot open journal\n")
                );
                finish(p);
                begin(p, s);
                p.act(Action::Keys(Text::new("Day 1\n").unwrap())).unwrap();
                assert!(p.picture().unwrap().stdout().ends_with(b"Day 1\nSaved\n> "));
                p.act(Action::Pause).unwrap();
                p.act(Action::Resume(crate::contract::view::Orientation::Portrait))
                    .unwrap();
                p.act(Action::Eof).unwrap();
                assert_eq!(p.picture().unwrap().state(), Some(State::Exit(0)));
                finish(p);
                begin(p, s);
                assert_eq!(p.picture().unwrap().stdout(), b"Field journal\nDay 1\n> ");
                finish(p);
                begin(
                    p,
                    Start {
                        item: Item::Family,
                        ..s
                    },
                );
                assert_eq!(p.picture().unwrap().stdout(), b"ABC");
                assert_eq!(p.picture().unwrap().state(), Some(State::Exit(0)));
                finish(p);
                begin(
                    p,
                    Start {
                        item: Item::Coast,
                        ..s
                    },
                );
                assert!(p.selected().unwrap().route.original());
                let first = digest(&[p.picture().unwrap().image().unwrap()]);
                p.act(Action::Keys(Text::new("n").unwrap())).unwrap();
                assert_ne!(digest(&[p.picture().unwrap().image().unwrap()]), first);
                assert_eq!(p.picture().unwrap().frame(), 2);
                finish(p);
            });
        }
    }
}

#[test]
fn faults_and_rejected_publications_do_not_poison_following_sessions() {
    for cpu in CPUS {
        lab(move |p| {
            let s = Start {
                cpu,
                preference: Preference::Automatic,
                item: Item::Trail,
            };
            for (item, cause) in [
                (Item::Denied, Error::Policy),
                (Item::Unsupported, Error::Unsupported),
                (Item::Corrupt, Error::Signature),
            ] {
                assert_eq!(p.examine(Start { item, ..s }), Ok(Delivery::Refused(cause)));
                assert_eq!(p.catalog().invocation(), None);
            }
            for (item, cause) in [(Item::Fault, Error::Address), (Item::Spin, Error::Budget)] {
                assert_eq!(
                    p.start(Start { item, ..s }, Rights::VIEW, 500, 1),
                    Ok(Delivery::Refused(cause))
                );
                assert_eq!(p.catalog().invocation(), None);
            }
            begin(
                p,
                Start {
                    item: Item::Divide,
                    ..s
                },
            );
            assert_eq!(activate(p), Ok(Delivery::Refused(Error::Execute)));
            assert_eq!(p.catalog().invocation(), None);
            begin(p, s);
            p.catalog().store().stop.set(Some(Error::Uncertain));
            assert_eq!(activate(p), Ok(Delivery::Refused(Error::Uncertain)));
            assert!(p.catalog().frozen());
            assert_eq!(p.start(s, Rights::VIEW, 500, 1), Err(Error::Uncertain));
        })
    }
}

#[test]
fn expiry_or_account_change_discards_a_suspended_peer() {
    lab(|p| {
        let s = Start {
            item: Item::Journal,
            cpu: Cpu::Arm64,
            preference: Preference::Automatic,
        };
        begin(p, s);
        let old = p.command(Action::Resize(crate::contract::view::Orientation::Portrait));
        assert_eq!(p.act(Action::Pause), Ok(Delivery::Hidden(Phase::Paused)));
        assert!(!p.tick(499).unwrap());
        assert!(p.tick(500).unwrap());
        assert_eq!(p.selected().err(), Some(Error::Closed));
        assert_eq!(
            p.start(s, Rights::VIEW.with(Rights::DOCUMENT), 900, 4),
            Ok(Delivery::Visible)
        );
        assert_eq!(p.deliver(old), Err(Error::Stale));
        p.catalog().account(1).unwrap();
        assert!(p.picture().is_err());
        assert!(p.tick(505).unwrap());
        assert_eq!(p.start(s, Rights::VIEW, 900, 4), Ok(Delivery::Visible));
        finish(p);
    })
}

#[test]
fn worker_cannot_forge_open_epochs_or_commit_after_close() {
    use super::contract::protocol::{Channel, Message, Stats};
    use super::contract::storage::Files;
    use super::contract::view::{Node, Surface};
    struct Script {
        attack: u8,
        step: u32,
        id: u64,
        choice: super::catalog::Choice,
    }
    impl Channel for Script {
        fn send(&mut self, msg: &Message<'_>) -> Result<()> {
            if let Message::Lease(lease) = msg {
                self.id = lease.invocation;
            }
            Ok(())
        }
        fn receive(&mut self) -> Result<Message<'_>> {
            self.step += 1;
            let mut app = self.choice.release;
            if self.step == 1 {
                if self.attack == 0 {
                    app.version += 1;
                }
                return Ok(Message::Open(app, self.choice.route));
            }
            if self.attack == 0 {
                return Ok(Message::Open(app, self.choice.route));
            }
            if self.attack == 1 {
                return Ok(Message::Commit(self.id + 1, 1, Files::EMPTY));
            }
            if self.attack == 2 {
                if self.step == 2 {
                    return Ok(Message::Close(self.id));
                }
                return Ok(Message::Commit(self.id, 1, Files::EMPTY));
            }
            if self.attack == 3 {
                return Ok(Message::Check(self.id, Rights::VIEW));
            }
            if self.attack == 4 {
                return Ok(Message::Done(None));
            }
            let mut s = Surface::EMPTY;
            s.title = Text::new("View").unwrap();
            s.phase = Phase::Foreground;
            s.epoch = if self.attack == 5 { 2 } else { 1 };
            s.invocation = self.id;
            s.add(Node {
                id: 55,
                ..Node::EMPTY
            })
            .unwrap();
            Ok(Message::View(
                s,
                Stats {
                    revision: 2,
                    translated: 1,
                    ..Stats::default()
                },
                None,
            ))
        }
    }
    let s = Start {
        item: Item::Trail,
        cpu: Cpu::Arm64,
        preference: Preference::Automatic,
    };
    let choice = library::review(s).unwrap();
    for attack in 0..=6 {
        let gate = Catalog::new(Memory::default(), broker(), 10);
        let mut p = Portal::new(
            gate,
            Script {
                attack,
                step: 0,
                id: 0,
                choice,
            },
        );
        assert!(p.start(s, choice.release.request, 500, 2).is_err());
        assert!(p.failed());
        assert!(p.picture().is_err());
        assert_eq!(p.catalog().invocation(), None);
        assert_eq!(p.start(s, Rights::VIEW, 500, 2), Err(Error::Closed));
        assert!(p.exchanges() <= 512);
    }
}

#[test]
fn stale_command_never_advances_to_another_principal() {
    use super::contract::{
        bridge::Opening,
        protocol::{Channel, Command, Message},
        storage::Files,
    };
    struct Wrong {
        sent: u8,
    }
    impl Channel for Wrong {
        fn send(&mut self, msg: &Message<'_>) -> Result<()> {
            self.sent += 1;
            assert!(!matches!(msg, Message::Close(_) | Message::Done(_)));
            if matches!(msg, Message::View(..)) {
                self.sent = 254;
            }
            Ok(())
        }
        fn receive(&mut self) -> Result<Message<'_>> {
            Ok(match self.sent {
                0 => Message::Start(
                    crate::contract::view::Orientation::Portrait,
                    Start {
                        item: Item::Pages,
                        cpu: Cpu::X64,
                        preference: Preference::Automatic,
                    },
                ),
                1 => Message::Lease(Opening {
                    invocation: 1,
                    revision: 1,
                    ceiling: Rights::VIEW,
                    files: Files::EMPTY,
                }),
                254 => Message::Command(Command {
                    invocation: 1,
                    epoch: 2,
                    action: Action::Resize(crate::contract::view::Orientation::Portrait),
                }),
                _ => Message::Ok,
            })
        }
    }
    thread::Builder::new()
        .stack_size(3 << 20)
        .spawn(|| {
            let mut wire = Wrong { sent: 0 };
            let mut storage = Buffers::EMPTY;
            assert_eq!(agent::serve(&mut wire, &mut storage), Err(Error::Closed));
            assert_eq!(wire.sent, 254);
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn visibility_expiry_between_computation_and_the_frame_is_recoverable() {
    use super::contract::{
        protocol::{Channel, Message, Stats},
        view::{Node, Surface},
    };
    use core::sync::atomic::{AtomicU64, Ordering::Relaxed};
    static CLOCK: AtomicU64 = AtomicU64::new(10);
    struct Sim {
        step: usize,
        id: u64,
        start: Start,
        rev: u64,
    }
    impl Channel for Sim {
        fn peer_alive(&self) -> bool {
            true
        }
        fn send(&mut self, m: &Message<'_>) -> Result<()> {
            match m {
                Message::Lease(lease) => {
                    self.id = lease.invocation;
                    self.rev = lease.revision;
                }
                Message::Command(cmd) => {
                    assert_eq!((cmd.invocation, cmd.epoch), (self.id, 1));
                    assert_eq!(
                        cmd.action,
                        if self.step == 2 {
                            Action::Quiesce
                        } else {
                            Action::Finish
                        }
                    );
                }
                _ => (),
            }
            Ok(())
        }
        fn receive(&mut self) -> Result<Message<'_>> {
            self.step += 1;
            let choice = library::review(self.start).unwrap();
            Ok(match self.step {
                1 | 5 => Message::Open(choice.release, choice.route),
                2 | 6 => {
                    CLOCK.store(500, Relaxed);
                    let mut surface = Surface::EMPTY;
                    surface.title = Text::new("Title").unwrap();
                    surface.invocation = self.id;
                    surface.phase = Phase::Foreground;
                    surface.epoch = 1;
                    surface
                        .add(Node {
                            id: 42,
                            ..Node::EMPTY
                        })
                        .unwrap();
                    Message::View(
                        surface,
                        Stats {
                            translated: 1,
                            revision: self.rev,
                            ..Stats::default()
                        },
                        None,
                    )
                }
                3 | 7 => Message::Close(self.id),
                4 | 8 => Message::Done(None),
                _ => panic!(),
            })
        }
    }
    let start = Start {
        // The simulated single-node surface exercises the generic
        // expiry path. Card additionally requires a verified editor tree.
        item: Item::Trail,
        cpu: Cpu::Arm64,
        preference: Preference::Automatic,
    };
    let catalog = Catalog::new(Memory::default(), broker(), 10).with_clock(|| CLOCK.load(Relaxed));
    let mut p = Portal::new(
        catalog,
        Sim {
            step: 0,
            id: 0,
            start,
            rev: 0,
        },
    );
    assert_eq!(
        p.start(start, Rights::VIEW, 500, 1),
        Ok(Delivery::Refused(Error::Revoked))
    );
    assert!(p.picture().is_err());
    assert!(!p.failed());
    assert_eq!(p.start(start, Rights::VIEW, 700, 1), Ok(Delivery::Visible));
    assert!(p.picture().is_ok());
    assert_eq!(p.act(Action::Finish), Ok(Delivery::Finished));
}
#[test]
fn trusted_side_also_bounds_lifetime_writes() {
    use super::catalog::Consent;
    use super::contract::bridge::Bridge;
    let mut gate = Catalog::new(Memory::default(), broker(), 10);
    let choice = library::review(Start {
        item: Item::Trail,
        cpu: Cpu::Arm64,
        preference: Preference::Direct,
    })
    .unwrap();
    gate.approve(
        choice,
        Consent::Launch {
            rights: choice.release.request,
            until: 500,
            uses: 1,
        },
    )
    .unwrap();
    let lease = gate.open(&choice.release, choice.route).unwrap();
    for i in 1..=512 {
        assert_eq!(gate.commit(lease.invocation, i, &lease.files), Ok(i + 1));
    }
    assert_eq!(
        gate.commit(lease.invocation, 513, &lease.files),
        Err(Error::Budget)
    );
    assert_eq!(gate.invocation(), None);
}

#[path = "interaction.rs"]
mod interaction;

#[path = "replay.rs"]
mod replay;

#[test]
fn voluntary_shutdown_requires_idle_and_retires_the_whole_session() {
    lab(|p| {
        let s = Start {
            item: Item::Trail,
            cpu: Cpu::Arm64,
            preference: Preference::Automatic,
        };
        begin(p, s);
        let n = p.exchanges();
        assert_eq!(p.shutdown(), Err(Error::State));
        assert!(!p.retired() && p.session().is_some());
        assert_eq!(n, p.exchanges());
        p.discard().unwrap();
        p.shutdown().unwrap();
        assert!(p.retired());
        assert_eq!(p.session(), None);
        assert_eq!(p.shutdown(), Err(Error::Closed));
        assert_eq!(p.start(s, Rights::VIEW, 900, 1), Err(Error::Closed));
    });
}

#[test]
fn shutdown_never_reopens_a_port_on_missing_wrong_or_failed_reply() {
    use super::contract::protocol::{Channel, Message};
    struct Halt {
        failure: u8,
        sent: u8,
    }
    impl Channel for Halt {
        fn send(&mut self, message: &Message<'_>) -> Result<()> {
            assert!(matches!(
                (self.sent, message),
                (0, Message::Shutdown) | (1, Message::ShutdownRelease)
            ));
            self.sent += 1;
            if self.failure == self.sent {
                Err(Error::Closed)
            } else {
                Ok(())
            }
        }
        fn receive(&mut self) -> Result<Message<'_>> {
            assert_eq!(self.sent, 1);
            match self.failure {
                1 => panic!("unexpected read"),
                2 => Ok(Message::ShutdownReady),
                3 => Err(Error::Interrupted),
                4 => Ok(Message::Ok),
                _ => Ok(Message::ShutdownRelease),
            }
        }
    }
    for (failure, error) in [
        (1, Error::Closed),
        (2, Error::Closed),
        (3, Error::Interrupted),
        (4, Error::State),
        (5, Error::State),
    ] {
        let gate = Catalog::new(Memory::default(), broker(), 10);
        let mut p = Portal::new(gate, Halt { failure, sent: 0 });
        assert_eq!(p.shutdown(), Err(error));
        assert!(p.retired() && p.failed() && p.session().is_none());
        assert_eq!(p.shutdown(), Err(Error::Closed));
        assert_eq!(p.isolate(), Err(Error::Closed));
    }
}

#[test]
fn worker_waits_for_exact_shutdown_release() {
    use super::contract::protocol::{Channel, Message};
    struct Halt {
        turn: u8,
        disconnect: bool,
    }
    impl Channel for Halt {
        fn send(&mut self, message: &Message<'_>) -> Result<()> {
            assert_eq!(self.turn, 1);
            assert!(matches!(message, Message::ShutdownReady));
            self.turn += 1;
            Ok(())
        }
        fn receive(&mut self) -> Result<Message<'_>> {
            self.turn += 1;
            match self.turn {
                1 => Ok(Message::Shutdown),
                3 if self.disconnect => Err(Error::Closed),
                3 => Ok(Message::Shutdown),
                _ => panic!("unexpected turn"),
            }
        }
    }
    let mut buf = Buffers::EMPTY;
    for disconnect in [false, true] {
        let mut peer = Halt {
            turn: 0,
            disconnect,
        };
        let code = if disconnect {
            Error::Closed
        } else {
            Error::State
        };
        assert_eq!(agent::serve(&mut peer, &mut buf).unwrap_err(), code);
        assert_eq!(peer.turn, 3);
    }
}

#[path = "locations.rs"]
mod locations;

#[path = "packing_wire.rs"]
mod packing_wire;
