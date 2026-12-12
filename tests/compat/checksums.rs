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
                .into_iter().enumerate()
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
                let expected = [1, arg, 0, 0, 6, 4096, 9, entry, 31, arg, 3, phdr, 4, 56, 5, 5, 0, 0];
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
        let sh = u64_at(&raw, 40) as usize;
        let invalid = |pos: usize, value: &[u8]| {
            let mut bad = raw.clone();
            bad[pos..pos + value.len()].copy_from_slice(value);
            assert!(Image::parse(&bad, isa, Format::Static).is_err(),
                    "accepted at {pos} value {value:?}");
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
