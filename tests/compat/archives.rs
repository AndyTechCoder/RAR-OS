use super::super::bytes;
use super::*;
fn pin() -> Digest {
    bytes(include_str!("pinned.hex")).try_into().unwrap()
}

#[test]
fn detached_linux_statement_has_no_implicit_exec_permission() {
    let cert = bytes(include_str!("leaf.hex"));
    let publisher = Publisher::open(&cert, &pin()).unwrap();
    let mut record = bytes(include_str!("detached.hex"));
    let mut input = [0; 64];
    input[18] = 62;
    let claim = Statement::verify(&input, &record, &publisher).unwrap();
    assert_eq!(claim.name(), "test.demo");
    assert_eq!(claim.generation(), 3);
    assert_eq!(claim.signer(), pin());
    assert_eq!(claim.rights().bits(), 3);
    for i in 0..record.len() {
        record[i] ^= 1;
        assert!(Statement::verify(&input, &record, &publisher).is_err());
        record[i] ^= 1;
    }
    input[1] = 1;
    assert!(matches!(
        Statement::verify(&input, &record, &publisher),
        Err(Error::Integrity)
    ));
}

#[test]
fn signed_archive_and_digest_boundaries() {
    let raw = bytes(include_str!("archive.hex"));
    let archive = Archive::open(&raw, &pin(), &mut [0; 640]).unwrap();
    assert_eq!(
        archive.paths().collect::<Vec<_>>(),
        ["first.txt", "assets/second.txt"]
    );
    assert_eq!(archive.source(), raw);
    assert_eq!(archive.publisher(), pin());
    let mut scratch = [0; 640];
    assert_eq!(
        archive.extract("first.txt", &mut scratch).unwrap(),
        b"Weather from the point\n"
    );
    assert_eq!(
        archive.extract("assets/second.txt", &mut scratch).unwrap(),
        b"Harbor tide data \n".repeat(33)
    );
    assert!(
        archive
            .extract("assets/second.txt", &mut scratch[..593])
            .is_err()
    );
    assert!(archive.extract("FIRST.txt", &mut scratch).is_err());
    assert!(Archive::open(&raw, &[0; 32], &mut scratch).is_err());
    assert!(Archive::open(&bytes(include_str!("escape.hex")), &pin(), &mut scratch).is_err());
    assert!(Archive::open(&bytes(include_str!("alias.hex")), &pin(), &mut scratch).is_err());
    let cross = measure(&vec![0; 1048583], &[45; 240], &[0; 22]).unwrap();
    assert_eq!(cross.to_vec(), bytes(include_str!("cross.hex")));
}

#[test]
fn all_single_byte_mutations_and_truncations_are_refused() {
    let mut raw = bytes(include_str!("archive.hex"));
    let pin = pin();
    let mut out = [0; 640];
    for i in 0..raw.len() {
        assert!(Archive::open(&raw[..i], &pin, &mut out).is_err());
        raw[i] ^= 0x80;
        assert!(Archive::open(&raw, &pin, &mut out).is_err(), "byte {i}");
        raw[i] ^= 0x80;
    }
    raw.extend([0; 8]);
    assert!(Archive::open(&raw, &pin, &mut out).is_err());
}

#[test]
fn local_metadata_bounds_overlap_type_and_crc_checked_after_authentication() {
    // Isolate the directory parser from authentication to exercise bad
    // structures even though the original signed bytes would catch a change.
    let raw = bytes(include_str!("archive.hex"));
    let end = raw.len() - 22;
    let start = index(&raw, end + 16).unwrap();
    let p = start - u64le(&raw, start - 24).unwrap() as usize - 8;
    let parse = |data: &[u8]| {
        Archive::directory(data, &data[..p], &data[start..end], pin(), 2, &mut [0; 640]).is_ok()
    };
    assert!(parse(&raw));
    for i in [
        0,
        4,
        6,
        8,
        14,
        18,
        22,
        26,
        28,
        30,
        40,
        p - 2,
        start,
        start + 8,
        start + 10,
        start + 16,
        start + 20,
        start + 24,
        start + 28,
        start + 30,
        start + 32,
        start + 34,
        start + 42,
        start + 46,
        end - 1,
    ] {
        let mut bad = raw.clone();
        bad[i] ^= 1;
        assert!(!parse(&bad), "{i}");
    }
    let mut bad = raw.clone();
    bad[start + 41] = 0xa1;
    assert!(!parse(&bad));
    let mut overlap = raw.clone();
    overlap[start + 55 + 42..start + 55 + 46].fill(0);
    assert!(!parse(&overlap));
}
