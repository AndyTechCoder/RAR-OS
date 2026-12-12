//! Single-instruction and call-boundary tests. All fragments stay inside
//! private test-owned memory and are used only in the RAR software CPU.
use super::super::linux::abi::Operation;
use super::*;
use lower::Plan;
use memory::{STACK_BYTES, STACK_TOP};

fn with_program<R>(
    cpu: Cpu,
    x64: &[u8],
    a64: &[u32],
    test: impl FnOnce(&elf::Image<'_>) -> R,
) -> R {
    let (hex, code) = match cpu {
        Cpu::X64 => (include_str!("../../../tests/compat/sumx.hex"), x64.to_vec()),
        Cpu::Arm64 => (
            include_str!("../../../tests/compat/suma.hex"),
            a64.iter().flat_map(|w| w.to_le_bytes()).collect(),
        ),
    };
    let mut raw = super::super::bytes(hex);
    let text = 64 + 2 * 56;
    let n = code.len();
    raw[text + 32..text + 40].copy_from_slice(&(n as u64).to_le_bytes());
    raw[4096..4096 + n].copy_from_slice(&code);
    let image = elf::Image::parse(&raw, cpu, elf::Format::Static).unwrap();
    test(&image)
}

const CPUS: [Cpu; 2] = [Cpu::X64, Cpu::Arm64];
const X: &[u8] = &[0xe8, 7, 0, 0, 0, 0xb8, 60, 0, 0, 0, 15, 5, 0xc3];
const A: &[u32] = &[0x94000003, 0x52800ba8, 0xd4000001, 0xd65f03c0];

#[test]
fn paired_return_requires_exact_continuation_stack_depth_and_alignment() {
    for cpu in CPUS {
        with_program(cpu, X, A, |image| {
            let plan = Plan::<Operation>::compile(image).unwrap();
            for direct in [true, false] {
                for case in 0..7 {
                    let mut buf = vec![0; 160 * 1024];
                    let mut space = Space::load(image, &mut buf).unwrap();
                    let sp = match case {
                        1 => STACK_TOP - 8,
                        2 if cpu == Cpu::X64 => STACK_TOP - STACK_BYTES as u64 + 128,
                        2 => STACK_TOP - STACK_BYTES as u64 - 16,
                        _ => STACK_TOP - 256,
                    };
                    let mut r = Registers::new(cpu, image.entry(), sp);
                    let mut fuel = 8;
                    let step = |r: &mut Registers, m: &mut Space<'_>, f: &mut u64| {
                        if direct {
                            plan.original(r, m, f)
                        } else {
                            plan.step(r, m, f)
                        }
                    };
                    if case == 3 {
                        r.pc += 12;
                        assert_eq!(step(&mut r, &mut space, &mut fuel), Err(Error::Execute));
                        assert_eq!(fuel, 7);
                        continue;
                    }
                    let result = step(&mut r, &mut space, &mut fuel);
                    assert_eq!(fuel, 7);
                    if case == 1 || case == 2 {
                        assert_eq!(result, Err(Error::Address));
                        continue;
                    }
                    assert_eq!(result, Ok(None));
                    assert_eq!(r.pc, image.entry() + 12);
                    let continuation = image.entry() + if cpu == Cpu::Arm64 { 4 } else { 5 };
                    let altered = if case == 4 {
                        image.entry()
                    } else {
                        continuation
                    };
                    if cpu == Cpu::Arm64 {
                        assert_eq!(r.g[30], continuation);
                        r.g[30] = altered;
                        if case == 5 {
                            r.g[31] -= 16;
                        }
                    } else {
                        assert_eq!(space.get(sp - 8, 8), Ok(continuation));
                        space.put(sp - 8, 8, altered).unwrap();
                        if case == 5 {
                            r.g[4] -= 16;
                            space.put(sp - 24, 8, continuation).unwrap();
                        }
                    }
                    let back = step(&mut r, &mut space, &mut fuel);
                    assert_eq!(fuel, 6);
                    if matches!(case, 4 | 5) {
                        assert_eq!(back, Err(Error::Execute));
                        continue;
                    }
                    assert_eq!(back, Ok(None));
                    assert_eq!(r.pc, continuation);
                    assert_eq!(r.depth, 0);
                    assert_eq!(r.g[if cpu == Cpu::Arm64 { 31 } else { 4 }], sp);
                    if case == 6 {
                        fuel = 1;
                        assert_eq!(step(&mut r, &mut space, &mut fuel), Err(Error::Budget));
                        assert_eq!(fuel, 0);
                    } else {
                        assert_eq!(
                            step(&mut r, &mut space, &mut fuel).unwrap().unwrap().0,
                            Operation::Exit
                        );
                        assert_eq!(fuel, 4);
                    }
                }
            }
        });
    }
}

#[test]
fn static_graph_checks_both_call_edges_and_refuses_indirect_or_truncated_forms() {
    // A selector wider than the ABI field must never alias a low ID.
    for cpu in CPUS {
        with_program(
            cpu,
            &[0x48, 0xb8, 60, 0, 0, 0, 1, 0, 0, 0, 15, 5],
            &[0xd2c00028, A[2], A[1], A[2]],
            |image| assert!(Plan::<Operation>::compile(image).is_err()),
        );
    }
    let mut bad = X.to_vec();
    bad[1] = 8;
    for (x, a) in [
        (bad.as_slice(), &[0x94000004, A[1], A[2], A[3]][..]),
        (
            &[0xe8, 1, 0, 0, 0, 0x0f, 0xc3],
            &[0x94000002, 0xd4000001, A[3]],
        ),
        (&[0xff, 0xd0, 0xc3], &[0xd63f0000, 0xd65f03c0]),
        (&[0x0f, 5], &[0xd4000001]),
        (&[0xc1, 0xe9], &[0x53200000]),
        (&[0x66, 0x0f, 0x6f, 0xc0, 0xc3], &[0x4e201c00, 0xd65f03c0]),
        (
            &[0xe8, 0xff, 0xff, 0xff, 0xff, 0xc3],
            &[0x94000002, A[1], A[2]],
        ),
    ] {
        for isa in CPUS {
            with_program(isa, x, a, |image| {
                assert!(Plan::<Operation>::compile(image).is_err())
            });
        }
    }
}

#[test]
fn call_stack_is_bounded_independently_from_instruction_fuel() {
    let mut recur = X[..12].to_vec();
    recur.extend([0x53, 0xe8, 0xfa, 0xff, 0xff, 0xff, 0x5b, 0xc3]);
    for cpu in CPUS {
        with_program(cpu, &recur, &[0x94000000, A[1], A[2]], |image| {
            let plan = Plan::<Operation>::compile(image).unwrap();
            for direct in [true, false] {
                let mut buf = vec![0; 160 * 1024];
                let mut m = Space::load(image, &mut buf).unwrap();
                let mut r = Registers::new(cpu, image.entry(), STACK_TOP - 256);
                let mut fuel = 100;
                loop {
                    let res = if direct {
                        plan.original(&mut r, &mut m, &mut fuel)
                    } else {
                        plan.step(&mut r, &mut m, &mut fuel)
                    };
                    if res == Err(Error::Budget) {
                        break;
                    }
                    assert_eq!(res, Ok(None));
                }
                assert_eq!(r.depth, 16);
                assert_eq!(fuel, if cpu == Cpu::Arm64 { 83 } else { 67 });
            }
        });
    }
}

fn compare(cpu: Cpu, mut x: Vec<u8>, mut a: Vec<u32>) {
    x.extend(&X[5..12]);
    a.extend(&A[1..3]);
    with_program(cpu, &x, &a, |image| {
        let plan = Plan::<Operation>::compile(image).unwrap();
        let (mut left, mut right) = (vec![0; 160 * 1024], vec![0; 160 * 1024]);
        let mut l = Space::load(image, &mut left).unwrap();
        let sp = STACK_TOP - 512;
        for i in 0..64 {
            l.put(sp + 8 * i, 8, i.wrapping_mul(0x8eee1000baba1234))
                .unwrap();
        }
        let mut r = l.copy_to(&mut right).unwrap();
        for (i, v) in [
            0,
            1,
            7,
            8,
            15,
            16,
            31,
            32,
            63,
            64,
            65,
            127,
            128,
            255,
            256,
            0x80000000,
            0x7fffffff,
            0x8000000000000000,
            u64::MAX - 1,
            u64::MAX,
        ]
        .into_iter()
        .enumerate()
        {
            let mut raw = Registers::new(cpu, image.entry(), sp);
            raw.g[0] = v;
            raw.g[1] = v;
            raw.g[2] = !v;
            raw.g[3] = sp;
            raw.g[6] = v.rotate_left(25);
            raw.g[7] = v & 127;
            raw.flags = Flags {
                n: i & 1 != 0,
                z: i & 2 != 0,
                c: i & 4 != 0,
                v: i & 8 != 0,
                p: i & 1 == 0,
                aux: true,
            };
            let mut translated = raw;
            let (mut f, mut g) = (3, 3);
            let direct = plan.original(&mut raw, &mut l, &mut f);
            let adapted = plan.step(&mut translated, &mut r, &mut g);
            assert_eq!(direct, Ok(None));
            assert_eq!(direct, adapted);
            assert_eq!((raw, f), (translated, g), "x={x:02x?} arm={a:08x?}, i={i}");
            assert!(l.same_bytes(&r));
        }
    });
}

#[test]
fn integer_widths_carries_shifts_and_selectors_match_across_backends() {
    let samples: &[&[u8]] = &[
        &[0x48, 0xc1, 0xe8, 64],
        &[0xc1, 0xe0, 32],
        &[0xd3, 0xe8],
        &[0x48, 0xd3, 0xe0],
        &[0x48, 0xd3, 0xf8],
        &[0xc1, 0xf8, 1],
        &[0xc1, 0xe8, 31],
        &[0x48, 0xd1, 0xe0],
        &[0x48, 0x83, 0xe8, 255],
        &[0x83, 0xf8, 255],
        &[0x08, 0xc8],
        &[0x20, 0xd0],
        &[0x48, 0x39, 0xd0],
        &[0x48, 0x01, 0xd0],
        &[0x48, 0x29, 0xd0],
        &[0x30, 0xd0],
        &[0x84, 0xd0],
        &[0xfe, 0xc8],
        &[0x48, 0xff, 0xc0],
        &[0xf6, 0xd8],
        &[0x6b, 0xc0, 0x80],
        &[0x48, 0x69, 0xc0, 0xff, 0xff, 0xff, 0x7f],
        &[0x44, 0x0f, 0xb6, 0xc0],
        &[0x48, 0x8d, 0x44, 0x8b, 0xf0],
        &[0x88, 0x04, 0x3b],
        &[0x48, 0x8b, 0x04, 0x7b],
        &[0x48, 0xc7, 0x03, 255, 255, 255, 255],
    ];
    for &x in samples {
        compare(Cpu::X64, x.to_vec(), vec![]);
    }
    for tag in 0..16 {
        compare(Cpu::X64, vec![0x0f, 0x90 | tag, 0xc0], vec![]);
        for w in [
            0x1a820020, 0x9a820420, 0x5a820020, 0xda820420, 0xfa420824, 0x3a42002a,
        ] {
            compare(Cpu::Arm64, vec![], vec![w | (u32::from(tag) << 12)]);
        }
    }
    for w in [
        0x2a1f03e0, 0x910003e1, 0x3100041f, 0xeb02003f, 0xd37cf020, 0x13017c20, 0x52001c20,
        0xd2400c20, 0x4a020020, 0x9b027c21, 0x1b028021, 0x38676860, 0x38276860, 0x38401460,
        0x38404c60, 0xa94007e0, 0x290007e0, 0xf94003e0, 0x92401c20, 0x9100041f, 0x10000020,
        0xf0000000, 0xd503201f,
    ] {
        compare(Cpu::Arm64, vec![], vec![w]);
    }
}

#[test]
fn signed_unsigned_and_zero_conditions_have_fixed_expected_values() {
    // N,Z,C,V. Subtraction sets C for borrow on AMD64 and for no borrow
    // on Arm. Values are expected constants independent of either backend.
    for (x, y, n, sub, answer, x86, arm) in [
        (0, 1, 1, true, 255, 0b1010, 0b1000),
        (0x8000_0000, 1, 4, true, 0x7fff_ffff, 0b0001, 0b0011),
        (0x80, 0xff, 1, true, 0x81, 0b1010, 0b1000),
        (9, 9, 4, true, 0, 0b0100, 0b0110),
        (u64::MAX, 1, 8, false, 0, 0b0110, 0b0110),
        (0x7f, 1, 1, false, 128, 0b1001, 0b1001),
        (0x8000_0000, 0x8000_0000, 4, false, 0, 0b0111, 0b0111),
    ] {
        for (is_arm, expected) in [(true, arm), (false, x86)] {
            let mut f = Flags::default();
            assert_eq!(f.arithmetic(x, y, n, sub, is_arm), answer);
            let actual = u8::from(f.n) * 8 + u8::from(f.z) * 4 + u8::from(f.c) * 2 + u8::from(f.v);
            assert_eq!(actual, expected);
        }
    }
}

#[test]
fn shifts_do_not_leak_the_high_half_or_shift_by_the_width() {
    for (op, count, expected) in [
        (0xe8, 0, 0x8000_0001),
        (0xe8, 32, 0x8000_0001),
        (0xe8, 1, 0x4000_0000),
        (0xe8, 31, 1),
        (0xf8, 31, 0xffff_ffff),
        (0xe0, 33, 2),
    ] {
        let mut code = vec![0xc1, op, count];
        code.extend(&X[5..12]);
        with_program(Cpu::X64, &code, &[], |image| {
            let plan = Plan::<Operation>::compile(image).unwrap();
            let mut buf = vec![0; 160 * 1024];
            let mut m = Space::load(image, &mut buf).unwrap();
            for direct in [true, false] {
                let mut r = Registers::new(Cpu::X64, image.entry(), STACK_TOP);
                r.g[0] = 0x1234_5678_8000_0001;
                r.flags.v = true;
                let mut fuel = 1;
                if direct {
                    plan.original(&mut r, &mut m, &mut fuel).unwrap();
                } else {
                    plan.step(&mut r, &mut m, &mut fuel).unwrap();
                }
                assert_eq!(r.g[0], expected);
                assert_eq!(fuel, 0);
                if count & 31 == 0 {
                    assert!(!r.flags.c && r.flags.v);
                } else if count & 31 == 1 {
                    assert!(r.flags.c && r.flags.v);
                }
            }
        });
    }
}
