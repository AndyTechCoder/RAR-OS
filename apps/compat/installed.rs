//! Fixed lab store, private to the service image. Public synthetic signed
//! packages are preserved byte for byte. No publisher secrets are present.
#![forbid(unsafe_code)]
use super::contract::{
    Cpu, Digest, Error, Result,
    protocol::{Item, Start},
};
pub const SOURCE: usize = 16384;
pub const SIDE: usize = 1024;
fn nibble(n: u8) -> Result<u8> {
    match n {
        b'0'..=b'9' => Ok(n - b'0'),
        b'a'..=b'f' => Ok(n - b'a' + 10),
        _ => Err(Error::Format),
    }
}
fn read<'a>(src: &str, out: &'a mut [u8]) -> Result<&'a mut [u8]> {
    let raw = src.strip_suffix('\n').ok_or(Error::Format)?.as_bytes();
    if raw.is_empty() || raw.len() % 2 != 0 {
        return Err(Error::Format);
    }
    let dst = out.get_mut(..raw.len() / 2).ok_or(Error::Bounds)?;
    for (byte, pair) in dst.iter_mut().zip(raw.chunks_exact(2)) {
        *byte = (nibble(pair[0])? << 4) | nibble(pair[1])?;
    }
    Ok(dst)
}
macro_rules! artifact {
    ($base:literal) => {
        include_str!(concat!("../../tests/compat/", $base, ".hex"))
    };
}
macro_rules! application {
    ($base:literal,$cpu:expr) => {
        match $cpu {
            Cpu::X64 => (
                include_str!(concat!("../../tests/compat/", $base, "x.hex")),
                Some(include_str!(concat!(
                    "../../tests/compat/",
                    $base,
                    "x_sig.hex"
                ))),
            ),
            Cpu::Arm64 => (
                include_str!(concat!("../../tests/compat/", $base, "a.hex")),
                Some(include_str!(concat!(
                    "../../tests/compat/",
                    $base,
                    "a_sig.hex"
                ))),
            ),
        }
    };
}
pub fn pin() -> Result<Digest> {
    let mut pin = [0; 32];
    if read(artifact!("pinned"), &mut pin)?.len() != 32 {
        return Err(Error::Format);
    }
    Ok(pin)
}
pub fn leaf(out: &mut [u8; SIDE]) -> Result<&[u8]> {
    Ok(read(artifact!("leaf"), out)?)
}
pub struct Record<'a> {
    pub original: &'a [u8],
    pub signature: Option<&'a [u8]>,
}
pub fn fetch<'a>(
    s: Start,
    input: &'a mut [u8; SOURCE],
    side: &'a mut [u8; SIDE],
) -> Result<Record<'a>> {
    let (raw, metadata) = match s.item {
        Item::Trail => (artifact!("trail"), None),
        Item::Update => (artifact!("trail2"), None),
        Item::Pages => (artifact!("pages"), None),
        Item::Card => (artifact!("pocket"), None),
        Item::CardSend => (artifact!("pocket2"), None),
        Item::Lookout => (artifact!("lookout"), None),
        Item::Waypoints => (artifact!("waypoints"), None),
        Item::WayUpdate => (artifact!("waypoints2"), None),
        Item::WayProgress => (artifact!("waypoints3"), None),
        Item::Postcard => (artifact!("postcard"), None),
        Item::PostPreview => (artifact!("postcard2"), None),
        Item::Divide => (artifact!("divide"), None),
        Item::Journal => application!("journal", s.cpu),
        Item::Packing => application!("pack", s.cpu),
        Item::PackingUpdate => application!("pack2", s.cpu),
        Item::Sum => application!("sum", s.cpu),
        Item::SumUpdate => application!("sum2", s.cpu),
        Item::Family => application!("family", s.cpu),
        Item::Coast => application!("coast", s.cpu),
        Item::Spin => application!("spin", s.cpu),
        Item::Fault => application!("fault", s.cpu),
        Item::Denied => (artifact!("journalx"), Some(artifact!("badrights"))),
        Item::Corrupt => application!("journal", s.cpu),
        Item::Unsupported => (artifact!("badsig"), None),
    };
    let original = read(raw, input)?;
    let signature = metadata.map(|bytes| read(bytes, side)).transpose()?;
    // Damage only the private copy of the detached signature in the
    // designated negative case. The signed program stays immutable.
    if s.item == Item::Corrupt {
        let sig = signature.ok_or(Error::State)?;
        *sig.last_mut().ok_or(Error::State)? ^= 1;
        return Ok(Record {
            original,
            signature: Some(sig),
        });
    }
    Ok(Record {
        original,
        signature: signature.map(|s| &*s),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_oversize_before_copying() {
        let mut out = [4; 2];
        assert!(matches!(read("112233\n", &mut out), Err(Error::Bounds)));
        assert_eq!(out, [4; 2]);
        for bad in ["\n", "1\n", "1F\n", "ff", "zz\n"] {
            assert!(read(bad, &mut out).is_err());
        }
    }
}
