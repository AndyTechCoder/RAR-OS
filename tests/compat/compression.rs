use super::{
    bytes,
    inflate::{crc, decode},
};

fn check(input: &[u8], clear: &[u8]) {
    let mut out = vec![0; clear.len() + 2];
    out[0] = 0x55;
    out[clear.len() + 1] = 0xab;
    decode(input, &mut out[1..=clear.len()]).unwrap();
    assert_eq!(&out[1..=clear.len()], clear);
    assert_eq!((out[0], out[clear.len() + 1]), (0x55, 0xab));
    for e in 0..input.len() {
        assert!(decode(&input[..e], &mut out[1..=clear.len()]).is_err());
    }
    assert!(decode(&[input, &[0]].concat(), &mut out[1..=clear.len()]).is_err());
    if !clear.is_empty() {
        assert!(decode(input, &mut out[..clear.len() - 1]).is_err());
    }
    assert!(decode(input, &mut out).is_err());
}

#[test]
fn stored_fixed_and_dynamic_vectors() {
    assert_eq!(crc(b"123456789"), 0xcbf43926);
    check(&[1, 3, 0, 252, 255, 65, 66, 67], b"ABC");
    check(&[0, 1, 0, 254, 255, 65, 1, 2, 0, 253, 255, 66, 67], b"ABC");
    // Synthetic zlib raw streams, Python 3.11. No zlib in the target.
    let input = bytes("f348cdc9c95754f018a546a9a1460100");
    let expected = b"Hello! ".repeat(100);
    assert_eq!(crc(&expected), 0xbee94591);
    check(&input, &expected);
    let input = bytes(concat!(
        "6dd14b4a44411044d1b9abe82554e4af5eb98ede80a883069d88fb47044952b8b3e0ce82",
        "73ff7a797cdcd65acfb7efc7dbfbefbabd7e3eddffb23a6b66eb6c337b679f393ac7ccd93967aece35f3eebc67",
        "be3a5f339fce6764f54bcd97ea979a2fd52f355faa5f6abe54bfd47ca97ea9f952fd52f3a53632e842061d64",
        "b0850c26643043067364b040064b64b04206dbc8601732d841065fc8e0420637647047060f64f044062f64f08d",
        "0c7e21831f6488850c216408438670648840864864884286d8c8101732c441865cc890428634644847860c64",
        "c844862c64c88d0c7921431e64a8850c25642843867264a840864a64a84286dac8501732d44186bd9061eb3fc30f"
    ));
    let expected = (0..72)
        .map(|i| format!("Trail {i:03}: tide {:03} cm\n", i % 17))
        .collect::<String>();
    assert_eq!(crc(expected.as_bytes()), 0x47123bdd);
    check(&input, expected.as_bytes());
    for i in 0..input.len() {
        let mut edit = input.clone();
        edit[i] ^= 0x88;
        let _ = decode(&edit, &mut [0; 1656]);
    }
}
#[test]
fn reserved_and_length_mismatch() {
    assert!(decode(&[7], &mut []).is_err());
    assert!(decode(&[1, 1, 0, 255, 255, 0], &mut [0; 1]).is_err());
    assert!(decode(&[3, 2, 0], &mut [0; 3]).is_err());
    assert!(decode(&[0, 0, 0, 255, 255].repeat(16385), &mut []).is_err());
    decode(&[3, 0], &mut []).unwrap();
}

#[test]
fn empty_blocks_share_one_budget_across_entries() {
    use super::{Error, inflate::decode_bounded};
    let mut remaining = 3;
    let pair = [0, 0, 0, 255, 255, 1, 0, 0, 255, 255];
    assert_eq!(decode_bounded(&pair, &mut [], &mut remaining), Ok(()));
    assert_eq!(remaining, 1);
    assert_eq!(
        decode_bounded(&pair, &mut [], &mut remaining),
        Err(Error::Budget)
    );
    assert_eq!(remaining, 0);
}
