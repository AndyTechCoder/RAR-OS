use super::{
    bridge::{Fix, Opening, Preference, Release, Route, Unsupported},
    protocol::*,
    storage::{CAPACITY, FILES, Files},
    types::{Cpu, Error, Origin, Result, Rights, Text},
    view::{Input, Node, Phase, Role, ShareText, Surface, Timeline},
};

fn round(message: Message<'_>) {
    let mut data = vec![0; LIMIT];
    let n = encode(44, &message, &mut data).unwrap();
    assert!(matches!(decode(&data[..n], 43), Err(Error::Stale)));
    let mut check = vec![0; LIMIT];
    let m = decode(&data[..n], 44).unwrap();
    assert_eq!(encode(44, &m, &mut check).unwrap(), n);
    assert_eq!(&data[..n], &check[..n]);
    assert!(encode(44, &m, &mut check[..n - 1]).is_err());
    assert!(encode(0, &m, &mut check).is_err());
    assert!(decode(&data[..n + 1], 44).is_err());
    data[16..20].copy_from_slice(&((n + 1) as u32).to_le_bytes());
    assert!(decode(&data[..n + 1], 44).is_err());
    for end in 0..n {
        if end > 512 && end + 100 < n && end % 201 != 0 {
            continue;
        }
        data[16..20].copy_from_slice(&(end as u32).to_le_bytes());
        assert!(decode(&data[..end], 44).is_err());
    }
}
#[test]
fn all_shapes_are_exact_and_truncation_fails() {
    round(Message::Start(
        super::view::Orientation::Portrait,
        Start {
            item: Item::Trail,
            cpu: Cpu::Arm64,
            preference: Preference::Automatic,
        },
    ));
    round(Message::Start(
        super::view::Orientation::Landscape,
        Start {
            item: Item::Waypoints,
            cpu: Cpu::X64,
            preference: Preference::Direct,
        },
    ));
    round(Message::Isolation);
    round(Message::Shutdown);
    round(Message::ShutdownReady);
    round(Message::ShutdownRelease);
    round(Message::Open(
        Release {
            origin: Origin::Android,
            issuer: [1; 32],
            name: Text::new("org.sample.trail").unwrap(),
            version: 3,
            source: [21; 32],
            request: Rights::VIEW,
            cpu: Cpu::X64,
        },
        Route::Fallback(Unsupported::ProgressIndicator),
    ));
    round(Message::Check(5, Rights::ALL));
    round(Message::Ok);
    round(Message::Close(1));
    round(Message::Position(2, false));
    round(Message::Location(Fix {
        lat_e7: 890_000_001,
        lon_e7: -1_800_000_000,
        accuracy_m: 23000,
        measured: 56,
    }));
    round(Message::Notify(
        3,
        5,
        Text::new("Walk").unwrap(),
        Text::new("3 miles").unwrap(),
    ));
    round(Message::Receipt(2));
    round(Message::Rejected(Error::Signature));
    round(Message::Hidden(2, 3, Phase::Stopped));
    round(Message::Done(Some(Error::Uncertain)));
    round(Message::Done(None));
    for action in [
        Action::Resize(super::view::Orientation::Portrait),
        Action::Resize(super::view::Orientation::Landscape),
        Action::Stop,
        Action::Finish,
        Action::Pause,
        Action::Resume(super::view::Orientation::Portrait),
        Action::Resume(super::view::Orientation::Landscape),
        Action::Quiesce,
        Action::Eof,
        Action::Drain,
        Action::Event(Input::Activate(9)),
        Action::Event(Input::Focus(8)),
        Action::Event(Input::Next),
        Action::Event(Input::Previous),
        Action::Event(Input::Back),
        Action::Event(Input::Replace(33, Text::new("north · café").unwrap())),
        Action::Keys(Text::new("text\n").unwrap()),
    ] {
        round(Message::Command(Command {
            invocation: 1,
            epoch: 2,
            action,
        }));
    }
    let mut files = Files::EMPTY;
    for i in 0..FILES {
        files
            .replace(&format!("record{i}"), &[i as u8; CAPACITY])
            .unwrap();
    }
    round(Message::Commit(2, 3, files.clone()));
    round(Message::Lease(Opening {
        invocation: 1,
        revision: 4,
        ceiling: Rights::ALL,
        files,
    }));
    let mut s = Surface::EMPTY;
    s.invocation = 1;
    s.epoch = 2;
    s.phase = Phase::Foreground;
    s.title = Text::new("Walk").unwrap();
    s.add(Node {
        id: 7,
        role: Role::Column,
        height: super::view::Extent::Fill,
        ..Node::EMPTY
    })
    .unwrap();
    s.add(Node {
        id: 11,
        parent: 7,
        role: Role::Edit,
        text: Text::new("north").unwrap(),
        width: super::view::Extent::Wrap,
        ..Node::EMPTY
    })
    .unwrap();
    let busy = Node {
        id: 18,
        parent: 7,
        role: Role::Busy,
        ..Node::EMPTY
    };
    for (maximum, value) in [(1, 0), (0, 1), (100, 65)] {
        assert_eq!(
            s.add(Node {
                maximum,
                value,
                ..busy
            }),
            Err(Error::InvalidCode)
        );
    }
    s.add(busy).unwrap();
    s.select(11).unwrap();
    let stats = Stats {
        revision: 2,
        instructions: 5,
        ..Stats::default()
    };
    for timeline in [
        Timeline::default(),
        Timeline {
            callbacks: 4 << 5 | 17,
            pending: Some(0),
            ..Timeline::default()
        },
        Timeline {
            callbacks: 9,
            delivered: Some((65535, -1)),
            returns: 8192,
            pending: None,
        },
        Timeline {
            callbacks: 9 << 5 | 3,
            delivered: Some((37, 0)),
            returns: 1,
            pending: None,
        },
    ] {
        round(Message::View(
            s.clone(),
            Stats {
                timeline: Some(timeline),
                ..stats
            },
            None,
        ));
    }
    let good = Timeline {
        callbacks: 9,
        delivered: Some((1, -1)),
        returns: 1,
        pending: None,
    };
    let mut frame = vec![0; LIMIT];
    let write = |t, bytes: &mut [u8]| {
        encode(
            1,
            &Message::View(
                s.clone(),
                Stats {
                    timeline: Some(t),
                    ..stats
                },
                None,
            ),
            bytes,
        )
    };
    for bad in [
        Timeline {
            callbacks: 0,
            ..good
        },
        Timeline {
            callbacks: 9 << 5 | 9,
            ..good
        },
        Timeline {
            callbacks: 25,
            ..good
        },
        Timeline {
            callbacks: 1 << 40 | 9,
            ..good
        },
        Timeline {
            pending: Some(0),
            ..good
        },
        Timeline { returns: 0, ..good },
        Timeline {
            delivered: Some((1, 1)),
            ..good
        },
        Timeline {
            returns: 8193,
            ..good
        },
    ] {
        assert_eq!(write(bad, &mut frame), Err(Error::Format));
    }
    let n = write(good, &mut frame).unwrap();
    assert_eq!(frame[20], 22);
    assert!(matches!(decode(&frame[..n],1),Ok(Message::View(_,s,None)) if s.timeline==Some(good)));
    for (offset, byte) in [(0, 0), (0, 25), (5, 1), (8, 0), (10, 1), (12, 4), (12, 1)] {
        let at = HEADER + 40 + offset;
        let old = core::mem::replace(&mut frame[at], byte);
        assert!(decode(&frame[..n], 1).is_err());
        frame[at] = old;
    }
    let offer = ShareText::new("café\n🌠").unwrap();
    let msg = Message::View(s.clone(), stats, Some(offer));
    let n = encode(1, &msg, &mut frame).unwrap();
    assert_eq!(frame[20], 24);
    assert!(matches!(decode(&frame[..n],1),Ok(Message::View(_,_,Some(value))) if value==offer));
    round(msg);
    for tag in [15, 22, 25] {
        frame[20] = tag;
        assert!(decode(&frame[..n], 1).is_err());
    }
    frame[20] = 24;
    let start = n - offer.as_str().len();
    for bad in [0, 13, 127, 255] {
        frame[start] = bad;
        assert!(decode(&frame[..n], 1).is_err());
    }
    assert!(
        encode(
            1,
            &Message::View(
                s.clone(),
                Stats {
                    timeline: Some(good),
                    ..stats
                },
                Some(offer)
            ),
            &mut frame
        )
        .is_err()
    );
    round(Message::View(s, stats, None));
    let image = vec![4; SCREEN_BYTES];
    for state in [
        State::Output,
        State::Input,
        State::Exit(12),
        State::Signal(7),
    ] {
        round(Message::Terminal(
            Console {
                invocation: 1,
                epoch: 2,
                state,
                stdout: &[1; 2048],
                stderr: &[2; 1024],
                screen: Some(&image),
                frame: 9,
            },
            stats,
        ));
    }
}

#[test]
fn tags_lengths_authority_and_flags_are_checked() {
    let mut data = vec![0; LIMIT + 1];
    let n = encode(2, &Message::Position(4, true), &mut data).unwrap();
    for index in [0, 16, 20, n - 1] {
        let old = data[index];
        data[index] = 255;
        assert!(decode(&data[..n], 2).is_err());
        data[index] = old;
    }
    data[21..29].fill(0);
    assert!(decode(&data[..n], 2).is_err());
    let n = encode(2, &Message::Check(1, Rights::VIEW), &mut data).unwrap();
    data[n - 1] = 128;
    assert!(decode(&data[..n], 2).is_err());
    let n = encode(
        2,
        &Message::Notify(1, 2, Text::new("t").unwrap(), Text::new("b").unwrap()),
        &mut data,
    )
    .unwrap();
    for bad in [0, 255] {
        data[n - 1] = bad;
        assert!(decode(&data[..n], 2).is_err());
    }
    assert!(decode(&data, 2).is_err());
    let c = Console {
        invocation: 1,
        epoch: 2,
        state: State::Input,
        stdout: &[],
        stderr: &[],
        screen: Some(&[0; 8]),
        frame: 1,
    };
    assert!(
        encode(
            1,
            &Message::Terminal(
                c,
                Stats {
                    revision: 1,
                    ..Stats::default()
                }
            ),
            &mut data
        )
        .is_err()
    );
    assert!(encode(1, &Message::Hidden(1, 2, Phase::Foreground), &mut data).is_err());
}

#[derive(Clone, Default)]
struct Pipe(std::rc::Rc<std::cell::RefCell<Vec<u8>>>);
impl Port for Pipe {
    fn put(&mut self, data: &[u8]) -> Result<()> {
        if !self.0.borrow().is_empty() {
            return Err(Error::State);
        }
        self.0.borrow_mut().extend_from_slice(data);
        Ok(())
    }
    fn get(&mut self, out: &mut [u8]) -> Result<usize> {
        let mut buf = self.0.borrow_mut();
        let n = buf.len();
        out[..n].copy_from_slice(&buf);
        buf.clear();
        Ok(n)
    }
}
#[test]
fn stale_and_out_of_turn_messages_permanently_close_the_conversation() {
    let wire = Pipe::default();
    let mut a = Box::new([0; LIMIT]);
    let mut b = Box::new([0; LIMIT]);
    let mut shell = Link::new(wire.clone(), &mut a, true);
    let mut peer = Link::new(wire.clone(), &mut b, false);
    shell.send(&Message::Ok).unwrap();
    let bytes = wire.0.borrow().clone();
    assert!(matches!(peer.receive(), Ok(Message::Ok)));
    peer.send(&Message::Rejected(Error::Denied)).unwrap();
    assert!(matches!(
        shell.receive(),
        Ok(Message::Rejected(Error::Denied))
    ));
    shell.send(&Message::Ok).unwrap();
    *wire.0.borrow_mut() = bytes;
    assert!(matches!(peer.receive(), Err(Error::Stale)));
    assert!(peer.closed());
    assert_eq!(peer.send(&Message::Ok), Err(Error::Closed));
    assert_eq!(shell.send(&Message::Ok), Err(Error::Closed));
    drop(shell);
    drop(peer);
    assert!(a.iter().chain(b.iter()).all(|&v| v == 0));
}

#[test]
fn location_questions_and_responses_have_closed_exact_encodings() {
    use super::view::{Answer, LocationList, Orientation, Question};
    let mut buffer = [0; 128];
    round(Message::Start(
        Orientation::Portrait,
        Start {
            item: Item::Lookout,
            cpu: Cpu::X64,
            preference: Preference::Automatic,
        },
    ));
    for names in [
        LocationList::Coarse,
        LocationList::CoarseFine,
        LocationList::FineCoarse,
    ] {
        for code in [0, 49, 65535] {
            let q = Question { code, names };
            round(Message::Prompt(1, 2, q));
            let n = encode(7, &Message::Prompt(1, 2, q), &mut buffer).unwrap();
            assert_eq!(buffer[20], 25);
            assert_eq!(&buffer[n - 3..n - 1], code.to_le_bytes());
            buffer[n - 1] = 3;
            assert!(decode(&buffer[..n], 7).is_err());
            for answer in [
                Answer::Deny,
                Answer::Cancel,
                Answer::Approximate,
                Answer::Precise,
                Answer::Current,
            ] {
                for mode in [Orientation::Portrait, Orientation::Landscape] {
                    let m = Message::Command(Command {
                        invocation: 1,
                        epoch: 2,
                        action: Action::Answer(q, answer, mode),
                    });
                    if answer == Answer::Current
                        || (answer == Answer::Precise && names == LocationList::Coarse)
                    {
                        assert!(encode(7, &m, &mut buffer).is_err());
                        continue;
                    }
                    round(m);
                    let n = encode(
                        7,
                        &Message::Command(Command {
                            invocation: 1,
                            epoch: 2,
                            action: Action::Answer(q, answer, mode),
                        }),
                        &mut buffer,
                    )
                    .unwrap();
                    assert_eq!(buffer[n - 6], 17);
                    for (off, bad) in [(1, 2), (2, 4), (3, 3)] {
                        let mut bad_tag = buffer;
                        bad_tag[n - off] = bad;
                        assert!(decode(&bad_tag[..n], 7).is_err());
                    }
                    if answer == Answer::Precise {
                        buffer[n - 3] = 0;
                        assert!(decode(&buffer[..n], 7).is_err());
                    }
                }
            }
        }
    }
}
