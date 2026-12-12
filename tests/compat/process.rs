//! Both current binary encodings exercise the same behavior and budgets.
use super::{
    Cpu, Error,
    archive::Statement,
    bytes,
    cpu::{
        Registers,
        elf::{Format, Image},
        lower::Plan,
        memory::{MAX, Space},
    },
    linux::abi::Operation,
    signature::Publisher,
};

macro_rules! data {
    ($name:literal, $cpu:expr) => {{
        match $cpu {
            Cpu::X64 => (
                bytes(include_str!(concat!($name, "x.hex"))),
                bytes(include_str!(concat!($name, "x_sig.hex"))),
            ),
            Cpu::Arm64 => (
                bytes(include_str!(concat!($name, "a.hex"))),
                bytes(include_str!(concat!($name, "a_sig.hex"))),
            ),
        }
    }};
}
const CPUS: [Cpu; 2] = [Cpu::X64, Cpu::Arm64];
fn publisher(cert: &[u8]) -> Publisher<'_> {
    Publisher::open(cert, &bytes(include_str!("pinned.hex")).try_into().unwrap()).unwrap()
}

#[test]
fn validate_all_paths_and_measure_the_original_elf() {
    let der = bytes(include_str!("leaf.hex"));
    let key = publisher(&der);
    for cpu in CPUS {
        for (mut exe, sig) in [
            data!("journal", cpu),
            data!("journal2", cpu),
            data!("coast", cpu),
            data!("family", cpu),
            data!("inspect", cpu),
            data!("fault", cpu),
            data!("spin", cpu),
            data!("stop", cpu),
        ] {
            let signed = Statement::verify(&exe, &sig, &key).unwrap();
            let image = Image::parse(signed.input(), cpu, Format::Static).unwrap();
            let plan = Plan::<Operation>::compile(&image)
                .unwrap_or_else(|e| panic!("{cpu:?} {} {e:?}", signed.name()));
            assert!(plan.operations() > 0);
            assert_eq!(plan.adaptable(), signed.name() != "org.example.coast");
            let mut arena = vec![0xa8; MAX];
            let mut mem = Space::load(&image, &mut arena).unwrap();
            let stack = mem.process_stack(&image, signed.name()).unwrap();
            assert_eq!(stack % 16, 0);
            assert_eq!(mem.get(stack, 8), Ok(1));
            let name = mem.get(stack + 8, 8).unwrap();
            assert_eq!(
                mem.read(name, signed.name().len()).unwrap(),
                signed.name().as_bytes()
            );
            assert_eq!(mem.get(name + signed.name().len() as u64, 1), Ok(0));
            assert_eq!(mem.get(stack + 16, 8), Ok(0));
            assert_eq!(mem.get(stack + 24, 8), Ok(0));
            assert_eq!(
                (mem.get(stack + 32, 8), mem.get(stack + 40, 8)),
                (Ok(6), Ok(4096))
            );
            assert_eq!(mem.get(stack + 56, 8), Ok(image.entry()));
            assert_eq!(mem.get(stack + 88, 8), Ok(0x400040));
            assert_eq!(mem.get(stack + 128, 8), Ok(0));
            assert_eq!(mem.get(0x420000, 8), Ok(0));
            *exe.last_mut().unwrap() ^= 0x40;
            assert_eq!(
                Statement::verify(&exe, &sig, &key).err(),
                Some(Error::Integrity)
            );
        }
    }
}

#[test]
fn raw_and_lowered_registers_agree_before_any_service() {
    let der = bytes(include_str!("leaf.hex"));
    let key = publisher(&der);
    for cpu in CPUS {
        for (exe, sig) in [
            data!("journal", cpu),
            data!("coast", cpu),
            data!("family", cpu),
            data!("inspect", cpu),
            data!("stop", cpu),
        ] {
            let signed = Statement::verify(&exe, &sig, &key).unwrap();
            let img = Image::parse(signed.input(), cpu, Format::Static).unwrap();
            let plan = Plan::<Operation>::compile(&img).unwrap();
            let mut left = vec![0; MAX];
            let mut right = vec![0; MAX];
            let mut a = Space::load(&img, &mut left).unwrap();
            let arg = a.process_stack(&img, signed.name()).unwrap();
            let mut b = a.copy_to(&mut right).unwrap();
            let mut orig = Registers::new(cpu, img.entry(), arg);
            let mut lowered = orig;
            let mut fa = 91;
            let mut fb = fa;
            let call = orig.until_call(&mut a, &mut fa).unwrap();
            let (op, args) = loop {
                if let Some(site) = plan.step(&mut lowered, &mut b, &mut fb).unwrap() {
                    break site;
                }
            };
            assert_eq!(args, call.args);
            assert_eq!(
                op,
                <Operation as super::cpu::lower::Site>::resolve(cpu, call.number)
            );
            assert_eq!(orig, lowered);
            assert_eq!(fa, fb);
        }
    }
}

#[test]
fn reject_invalid_jumps_misaligned_code_and_writable_executables() {
    for cpu in CPUS {
        let (original, _) = data!("spin", cpu);
        for index in [
            4, 5, 16, 18, 24, 32, 52, 54, 56, 68, 72, 80, 96, 104, 112, 124, 180,
        ] {
            let mut exe = original.clone();
            exe[index] ^= match index {
                24 | 56 | 96 => 0xff,
                104 => 4,
                68 => 2,
                124 => 8,
                180 => 1,
                _ => 1,
            };
            let result = Image::parse(&exe, cpu, Format::Static)
                .and_then(|image| Plan::<Operation>::compile(&image));
            assert!(result.is_err(), "{index}");
        }
        let mut middle = original.to_vec();
        if cpu == Cpu::X64 {
            middle[256..261].copy_from_slice(&[0xe9, 0xfc, 0xff, 0xff, 0xff]);
        } else {
            middle[256..260].copy_from_slice(&0x1400_0001u32.to_le_bytes());
        }
        assert!(
            Plan::<Operation>::compile(&Image::parse(&middle, cpu, Format::Static).unwrap())
                .is_err()
        );
    }
}

use super::{
    Result, Rights,
    bridge::{Preference, Route, Unsupported},
    digest,
    host::Host,
    linux::{Costs, Limits, Process, Program, Status, io::Blocked},
};
use core::cell::Cell;
const PREFS: [Preference; 2] = [Preference::Direct, Preference::Automatic];
fn run(p: &mut Process<'_>, slice: usize) -> Result<Status> {
    for _ in 0..10000 {
        match p.pump(slice)? {
            Status::Running => continue,
            value => return Ok(value),
        }
    }
    panic!("unexpected liveness failure")
}

fn check<'a>(cpu: Cpu, example: &'a (Vec<u8>, Vec<u8>)) -> Program<'a> {
    let der = bytes(include_str!("leaf.hex"));
    let p = Program::admit(&example.0, &example.1, &publisher(&der)).unwrap();
    let app = p.release();
    assert_eq!(app.cpu, cpu);
    assert_eq!(app.source, digest(&[&example.0]));
    assert_eq!(p.original(), &example.0);
    p
}

const INPUT: Status = Status::Waiting(Blocked::Input);

#[test]
fn real_journal_persists_across_processes_and_both_routes_agree() {
    let grants = Cell::new(Rights::ALL);
    let mut mem = vec![0; MAX];
    for cpu in CPUS {
        let original = data!("journal", cpu);
        let changed = data!("journal2", cpu);
        let v1 = check(cpu, &original);
        let v2 = check(cpu, &changed);
        let mut expected = None;
        for pref in PREFS {
            let mut host = Host::new(&grants);
            let counts;
            {
                let mut p = v1
                    .start(pref, &mut host, &mut mem, None, Limits::MAX)
                    .unwrap();
                assert_eq!(
                    p.route(),
                    if pref == Preference::Direct {
                        Route::Direct
                    } else {
                        Route::Adapted
                    }
                );
                assert_eq!(run(&mut p, 1), Ok(INPUT));
                assert_eq!(p.terminal().stdout(), b"Field journal\n> ");
                let old = p.costs();
                for _ in 0..3 {
                    assert_eq!(p.pump(32), Ok(INPUT));
                }
                assert_eq!(p.costs(), old);
                p.pause().unwrap();
                assert_eq!(p.input(b"unseen"), Err(Error::Closed));
                assert_eq!(p.pump(7), Ok(Status::Paused));
                p.resume().unwrap();
                p.input(b"Herons\n").unwrap();
                assert_eq!(run(&mut p, 16), Ok(INPUT));
                assert_eq!(p.revision(), 2);
                p.input(b"Twilight\n").unwrap();
                assert_eq!(run(&mut p, 16), Ok(INPUT));
                assert_eq!(
                    p.terminal().stdout(),
                    b"Field journal\n> Herons\nSaved\n> Twilight\nSaved\n> "
                );
                p.eof().unwrap();
                assert_eq!(run(&mut p, 1), Ok(Status::Exited(0)));
                counts = p.costs();
            }
            assert_eq!(host.files.open(0).unwrap().data(), b"Herons\nTwilight\n");
            assert_eq!(host.closed, [1]);
            assert_eq!(host.writes, [(1, 1), (1, 2)]);
            assert_eq!(counts, *expected.get_or_insert(counts));
            {
                let mut p = v2
                    .start(pref, &mut host, &mut mem, None, Limits::MAX)
                    .unwrap();
                assert_eq!(run(&mut p, 30), Ok(INPUT));
                assert_eq!(
                    p.terminal().stdout(),
                    b"My field journal\nHerons\nTwilight\n> "
                );
                p.input(b"Dawn\n").unwrap();
                assert_eq!(run(&mut p, 30), Ok(INPUT));
                assert!(p.terminal().stdout().ends_with(b"Dawn\nEntry saved\n> "));
            }
            assert_eq!(
                host.files.open(0).unwrap().data(),
                b"Herons\nTwilight\nDawn\n"
            );
            assert_eq!(host.closed, [1, 2]);
            assert!(mem.iter().all(|&x| x == 0));
        }
    }
}

#[test]
fn software_clone_wait_kill_and_private_descriptors() {
    let grants = Cell::new(Rights::ALL);
    let mut mem = vec![0; MAX];
    let mut child = vec![0; MAX];
    for cpu in CPUS {
        for (example, text, children) in [
            (data!("family", cpu), &b"ABC"[..], 1),
            (data!("inspect", cpu), b"llo", 0),
            (data!("stop", cpu), b"", 1),
        ] {
            let app = check(cpu, &example);
            let mut expected: Option<Costs> = None;
            for pref in PREFS {
                let mut host = Host::new(&grants);
                let mut p = app
                    .start(pref, &mut host, &mut mem, Some(&mut child), Limits::MAX)
                    .unwrap();
                assert_eq!(
                    run(&mut p, 17),
                    Ok(Status::Exited(0)),
                    "{} {cpu:?} {pref:?}",
                    app.release().name.as_str()
                );
                assert_eq!(p.terminal().stdout(), text);
                assert_eq!(p.costs().children, children);
                assert_eq!(p.costs(), *expected.get_or_insert(p.costs()));
                drop(p);
                assert!(mem.iter().chain(&child).all(|&v| v == 0));
                if text == b"ABC" {
                    assert_eq!(host.files.open(0).unwrap().data(), b"ABC");
                }
                if text == b"llo" {
                    assert_eq!(host.files.open(0).unwrap().data(), b"hello");
                }
            }
        }
    }
}

#[test]
fn no_retry_after_denial_revocation_or_ambiguous_commit() {
    let mut mem = vec![0; MAX];
    for cpu in CPUS {
        let sample = data!("journal", cpu);
        let program = check(cpu, &sample);
        for pref in PREFS {
            let grants = Cell::new(Rights::VIEW);
            let mut host = Host::new(&grants);
            let mut p = program
                .start(pref, &mut host, &mut mem, None, Limits::MAX)
                .unwrap();
            assert_eq!(run(&mut p, 31), Ok(Status::Exited(23)));
            assert_eq!(
                p.terminal().stdout(),
                b"Field journal\nCannot open journal\n"
            );
            drop(p);
            assert!(host.writes.is_empty());
            assert_eq!(host.opened.len(), 1);
            grants.set(Rights::ALL);
            let mut p = program
                .start(pref, &mut host, &mut mem, None, Limits::MAX)
                .unwrap();
            assert_eq!(run(&mut p, 31), Ok(INPUT));
            grants.set(Rights::NONE);
            assert_eq!(p.pump(8), Err(Error::Revoked));
            assert_eq!(p.input(b"denied"), Err(Error::Closed));
            drop(p);
            grants.set(Rights::ALL);
            for receipt in [Ok(15), Err(Error::Uncertain)] {
                host.fault = Some(receipt);
                let mut p = program
                    .start(pref, &mut host, &mut mem, None, Limits::MAX)
                    .unwrap();
                assert_eq!(run(&mut p, 64), Ok(INPUT));
                p.input(b"uncertain\n").unwrap();
                assert_eq!(run(&mut p, 64), Err(Error::Uncertain));
                assert_eq!(p.pump(8), Err(Error::Closed));
                assert!(p.terminal().stdout().is_empty());
            }
            assert_eq!(host.opened.len(), 4);
            assert_eq!(host.closed.len(), 4);
            assert_eq!(host.writes.len(), 2);
            assert_eq!(host.revision, 1);
        }
    }
}

#[test]
fn original_framebuffer_software_draws_both_exact_scenes() {
    let grants = Cell::new(Rights::VIEW);
    let mut mem = vec![0; MAX];
    let frames = [
        bytes("fa450580424ce66eb89a1b41ea3e6c0f26c3db1662fd206ee6dbd8015e69a7c0"),
        bytes("516b6f43004c523e2ac3ab810b87fa2a87fe6dad9a2a3bd24cad6263f5ace38d"),
    ];
    for cpu in CPUS {
        let sample = data!("coast", cpu);
        let program = check(cpu, &sample);
        assert_eq!(
            program.route(Preference::RequireAdaptation),
            Err(Error::Unsupported)
        );
        for pref in PREFS {
            let mut host = Host::new(&grants);
            let mut p = program
                .start(pref, &mut host, &mut mem, None, Limits::MAX)
                .unwrap();
            assert_eq!(
                p.route(),
                if pref == Preference::Direct {
                    Route::Direct
                } else {
                    Route::Fallback(Unsupported::DeviceControl)
                }
            );
            for i in 0..3 {
                if i != 0 {
                    p.input(b" ").unwrap();
                }
                assert_eq!(run(&mut p, 4096), Ok(INPUT));
                let pixels = p.terminal().screen().unwrap();
                assert_eq!(pixels.len(), 40960);
                assert_eq!(digest(&[pixels]).as_slice(), frames[i % 2]);
                assert_eq!(p.terminal().frame(), (i + 1) as u64);
            }
            assert!(p.costs().instructions > 150000);
            p.eof().unwrap();
            assert_eq!(run(&mut p, 4096), Ok(Status::Exited(0)));
            drop(p);
            assert_eq!(host.opened.len(), 1);
            assert!(host.writes.is_empty());
        }
    }
}

#[test]
fn faults_and_exhaustion_have_no_reactivation_path() {
    let grants = Cell::new(Rights::ALL);
    let mut mem = vec![0; MAX];
    for cpu in CPUS {
        for (sample, want) in [
            (data!("spin", cpu), Error::Budget),
            (data!("fault", cpu), Error::Address),
        ] {
            let program = check(cpu, &sample);
            for pref in PREFS {
                let mut host = Host::new(&grants);
                let budget = Limits {
                    instructions: 321,
                    ..Limits::MAX
                };
                let mut p = program
                    .start(pref, &mut host, &mut mem, None, budget)
                    .unwrap();
                assert_eq!(run(&mut p, 17), Err(want));
                assert_eq!(p.pump(2), Err(Error::Closed));
                if want == Error::Budget {
                    assert_eq!(p.costs().instructions, 321);
                }
                drop(p);
                assert_eq!(host.opened.len(), 1);
                assert_eq!(host.closed, [1]);
                assert!(host.writes.is_empty());
            }
        }
    }
}

#[test]
fn consumer_backpressure_does_not_duplicate_output_or_charge_waits() {
    let grants = Cell::new(Rights::ALL);
    let mut mem = vec![0; MAX];
    for cpu in CPUS {
        let sample = data!("journal", cpu);
        let program = check(cpu, &sample);
        for pref in PREFS {
            let mut host = Host::new(&grants);
            let mut p = program
                .start(pref, &mut host, &mut mem, None, Limits::MAX)
                .unwrap();
            let mut drain = [0; 512];
            assert_eq!(run(&mut p, 100), Ok(INPUT));
            p.drain(false, &mut drain);
            let mut expected = vec![];
            let mut actual = vec![];
            let mut pauses = 0;
            for _ in 0..256 {
                p.input(b"gull\n").unwrap();
                expected.extend_from_slice(b"gull\nSaved\n> ");
                loop {
                    let state = run(&mut p, 100).unwrap();
                    if state == INPUT {
                        break;
                    }
                    assert_eq!(state, Status::Waiting(Blocked::Output));
                    pauses += 1;
                    let cost = p.costs();
                    assert_eq!(p.pump(100), Ok(state));
                    assert_eq!(cost, p.costs());
                    let n = p.drain(false, &mut drain);
                    actual.extend_from_slice(&drain[..n]);
                }
            }
            actual.extend_from_slice(p.terminal().stdout());
            assert!(pauses > 0);
            assert_eq!(actual, expected);
        }
    }
}

#[test]
fn loss_of_view_or_denied_commit_stops_the_current_dispatch() {
    let grants = Cell::new(Rights::ALL);
    let mut mem = vec![0; MAX];
    for cpu in CPUS {
        let sample = data!("journal", cpu);
        let program = check(cpu, &sample);
        for pref in PREFS {
            for denied_view in [true, false] {
                let mut host = Host::new(&grants);
                if denied_view {
                    host.deny_after = Some(4);
                } else {
                    host.fault = Some(Err(Error::Denied));
                }
                let mut p = program
                    .start(pref, &mut host, &mut mem, None, Limits::MAX)
                    .unwrap();
                p.input(b"never publish this\n").unwrap();
                assert_eq!(p.pump(1000), Err(Error::Denied));
                assert!(p.terminal().stdout().is_empty() && p.terminal().screen().is_none());
                assert_eq!(p.input(b"more"), Err(Error::Closed));
                assert_eq!(p.pump(10), Err(Error::Closed));
                drop(p);
                assert_eq!(host.closed, [1]);
                assert_eq!(host.writes.len(), usize::from(!denied_view));
                assert!(host.files.is_empty());
            }
        }
    }
}

#[test]
fn creation_is_durable_even_after_a_read_only_handle_closes() {
    use super::cpu::lower::Site;
    let grants = Cell::new(Rights::ALL);
    let mut mem = vec![0; MAX];
    for cpu in CPUS {
        let sample = data!("readonly", cpu);
        let program = check(cpu, &sample);
        assert_eq!(program.sidecar(), sample.1);
        let dev = if cpu == Cpu::X64 { 16 } else { 29 };
        assert_eq!(
            Operation::resolve(cpu, 0x100000000 + dev),
            Operation::Device
        );
        for pref in PREFS {
            let mut host = Host::new(&grants);
            for _ in 0..2 {
                let mut p = program
                    .start(pref, &mut host, &mut mem, None, Limits::MAX)
                    .unwrap();
                assert_eq!(run(&mut p, 77), Ok(INPUT));
                p.abort();
                drop(p);
                assert_eq!(host.files.open(0).unwrap().name(), "empty.txt");
                assert_eq!(host.files.open(0).unwrap().data(), b"");
                assert_eq!(host.writes, [(1, 1)]);
            }
        }
    }
    let (input, _) = data!("journal", Cpu::X64);
    let signed = bytes(include_str!("badrights.hex"));
    let der = bytes(include_str!("leaf.hex"));
    assert_eq!(
        Program::admit(&input, &signed, &publisher(&der)).err(),
        Some(Error::Policy)
    );
}

#[path = "checksums.rs"]
mod checksums;

#[path = "throughput.rs"]
mod throughput;

#[path = "packing_engine.rs"]
mod packing_engine;
