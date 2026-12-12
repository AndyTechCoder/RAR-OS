//! Synthetic public DER and RSA vectors generated independently with integer
//! arithmetic. Files use hex to keep guest application fixtures inspectable.
use super::{Error, bytes, digest, signature::Publisher};

#[test]
fn pinned_self_signature_and_detached_input() {
    let certificate = bytes(include_str!("leaf.hex"));
    let signature = bytes(include_str!("signature.hex"));
    let public = bytes(include_str!("spki.hex"));
    let pin: [u8; 32] = bytes(include_str!("pinned.hex")).try_into().unwrap();
    let key = Publisher::open(&certificate, &pin).unwrap();
    assert_eq!(key.identity(), pin);
    assert_eq!(key.public_key(), public);
    key.verify(&[b"RAR test ", b"assertion v0"], &signature)
        .unwrap();
    for message in [
        b"" as &[u8],
        b"RAR test assertion v0\0",
        b"RAR test assertion v1",
    ] {
        assert_eq!(key.verify(&[message], &signature), Err(Error::Signature));
    }
    for raw in [
        &[0u8; 256] as &[u8],
        &[255; 256],
        &[0; 255],
        &signature[1..],
        &[],
    ] {
        assert_eq!(
            key.verify(&[b"RAR test assertion v0"], raw),
            Err(Error::Signature)
        );
    }
    for i in 0..signature.len() {
        let mut raw = signature.clone();
        raw[i] ^= 1;
        assert_eq!(
            key.verify(&[b"RAR test assertion v0"], &raw),
            Err(Error::Signature)
        );
    }
}

#[test]
fn certificate_framing_identity_and_signature() {
    let mut data = bytes(include_str!("leaf.hex"));
    let pin = digest(&[&data]);
    for end in 0..data.len() {
        let candidate = &data[..end];
        assert!(Publisher::open(candidate, &digest(&[candidate])).is_err());
    }
    for i in 0..data.len() {
        data[i] ^= 1;
        assert!(Publisher::open(&data, &pin).is_err());
        data[i] ^= 1;
    }
    for i in (0..data.len()).step_by(9) {
        data[i] ^= 1;
        assert!(Publisher::open(&data, &digest(&[&data])).is_err());
        data[i] ^= 1;
    }
    data.push(0);
    assert!(Publisher::open(&data, &digest(&[&data])).is_err());
}
