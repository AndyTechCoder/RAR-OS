//! A compiler, linker and two program revisions independent of either
//! instruction backend. No oracle invokes the test executable on a host.
use super::*;

fn u16_at(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes(b[i..i + 2].try_into().unwrap())
}
fn u32_at(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes(b[i..i + 4].try_into().unwrap())
}
fn u64_at(b: &[u8], i: usize) -> u64 {
    u64::from_le_bytes(b[i..i + 8].try_into().unwrap())
}

#[test]
fn compiler_output_has_checked_geometry_and_private_entry() {
    for isa in CPUS {
        for (raw, sig) in [data!("sum", isa), data!("sum2", isa)] {
            assert!(raw.len() < 16384);
            assert_eq!(u16_at(&raw, 16), 2);
            assert_eq!(u16_at(&raw, 18), isa.machine());
            assert_eq!(u16_at(&sig, 10), 1);
            assert_eq!(u64_at(&raw, 32), 64);
            assert_eq!(u16_at(&raw, 54), 56);
            assert_eq!(u16_at(&raw, 56), 5);
            let h = |n| &raw[64 + n * 56..120 + n * 56];
            let mut top = 0;
            for (i, (kind, flags)) in [(6, 4), (1, 4), (1, 5), (1, 6), (0x6474e551, 6)]
                .into_iter()
                .enumerate()
            {
                let row = h(i);
                assert_eq!((u32_at(row, 0), u32_at(row, 4)), (kind, flags));
                let (offset, base) = (u64_at(row, 8), u64_at(row, 16));
                let (bytes, len) = (u64_at(row, 32), u64_at(row, 40));
                assert!(bytes <= len && offset + bytes <= raw.len() as u64);
                if kind == 1 {
                    assert_eq!(base % 4096, offset % 4096);
                    assert_eq!(u64_at(row, 48), 4096);
                    assert!(base >= top && len > 0 && base + len <= 0x7000_0000);
                    top = (base + len).next_multiple_of(4096);
                }
            }
            let phdr = u64_at(h(1), 16) + 64;
            assert_eq!(u64_at(h(1), 8), 0);
            assert!(u64_at(h(1), 32) >= 64 + 5 * 56);
            assert_eq!((u64_at(h(0), 8), u64_at(h(0), 16)), (64, phdr));
            assert_eq!((u64_at(h(0), 32), u64_at(h(0), 40)), (280, 280));
            let entry = u64_at(&raw, 24);
            let text = u64_at(h(2), 16);
            assert!((text..text + u64_at(h(2), 32)).contains(&entry));
            let (data, file) = (u64_at(h(3), 16), u64_at(h(3), 32));
            assert!(file >= 4 && u64_at(h(3), 40) >= file + 32);
            let image = Image::parse(&raw, isa, Format::Static).unwrap();
            assert_eq!(image.program_headers(), Some((phdr, 5)));
            let mut buf = vec![0xa5; 160 * 1024];
            {
                let mut mem = Space::load(&image, &mut buf).unwrap();
                let name = "org.example.sum";
                let start = mem.process_stack(&image, name).unwrap();
                assert_eq!(start & 15, 0);
                let arg = mem.get(start + 8, 8).unwrap();
                assert_eq!(mem.read(arg, name.len() + 1).unwrap(), b"org.example.sum\0");
                let expected = [
                    1, arg, 0, 0, 6, 4096, 9, entry, 31, arg, 3, phdr, 4, 56, 5, 5, 0, 0,
                ];
                for (i, want) in expected.into_iter().enumerate() {
                    assert_eq!(mem.get(start + i as u64 * 8, 8), Ok(want));
                }
                assert_eq!(mem.read(phdr, 280).unwrap(), &raw[64..344]);
                assert_eq!(mem.read(data + file, 32).unwrap(), &[0; 32]);
                assert!(mem.put(text, 1, 0).is_err() && mem.put(phdr, 1, 0).is_err());
                assert!(mem.fetch(data, 4).is_err() && mem.fetch(start, 4).is_err());
                assert!(mem.put(start - 128, 8, 9).is_ok());
            }
            assert!(buf.iter().all(|&b| b == 0));
        }
    }
}

#[test]
fn static_programs_refuse_loader_work_bad_headers_or_platform_features() {
    for isa in CPUS {
        let (raw, _) = data!("sum", isa);
        let mut reordered = raw.clone();
        reordered[64..64 + 2 * 56].rotate_left(56);
        assert!(Image::parse(&reordered, isa, Format::Static).is_err());
        let sh = u64_at(&raw, 40) as usize;
        let invalid = |pos: usize, value: &[u8]| {
            let mut bad = raw.clone();
            bad[pos..pos + value.len()].copy_from_slice(value);
            assert!(
                Image::parse(&bad, isa, Format::Static).is_err(),
                "accepted at {pos} value {value:?}"
            );
        };
        for ty in [4u32, 6, 9, 11, 19] {
            invalid(sh + 64 + 4, &ty.to_le_bytes());
        }
        invalid(sh + 64 + 8, &0x400_u64.to_le_bytes());
        for ty in [2u32, 3, 7] {
            invalid(64 + 4 * 56, &ty.to_le_bytes());
        }
        for (offset, value) in [
            (24, 0x400000u64),
            (24, 0x402000),
            (64 + 16, 0x400080),
            (64 + 56 + 32, 64),
            (64 + 56 * 2 + 8, 4097),
            (64 + 56 * 2 + 48, 3),
            (64 + 56 * 3 + 16, 0x401000),
        ] {
            invalid(offset, &value.to_le_bytes());
        }
        for seg in [2, 3, 4] {
            invalid(64 + 56 * seg + 4, &7u32.to_le_bytes());
        }
        // Sections are optional, even when the table of program headers
        // is resident. No symbol or section index determines the entry.
        let mut clean = raw.clone();
        clean[40..48].fill(0);
        clean[58..64].fill(0);
        let image = Image::parse(&clean, isa, Format::Static).unwrap();
        assert_eq!(image.entry(), u64_at(&raw, 24));
    }
}

const PROMPT: &[u8] = b"Text to check\n";
const LONG: &[u8] = b"Line exceeds 255 bytes\n";

fn checksum(line: &[u8], version: u32) -> Vec<u8> {
    let mut out = PROMPT.to_vec();
    let bytes = line.split(|&n| n == 10).next().unwrap();
    if bytes.len() <= 255 {
        let mut h = if version == 1 {
            2166136261u64
        } else {
            305419896
        };
        for byte in bytes {
            h = ((h ^ u64::from(*byte)) * 16_777_619) % 4_294_967_296;
        }
        out.extend(format!("{h:08X}  {:03} bytes\n", bytes.len()).as_bytes());
    }
    out
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Failure {
    None,
    Startup,
    Read,
    BadLength,
    Write,
    NoProgress,
    Stderr,
}

// Force one-byte progress to test partial transfers even on tiny outputs.
// A negative return is an application-visible result, never an OS retry.
fn exercise(cpu: Cpu, raw: &[u8], failure: Failure, input: &[u8]) -> (u64, Vec<u8>, Vec<u8>, u64) {
    let image = Image::parse(raw, cpu, Format::Static).unwrap();
    let mut data = vec![0; 160 * 1024];
    let mut mem = Space::load(&image, &mut data).unwrap();
    let sp = mem.process_stack(&image, "org.example.sum").unwrap();
    if failure == Failure::Startup {
        mem.put(sp, 8, 2).unwrap();
    }
    let mut reg = Registers::new(cpu, image.entry(), sp);
    let (mut left, mut out, mut err) = (input, Vec::new(), Vec::new());
    let mut fuel = 100_000;
    loop {
        let call = reg
            .until_call(&mut mem, &mut fuel)
            .unwrap_or_else(|e| panic!("{cpu:?} {failure:?} {:x} {e:?}", reg.pc()));
        let [fd, address, length, ..] = call.args;
        let result = match (cpu, call.number) {
            (Cpu::X64, 60) | (Cpu::Arm64, 93) => return (fd, out, err, 100_000 - fuel),
            (Cpu::X64, 0) | (Cpu::Arm64, 63) => {
                assert_eq!((fd, length), (0, 32));
                match failure {
                    Failure::Read => -5,
                    Failure::BadLength => 33,
                    _ if left.is_empty() => 0,
                    _ => {
                        mem.put(address, 1, left[0].into()).unwrap();
                        left = &left[1..];
                        1
                    }
                }
            }
            (Cpu::X64, 1) | (Cpu::Arm64, 64) => {
                assert!(matches!(fd, 1 | 2) && (1..=32).contains(&length));
                let bytes = mem.read(address, length as usize).unwrap();
                match failure {
                    Failure::Stderr => -5,
                    Failure::NoProgress if fd == 1 => 0,
                    Failure::Write if fd == 1 && out.len() == PROMPT.len() => -9,
                    _ => {
                        (if fd == 1 { &mut out } else { &mut err }).push(bytes[0]);
                        1
                    }
                }
            }
            _ => panic!("unrequested call {call:?}"),
        };
        reg.result(result);
    }
}

#[test]
fn raw_compiler_output_handles_fragmentation_eof_and_negative_results() {
    assert_eq!(
        checksum(b"hello", 1),
        b"Text to check\n4F9F2CAB  005 bytes\n"
    );
    let long = [0xaa; 256];
    let final_lf = [&long[..255], b"\nignored beyond LF"].concat();
    for cpu in CPUS {
        for (i, (raw, _)) in [data!("sum", cpu), data!("sum2", cpu)]
            .into_iter()
            .enumerate()
        {
            for line in [
                b"".as_slice(),
                b"hello\nskip",
                b"\0\x80\r\n",
                &long[..255],
                final_lf.as_slice(),
                &long,
            ] {
                let (status, out, err, _) = exercise(cpu, &raw, Failure::None, line);
                let large = line.iter().take_while(|&&b| b != b'\n').count() > 255;
                assert_eq!(out, checksum(line, i as u32 + 1));
                assert_eq!(status, if large { 65 } else { 0 });
                assert_eq!(err, if large { LONG } else { b"" });
            }
            for (fault, code, stdout, stderr) in [
                (
                    Failure::Startup,
                    70,
                    b"".as_slice(),
                    b"Startup failed\n".as_slice(),
                ),
                (Failure::Read, 74, PROMPT, b"Read failed\n"),
                (Failure::BadLength, 74, PROMPT, b"Read failed\n"),
                (Failure::Write, 74, PROMPT, b"Write failed\n"),
                (Failure::NoProgress, 74, b"", b"Write failed\n"),
                (Failure::Stderr, 74, b"", b""),
            ] {
                let (status, out, err, _) = exercise(cpu, &raw, fault, b"hello\n");
                assert_eq!(
                    (status, out.as_slice(), err.as_slice()),
                    (code, stdout, stderr),
                    "{cpu:?} {fault:?}"
                );
            }
        }
    }
}

#[test]
fn application_service_runs_original_compiler_bytes_on_both_routes() {
    let mut data = vec![0u8; 160 * 1024];
    for cpu in CPUS {
        for (i, source) in [data!("sum", cpu), data!("sum2", cpu)]
            .into_iter()
            .enumerate()
        {
            let v = i as u32 + 1;
            let program = check(cpu, &source);
            let release = program.release();
            assert_eq!((release.request, release.version), (Rights::VIEW, v));
            assert_eq!(release.name.as_str(), "org.example.sum");
            assert!((50..=256).contains(&program.operations()));
            let block = [b'Q'; 256];
            let final_lf = [&block[..255], b"\nignore this suffix"].concat();
            for input in [
                b"".as_slice(),
                b"hello\n",
                "Café 新しい\n".as_bytes(),
                b"\0\r\xff",
                &block[..255],
                final_lf.as_slice(),
                &block,
            ] {
                let mut expected = None;
                for pref in PREFS {
                    let grants = Cell::new(Rights::VIEW);
                    let mut host = Host::new(&grants);
                    let mut p = program
                        .start(pref, &mut host, &mut data, None, Limits::MAX)
                        .unwrap();
                    assert_eq!(
                        p.route(),
                        if pref == Preference::Direct {
                            Route::Direct
                        } else {
                            Route::Adapted
                        }
                    );
                    assert_eq!(run(&mut p, 11), Ok(INPUT));
                    assert_eq!(p.terminal().stdout(), PROMPT);
                    let mut state = INPUT;
                    for fragment in input.chunks(7) {
                        if state != INPUT {
                            break;
                        }
                        let before = p.costs();
                        assert_eq!(p.pump(1), Ok(INPUT));
                        p.pause().unwrap();
                        assert_eq!(p.pump(4), Ok(Status::Paused));
                        p.resume().unwrap();
                        assert_eq!(before, p.costs());
                        p.input(fragment).unwrap();
                        state = run(&mut p, 7).unwrap();
                    }
                    if state == INPUT {
                        p.eof().unwrap();
                        state = run(&mut p, 1).unwrap();
                    }
                    let large = input.iter().take_while(|&&b| b != b'\n').count() > 255;
                    assert_eq!(state, Status::Exited(if large { 65 } else { 0 }));
                    assert_eq!(p.terminal().stdout(), checksum(input, v));
                    assert_eq!(p.terminal().stderr(), if large { LONG } else { b"" });
                    assert_eq!(*expected.get_or_insert(p.costs()), p.costs());
                    assert_eq!(p.costs().children, 0);
                    assert_eq!(p.pump(8), Ok(state));
                    drop(p);
                    assert_eq!((host.opened.len(), host.closed.len()), (1, 1));
                    assert!(
                        host.writes.is_empty() && host.files.is_empty() && host.notices.is_empty()
                    );
                    assert!(data.iter().all(|&v| v == 0));
                }
            }
            assert_eq!(
                (program.original(), program.sidecar()),
                (source.0.as_slice(), source.1.as_slice())
            );
        }
    }
}

#[test]
fn each_compiled_step_has_matching_register_memory_and_service_effects() {
    for cpu in CPUS {
        for (raw, _) in [data!("sum", cpu), data!("sum2", cpu)] {
            let image = Image::parse(&raw, cpu, Format::Static).unwrap();
            let plan = Plan::<Operation>::compile(&image).unwrap();
            for mode in 0..5 {
                let mut left = vec![0; 160 * 1024];
                let mut right = left.clone();
                let mut a = Space::load(&image, &mut left).unwrap();
                let sp = a.process_stack(&image, "sum").unwrap();
                if mode == 4 {
                    a.put(sp, 8, 0).unwrap();
                }
                let mut b = a.copy_to(&mut right).unwrap();
                let mut x = Registers::new(cpu, image.entry(), sp);
                let mut y = x;
                let (mut fx, mut fy) = (50_000, 50_000);
                let mut calls = 0;
                loop {
                    let pc = x.pc();
                    let actual = plan.original(&mut x, &mut a, &mut fx).unwrap();
                    let lifted = plan.step(&mut y, &mut b, &mut fy).unwrap();
                    assert_eq!(x, y, "{cpu:?} mode {mode}, pc {pc:#x}");
                    assert_eq!(fx, fy);
                    assert_eq!(actual, lifted);
                    assert!(a.same_bytes(&b), "{cpu:?} pc {pc:#x}");
                    let Some((site, [fd, ptr, len, ..])) = actual else {
                        continue;
                    };
                    calls += 1;
                    let value = match site {
                        Operation::Read if mode == 0 => {
                            for mem in [&mut a, &mut b] {
                                mem.write(ptr, b"Hi!\n").unwrap();
                            }
                            4
                        }
                        Operation::Read if mode == 1 => 0,
                        Operation::Read => -9,
                        Operation::Write if mode == 3 && fd == 1 => -22,
                        Operation::Write => len.min(3) as i64,
                        Operation::Exit => break,
                        _ => panic!("unexpected service"),
                    };
                    x.result(value);
                    y.result(value);
                }
                assert!(calls > 1);
            }
        }
    }
}

#[test]
fn sum_cannot_gain_effects_or_retry_after_denial_or_exhaustion() {
    let grants = Cell::new(Rights::VIEW);
    let mut mem = vec![0; 160 * 1024];
    for cpu in CPUS {
        let signed = data!("sum", cpu);
        let other = data!("sum2", cpu);
        let der = bytes(include_str!("leaf.hex"));
        assert!(Program::admit(&signed.0, &other.1, &publisher(&der)).is_err());
        let program = check(cpu, &signed);
        for pref in PREFS {
            let mut host = Host::new(&grants);
            let whole;
            {
                let mut p = program
                    .start(pref, &mut host, &mut mem, None, Limits::MAX)
                    .unwrap();
                p.input(b"limit\n").unwrap();
                assert_eq!(run(&mut p, 7), Ok(Status::Exited(0)));
                whole = p.costs();
            }
            assert!(whole.instructions > 100 && whole.calls >= 4);
            for n in [
                1,
                2,
                3,
                9,
                10,
                whole.instructions / 2,
                whole.instructions - 2,
                whole.instructions - 1,
                whole.instructions,
            ] {
                let mut host = Host::new(&grants);
                let limits = Limits {
                    instructions: n,
                    ..Limits::MAX
                };
                let mut p = program
                    .start(pref, &mut host, &mut mem, None, limits)
                    .unwrap();
                p.input(b"limit\n").unwrap();
                if n < whole.instructions {
                    assert_eq!(run(&mut p, 1), Err(Error::Budget));
                    assert_eq!(p.pump(10), Err(Error::Closed));
                } else {
                    assert_eq!(run(&mut p, 1), Ok(Status::Exited(0)));
                    assert_eq!(p.costs(), whole);
                }
                assert_eq!(p.costs().instructions, n);
                drop(p);
                assert_eq!((host.opened.len(), host.closed.len()), (1, 1));
                assert!(host.writes.is_empty());
            }
            for n in 1..whole.calls {
                let mut host = Host::new(&grants);
                let limits = Limits {
                    calls: n,
                    ..Limits::MAX
                };
                let mut p = program
                    .start(pref, &mut host, &mut mem, None, limits)
                    .unwrap();
                p.input(b"limit\n").unwrap();
                assert_eq!(run(&mut p, 64), Err(Error::Budget));
                assert_eq!(p.costs().calls, n);
                assert_eq!(p.input(b"more"), Err(Error::Closed));
                drop(p);
                assert_eq!((host.opened.len(), host.closed.len()), (1, 1));
            }
            let mut host = Host::new(&grants);
            let mut p = program
                .start(pref, &mut host, &mut mem, None, Limits::MAX)
                .unwrap();
            assert_eq!(run(&mut p, 64), Ok(INPUT));
            grants.set(Rights::NONE);
            assert_eq!(p.input(b"revoked\n"), Err(Error::Revoked));
            assert_eq!(p.pump(1), Err(Error::Closed));
            drop(p);
            grants.set(Rights::VIEW);
            assert!(host.notices.is_empty() && host.files.is_empty() && host.writes.is_empty());
        }
    }
}
