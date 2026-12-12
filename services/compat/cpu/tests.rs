use super::super::{archive::Archive, bytes};
use super::*;
use elf::{Format, Image};
use memory::{HEAP, MAX, STACK_TOP};

const SYMBOL: &str = "Java_org_example_trail_Home_advance";
const CPUS: [Cpu; 2] = [Cpu::X64, Cpu::Arm64];

fn library(archive: &str, cpu: Cpu) -> Vec<u8> {
    let bytes = bytes(archive);
    let pin = super::super::bytes(include_str!("../../../tests/compat/pinned.hex"));
    let mut scratch = [0; 16384];
    let zip = Archive::open(&bytes, &pin.try_into().unwrap(), &mut scratch).unwrap();
    let name = format!("lib/{}/libtrail.so", cpu.abi());
    zip.extract(&name, &mut scratch).unwrap().to_vec()
}

const APK: &str = include_str!("../../../tests/compat/trail.hex");
const CHANGE: &str = include_str!("../../../tests/compat/trail3.hex");

#[test]
fn jni_result_is_computed_from_each_authenticated_program() {
    let mut data = vec![0x3e; 80000];
    for cpu in CPUS {
        for (version, change) in [(APK, 0i32), (CHANGE, 2)] {
            let lib = library(version, cpu);
            let image = Image::parse(&lib, cpu, Format::Library).unwrap();
            for args in [
                [19, 20],
                [-111, 2],
                [0, 0],
                [i32::MAX, 1],
                [i32::MIN, i32::MIN],
                [-4, i32::MIN],
            ] {
                let mut fuel = 64;
                assert_eq!(
                    numeric_leaf(&image, SYMBOL, args, &mut data, &mut fuel),
                    Ok(args[0].wrapping_add(args[1]).wrapping_add(change))
                );
                let cost = if cpu == Cpu::X64 { 3 } else { 2 } + u64::from(change != 0);
                assert_eq!(fuel, 64 - cost);
                assert!(data.iter().all(|&x| x == 0));
                assert_eq!(
                    numeric_leaf(&image, SYMBOL, args, &mut data, &mut (cost - 1)),
                    Err(Error::Budget)
                );
            }
            assert_eq!(
                numeric_leaf(&image, "other", [0, 0], &mut data, &mut 8),
                Err(Error::Unsupported)
            );
            assert_eq!(
                numeric_leaf(&image, SYMBOL, [0, 0], &mut data[..4096], &mut 8),
                Err(Error::Memory)
            );
        }
    }
}

#[test]
fn guard_library_calls_at_the_symbol_and_syscall_boundaries() {
    let mut data = vec![0u8; 80000];
    for cpu in CPUS {
        let lib = library(APK, cpu);
        let (pc, len) = Image::parse(&lib, cpu, Format::Library)
            .unwrap()
            .export(SYMBOL)
            .unwrap();
        let start = (pc - elf::BASE) as usize;
        let mut run = |code: &[u8]| {
            let mut changed = lib.clone();
            assert!(code.len() <= len);
            changed[start..start + code.len()].copy_from_slice(code);
            let image = Image::parse(&changed, cpu, Format::Library).unwrap();
            numeric_leaf(&image, SYMBOL, [19, 20], &mut data, &mut 100)
        };
        if cpu == Cpu::X64 {
            assert_eq!(run(&[0x0f, 0x05]), Err(Error::Denied));
            assert_eq!(run(&[0xeb, 0xfe]), Err(Error::Budget));
            assert_eq!(run(&[0xeb, 0xfd]), Err(Error::Execute));
            assert_eq!(run(&[0x48, 0xb8]), Err(Error::Execute));
            assert_eq!(run(&[0x0f, 0x0b]), Err(Error::Instruction));
        } else {
            assert_eq!(run(&0xd4000001u32.to_le_bytes()), Err(Error::Denied));
            assert_eq!(run(&0x14000000u32.to_le_bytes()), Err(Error::Budget));
            assert_eq!(run(&0x17ffffffu32.to_le_bytes()), Err(Error::Execute));
            assert_eq!(run(&0x00000000u32.to_le_bytes()), Err(Error::Instruction));
        }
        assert!(data.iter().all(|&v| v == 0));
    }
}

#[test]
fn private_process_memory_and_nonexecutable_data() {
    let mut data = vec![42; MAX];
    let mut other = data.clone();
    for cpu in CPUS {
        let lib = library(APK, cpu);
        let image = Image::parse(&lib, cpu, Format::Library).unwrap();
        let mut m = Space::load(&image, &mut data).unwrap();
        let (at, _) = image.export(SYMBOL).unwrap();
        assert_eq!(m.get(at, 4), m.fetch(at, 4));
        assert_eq!(m.put(at, 1, 0), Err(Error::Address));
        assert_eq!(m.fetch(STACK_TOP - 8, 8), Err(Error::Address));
        for address in [0, 1, HEAP, STACK_TOP - 7, STACK_TOP, u64::MAX - 3] {
            assert_eq!(m.get(address, 8), Err(Error::Address));
            assert_eq!(m.put(address, 8, 0), Err(Error::Address));
        }
        assert_eq!(m.program_break(HEAP + 4096), HEAP + 4096);
        assert_eq!(m.program_break(HEAP + 65537), HEAP + 4096);
        assert_eq!(m.fetch(HEAP, 4), Err(Error::Address));
        m.put(HEAP, 4, 0xf0ff).unwrap();
        m.put(STACK_TOP - 8, 8, 777).unwrap();
        {
            let mut n = m.copy_to(&mut other).unwrap();
            n.put(STACK_TOP - 8, 8, 999).unwrap();
            assert_eq!(n.get(HEAP, 4), Ok(0xf0ff));
            assert_eq!(n.program_break(HEAP), HEAP);
            assert_eq!(n.get(HEAP, 1), Err(Error::Address));
            n.program_break(HEAP + 4);
            assert_eq!(n.get(HEAP, 4), Ok(0));
        }
        assert!(other.iter().all(|&x| x == 0));
        assert_eq!(m.get(STACK_TOP - 8, 8), Ok(777));
        assert_eq!(m.get(HEAP, 4), Ok(0xf0ff));
    }
}

#[test]
fn decoder_input_space_is_total_and_every_attempt_charges_fuel() {
    let mut data = vec![0; 80000];
    let mut seed = 83u64;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    for cpu in CPUS {
        let lib = library(APK, cpu);
        let image = Image::parse(&lib, cpu, Format::Library).unwrap();
        let mut m = Space::load(&image, &mut data).unwrap();
        for i in 0..65536 {
            let mut pattern = [0; 16];
            for c in pattern.chunks_mut(8) {
                c.copy_from_slice(&next().to_le_bytes());
            }
            if cpu == Cpu::X64 {
                pattern[..2].copy_from_slice(&(i as u16).to_le_bytes());
            }
            m.test_prefix(&pattern);
            let mut r = Registers::new(cpu, elf::BASE, STACK_TOP - 16);
            for g in &mut r.g[..15] {
                *g = next();
            }
            let mut fuel = 1;
            let _ = r.step(&mut m, &mut fuel);
            assert_eq!(fuel, 0);
            assert_eq!(r.step(&mut m, &mut fuel), Err(Error::Budget));
        }
    }
}
