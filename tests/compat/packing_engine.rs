//! Packing List oracle. No trusted widget or storage code participates here.
use super::*;

const LIMITS: Limits = Limits {
    instructions: 1_500_000,
    calls: 1024,
    children: 0,
};
const HELP: &[u8] = b"toggle N  name N TEXT  show  quit\n> ";
const INVALID: &[u8] = b"Invalid command\n";
const DENIED: &[u8] = b"Cannot read list\n";
const FIRST: [&str; 3] = ["Passport", "Charger", "Water"];

fn document(labels: [&str; 3], mask: u8) -> Vec<u8> {
    let mut bytes = b"Packing\n".to_vec();
    for (i, name) in labels.iter().enumerate() {
        let mark = if mask & (1 << i) == 0 { ' ' } else { 'x' };
        bytes.extend(format!("{} [{mark}] {name}", i + 1).as_bytes());
        bytes.extend(vec![b' '; 32 - name.len()]);
        bytes.push(b'\n');
    }
    assert_eq!(bytes.len(), 125);
    bytes
}
fn frame(labels: [&str; 3], mask: u8) -> Vec<u8> {
    [document(labels, mask).as_slice(), HELP].concat()
}

#[test]
fn compiler_produced_program_controls_checklist_and_persistent_file() {
    let grants = Cell::new(Rights::VIEW.with(Rights::DOCUMENT));
    let mut mem = vec![0; 160 * 1024];
    for cpu in CPUS {
        let first = data!("pack", cpu);
        let revised = data!("pack2", cpu);
        let v1 = check(cpu, &first);
        let v2 = check(cpu, &revised);
        assert_ne!(first.0, revised.0);
        let mut expected = None;
        for pref in PREFS {
            let mut host = Host::new(&grants);
            let cost;
            {
                let mut p = v1.start(pref, &mut host, &mut mem, None, LIMITS).unwrap();
                let mut out = frame(FIRST, 0);
                assert_eq!(run(&mut p, 1), Ok(INPUT));
                assert_eq!(p.terminal().stdout(), out);
                assert!(!p.terminal().screen().is_some());
                assert_eq!(p.revision(), 1);
                let c = p.costs();
                assert_eq!(p.pump(60), Ok(INPUT));
                assert_eq!(p.costs(), c);
                p.pause().unwrap();
                assert_eq!(p.input(b"toggle 1\n"), Err(Error::Closed));
                p.resume().unwrap();
                let edit = ["Passport", "Café", "Water"];
                let short = ["Passport", "A", "Water"];
                for (input, names, mask, rev) in [
                    ("toggle 1\n", FIRST, 1, 2),
                    ("name 2 Café\n", edit, 1, 3),
                    ("name 2 Café\n", edit, 1, 3),
                    ("show\n", edit, 1, 3),
                    ("name 2 A\n", short, 1, 4),
                    ("toggle 3\n", short, 5, 5),
                    ("name 2 Café\n", edit, 5, 6),
                ] {
                    let data = input.as_bytes();
                    // Includes a UTF-8 scalar across separate completed reads.
                    for (i, b) in data.iter().enumerate() {
                        p.input(&[*b]).unwrap();
                        assert_eq!(run(&mut p, 23), Ok(INPUT));
                        if i + 1 == data.len() {
                            out.extend(frame(names, mask));
                        }
                        assert_eq!(p.terminal().stdout(), out);
                        assert_eq!(p.terminal().stderr(), b"");
                    }
                    assert_eq!(p.revision(), rev);
                }
                p.input(b"quit\n").unwrap();
                assert_eq!(run(&mut p, 5), Ok(Status::Exited(0)));
                assert_eq!(p.terminal().stdout(), out);
                cost = p.costs();
                assert_eq!(cost.children, 0);
                assert!(cost.peak_mapped <= 160 * 1024);
            }
            if let Some(baseline) = expected {
                assert_eq!(cost, baseline)
            }
            expected = Some(cost);
            println!("{cpu:?} {pref:?} nodes={} {cost:?}", v1.operations());
            assert_eq!(host.writes, [(1, 1), (1, 2), (1, 3), (1, 4), (1, 5)]);
            assert_eq!(host.files.len(), 1);
            assert_eq!(host.files.open(0).unwrap().name(), "packing.txt");
            let after = ["Passport", "Café", "Water"];
            assert_eq!(host.files.open(0).unwrap().data(), document(after, 5));
            // The new default only applies without a stored file.
            for fresh in [false, true] {
                if fresh {
                    host.files.clear();
                }
                let mut p = v2.start(pref, &mut host, &mut mem, None, LIMITS).unwrap();
                assert_eq!(run(&mut p, 67), Ok(INPUT));
                assert_eq!(
                    p.terminal().stdout(),
                    if fresh {
                        frame(["Passport", "Charger", "Bottle"], 0)
                    } else {
                        frame(after, 5)
                    }
                );
                p.eof().unwrap();
                assert_eq!(run(&mut p, 7), Ok(Status::Exited(0)));
            }
            assert!(host.files.is_empty());
            assert_eq!(host.writes.len(), 5);
            assert!(host.notices.is_empty() && host.locations == 0);
        }
    }
}

fn invocation(
    host: &mut Host<'_>,
    prog: &Program<'_>,
    pref: Preference,
    mem: &mut [u8],
    input: &[u8],
) -> (Vec<u8>, Vec<u8>, u8, Costs) {
    let mut proc = prog.start(pref, host, mem, None, LIMITS).unwrap();
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let mut remaining = input;
    let mut closed = false;
    for _ in 0..512 {
        let status = run(&mut proc, 71).unwrap();
        let mut buf = [0u8; 137];
        for err in [false, true] {
            let dst = if err { &mut stderr } else { &mut stdout };
            loop {
                let n = proc.drain(err, &mut buf);
                if n == 0 {
                    break;
                }
                dst.extend(&buf[..n]);
            }
        }
        match status {
            INPUT if !remaining.is_empty() => {
                let n = remaining.len().min(317);
                proc.input(&remaining[..n]).unwrap();
                remaining = &remaining[n..];
            }
            INPUT if !closed => {
                proc.eof().unwrap();
                closed = true;
            }
            Status::Waiting(Blocked::Output | Blocked::ErrorOutput) => (),
            Status::Exited(n) => return (stdout, stderr, n, proc.costs()),
            _ => panic!("unexpected {status:?}"),
        }
    }
    panic!("run did not terminate");
}

#[test]
fn malformed_commands_cannot_create_a_file_or_consume_a_following_command() {
    let grants = Cell::new(Rights::ALL);
    let mut mem = vec![0; MAX];
    let mut commands = Vec::new();
    let mut count = 0;
    for data in [
        b"".as_slice(),
        b"toggle 0",
        b"toggle 4",
        b"toggle 2 ",
        b"toggle 2 x",
        b"quit ",
        b" show",
        b"show 1",
        b"name 2 ",
        b"name 2  Tent",
        b"name 2 Tent ",
        b"name 2 x\x1b",
        b"name 3 a\r",
        b"name 0 a",
        b"name 4 a",
        b"name 9 a",
        b"name 2 a\0b",
    ] {
        commands.extend(data);
        commands.push(b'\n');
        count += 1;
    }
    for bad in [
        b"\x80".as_slice(),
        b"\xc0\x80",
        b"\xc2\x9f",
        b"\xc2\xa0",
        b"\xc3",
        b"\xe0\x80\x80",
        b"\xed\xa0\x80",
        b"\xf0\x80\x80\x80",
        b"\xf4\x90\x80\x80",
        b"\xf8\x90\x80\x80",
        "\u{061c}".as_bytes(),
        "\u{200f}".as_bytes(),
        "\u{2028}".as_bytes(),
        "\u{202e}".as_bytes(),
        "\u{2066}".as_bytes(),
        "\u{feff}".as_bytes(),
        "\u{3000}".as_bytes(),
    ] {
        commands.extend(b"name 1 ");
        commands.extend(bad);
        commands.push(b'\n');
        count += 1;
    }
    for length in [33, 34, 55, 65, 1024] {
        commands.extend(b"name 1 ");
        commands.extend(vec![b'a'; length]);
        commands.push(b'\n');
        count += 1;
    }
    commands.extend(b"toggle 3");
    for cpu in CPUS {
        let package = data!("pack", cpu);
        let program = check(cpu, &package);
        let mut reference = None;
        for pref in PREFS {
            let mut host = Host::new(&grants);
            let bad = invocation(&mut host, &program, pref, &mut mem, &commands);
            assert_eq!(bad.0, frame(FIRST, 0).repeat(count + 1));
            assert_eq!(bad.1, INVALID.repeat(count + 1));
            assert_eq!(bad.2, 2);
            if let Some(previous) = &reference {
                assert_eq!(previous, &bad);
            }
            reference = Some(bad);
            assert!(host.files.is_empty() && host.writes.is_empty());
            let valid = invocation(
                &mut host,
                &program,
                pref,
                &mut mem,
                &[
                    b"toggle 2".as_slice(),
                    &vec![b'x'; 600],
                    b"\ntoggle 3\nquit\ntoggle 2\n",
                ]
                .concat(),
            );
            assert_eq!(
                valid.0,
                [frame(FIRST, 0), frame(FIRST, 0), frame(FIRST, 4)].concat()
            );
            assert_eq!((valid.1.as_slice(), valid.2), (INVALID, 0));
            assert_eq!(host.writes.len(), 1);
        }
    }
}

#[test]
fn utf8_boundaries_and_labels_that_look_like_commands_are_data() {
    let grants = Cell::new(Rights::ALL);
    let mut mem = vec![0; MAX];
    for cpu in CPUS {
        let package = data!("pack", cpu);
        let program = check(cpu, &package);
        let mut reference = None;
        for pref in PREFS {
            let mut host = Host::new(&grants);
            let mut input = String::new();
            let mut out = frame(FIRST, 0);
            let a = "é".repeat(15) + "A";
            let b = "🌊".repeat(8);
            let labels = [
                a.as_str(),
                b.as_str(),
                "Café au lait",
                "Cafe\u{301}",
                "toggle 2",
                "[x] 3",
                "A  B",
                "\u{10ffff}",
                "🧤",
            ];
            for label in labels {
                input.push_str(&format!("name 1 {label}\n"));
                out.extend(frame([label, FIRST[1], FIRST[2]], 0));
            }
            let result = invocation(&mut host, &program, pref, &mut mem, input.as_bytes());
            assert_eq!(result.2, 0);
            assert!(result.1.is_empty());
            assert_eq!(result.0, out);
            if let Some(previous) = &reference {
                assert_eq!(previous, &result);
            }
            reference = Some(result);
            assert_eq!(host.writes.len(), labels.len());
            assert_eq!(
                host.files.open(0).unwrap().data(),
                document(["🧤", FIRST[1], FIRST[2]], 0)
            );
        }
    }
}

#[test]
fn malformed_existing_documents_are_never_overwritten_with_defaults() {
    let grants = Cell::new(Rights::ALL);
    let mut mem = vec![0; MAX];
    let healthy = document(["Passport", "🔋", "Water"], 3);
    let mut cases: Vec<_> = (0..125).map(|n| healthy[..n].to_vec()).collect();
    cases.push([healthy.as_slice(), b"\n"].concat());
    for (pos, byte) in [
        (0, b'p'),
        (7, b' '),
        (8, b'2'),
        (9, b'_'),
        (10, b'('),
        (11, b'X'),
        (12, b'>'),
        (13, b'-'),
        (14, b' '),
        (20, 0),
        (46, b' '),
        (47, b'3'),
        (53, 0xc1),
        (54, 0xff),
        (56, 0x41),
        (85, 0x7f),
        (86, b'1'),
        (89, 3),
        (124, 0),
    ] {
        let mut broken = healthy.clone();
        broken[pos] = byte;
        cases.push(broken);
    }
    let mut empty = healthy.clone();
    empty[14..46].fill(b' ');
    cases.push(empty);
    for cpu in CPUS {
        let package = data!("pack", cpu);
        let program = check(cpu, &package);
        for pref in PREFS {
            let mut host = Host::new(&grants);
            for bytes in &cases {
                host.files.replace("packing.txt", bytes).unwrap();
                let result = invocation(&mut host, &program, pref, &mut mem, b"toggle 1\n");
                assert_eq!(
                    (result.0.as_slice(), result.1.as_slice(), result.2),
                    (&[][..], DENIED, 3)
                );
                assert_eq!(host.files.open(0).unwrap().data(), bytes);
                assert!(host.writes.is_empty() && host.revision == 1);
            }
        }
    }
}

#[test]
fn packing_requires_storage_and_an_exact_receipt_without_retries() {
    let grants = Cell::new(Rights::ALL);
    let mut mem = vec![0; MAX];
    for cpu in CPUS {
        let package = data!("pack", cpu);
        let prog = check(cpu, &package);
        for pref in PREFS {
            let mut host = Host::new(&grants);
            let secret = document(["Passport", "Charger", "not public"], 7);
            host.files.replace("packing.txt", &secret).unwrap();
            grants.set(Rights::VIEW);
            let blocked = invocation(&mut host, &prog, pref, &mut mem, b"toggle 1\n");
            assert!(blocked.0.is_empty() && blocked.1 == DENIED && blocked.2 == 3);
            assert!(host.writes.is_empty());
            grants.set(Rights::ALL);
            let mut p = prog.start(pref, &mut host, &mut mem, None, LIMITS).unwrap();
            assert_eq!(run(&mut p, 113), Ok(INPUT));
            let first = p.terminal().stdout().to_vec();
            grants.set(Rights::VIEW);
            p.input(b"toggle 1\n").unwrap();
            assert_eq!(run(&mut p, 113), Ok(Status::Exited(4)));
            assert_eq!(p.terminal().stdout(), first);
            assert_eq!(p.terminal().stderr(), b"Cannot save list\n");
            drop(p);
            assert_eq!(host.files.open(0).unwrap().data(), secret);
            assert!(host.writes.is_empty());
            grants.set(Rights::ALL);
            for result in [Err(Error::Denied), Err(Error::Uncertain), Ok(9)] {
                let mut host = Host::new(&grants);
                host.files.replace("packing.txt", &secret).unwrap();
                host.fault = Some(result);
                let mut p = prog.start(pref, &mut host, &mut mem, None, LIMITS).unwrap();
                assert_eq!(run(&mut p, 16), Ok(INPUT));
                p.input(b"toggle 1\n").unwrap();
                assert_eq!(
                    run(&mut p, 16),
                    Err(result.err().unwrap_or(Error::Uncertain))
                );
                assert_eq!(p.pump(16), Err(Error::Closed));
                assert_eq!(p.input(b"toggle 1\n"), Err(Error::Closed));
                drop(p);
                assert_eq!(host.writes, [(1, 1)]);
                assert_eq!(host.files.open(0).unwrap().data(), secret);
                assert_eq!(host.closed, [1]);
            }
        }
    }
}

#[test]
fn output_pressure_and_uncommitted_edits_never_replay() {
    let grants = Cell::new(Rights::ALL);
    let mut mem = vec![0; MAX];
    for cpu in CPUS {
        let package = data!("pack", cpu);
        let prog = check(cpu, &package);
        for pref in PREFS {
            let mut host = Host::new(&grants);
            let mut p = prog.start(pref, &mut host, &mut mem, None, LIMITS).unwrap();
            let input = b"toggle 2\n".repeat(20);
            p.input(&input).unwrap();
            p.eof().unwrap();
            assert_eq!(run(&mut p, 128), Ok(Status::Waiting(Blocked::Output)));
            let cost = p.costs();
            for _ in 0..10 {
                assert_eq!(p.pump(32), Ok(Status::Waiting(Blocked::Output)));
                assert_eq!(p.costs(), cost);
            }
            let mut out = Vec::<u8>::new();
            let mut buf = [0u8; 479];
            for _ in 0..16 {
                let n = p.drain(false, &mut buf);
                out.extend(&buf[..n]);
                match run(&mut p, 128).unwrap() {
                    Status::Waiting(Blocked::Output) => continue,
                    Status::Exited(0) => break,
                    _ => panic!("unexpected block"),
                }
            }
            out.extend(p.terminal().stdout());
            let expected: Vec<u8> = (0..=20).flat_map(|n| frame(FIRST, 2 * (n % 2))).collect();
            assert_eq!(out, expected);
            drop(p);
            assert_eq!(host.writes.len(), 20);
            assert_eq!(host.revision, 21);
            assert_eq!(host.files.open(0).unwrap().data(), document(FIRST, 0));
            let mut p = prog.start(pref, &mut host, &mut mem, None, LIMITS).unwrap();
            p.input(b"name 2 unfinished").unwrap();
            assert_eq!(run(&mut p, 128), Ok(INPUT));
            p.abort();
            drop(p);
            assert_eq!(host.writes.len(), 20);
        }
    }
}

#[path = "packing_abi.rs"]
mod abi;
