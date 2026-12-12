//! Strict static ELF64 mapping plan. No addresses from the file are dereferenced.
//! System V gABI program headers, little-endian 64-bit targets only.
#![forbid(unsafe_code)]

pub const PAGE: u64 = 4096;
pub const BASE: u64 = 0x400000;
pub const LIMIT: u64 = BASE + 2 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error { Header, Machine, Unsupported, Bounds, Overlap, Permission, Entry }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Segment {
    pub offset: usize,
    pub size: usize,
    pub start: u64,
    pub end: u64,
    pub write: bool,
    pub execute: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Image {
    pub entry: u64,
    segments: [Segment; 8],
    count: usize,
}

impl Image {
    pub fn segments(&self) -> &[Segment] { &self.segments[..self.count] }

    pub fn executable(&self, pc: u64) -> bool {
        self.segments().iter().any(|s| s.execute && pc.checked_sub(s.start).is_some_and(|offset|offset<s.size as u64))
    }
}

fn word<const N: usize>(data: &[u8], at: usize) -> [u8;N] {
    // All callers have already checked a complete, fixed-size header.
    data[at..at+N].try_into().unwrap()
}

pub fn parse(bytes: &[u8], machine: u16) -> Result<Image, Error> {
    let h = bytes.get(..64).ok_or(Error::Header)?;
    if h[..7] != *b"\x7fELF\x02\x01\x01" || !matches!(h[7], 0 | 3) ||
        h[8..16] != [0;8] || u16::from_le_bytes(word(h,16)) != 2 ||
        u32::from_le_bytes(word(h,20)) != 1 || u32::from_le_bytes(word(h,48)) != 0 ||
        u16::from_le_bytes(word(h,52)) != 64 || u16::from_le_bytes(word(h,54)) != 56 {
        return Err(Error::Header);
    }
    if !matches!(machine, 62 | 183) || u16::from_le_bytes(word(h,18)) != machine {
        return Err(Error::Machine);
    }
    let entry = u64::from_le_bytes(word(h,24));
    let offset = usize::try_from(u64::from_le_bytes(word(h,32))).map_err(|_|Error::Bounds)?;
    let count = usize::from(u16::from_le_bytes(word(h,56)));
    if !(1..=8).contains(&count) || offset < 64 || offset % 8 != 0 || bytes.len() > 2*1024*1024 {
        return Err(Error::Bounds);
    }
    let headers = bytes.get(offset..).and_then(|b|b.get(..56*count)).ok_or(Error::Bounds)?;
    let mut image = Image { entry, ..Image::default() };
    let mut valid = false;
    for ph in headers.chunks_exact(56) {
        let flags = u32::from_le_bytes(word(ph,4));
        match u32::from_le_bytes(word(ph,0)) {
            0 | 4 | 6 => continue, // NULL, NOTE, PHDR have no effect on mappings
            0x6474e551 if flags == 6 => continue, // GNU non-executable stack
            1 => (),
            _ => return Err(Error::Unsupported),
        }
        let base = u64::from_le_bytes(word(ph,16));
        let file = u64::from_le_bytes(word(ph,8));
        let size = u64::from_le_bytes(word(ph,32));
        let mem = u64::from_le_bytes(word(ph,40));
        let align = u64::from_le_bytes(word(ph,48));
        if !matches!(flags,4..=6) { return Err(Error::Permission); }
        if mem == 0 || size > mem || !align.is_power_of_two() ||
            base % PAGE != 0 || file % PAGE != 0 || base % align != file % align ||
            base < BASE || base.checked_add(mem).is_none_or(|end|end>LIMIT) ||
            file.checked_add(size).is_none_or(|end|end>bytes.len() as u64) {
            return Err(Error::Bounds);
        }
        if flags==5 && (size==0 || mem.div_ceil(PAGE)!=size.div_ceil(PAGE)) {
            return Err(Error::Permission);
        }
        let end = base + mem.div_ceil(PAGE) * PAGE;
        if image.segments().iter().any(|s| base < s.end && s.start < end) {
            return Err(Error::Overlap);
        }
        let segment = Segment { offset:file as usize, size:size as usize, start:base, end,
                                write:flags==6, execute:flags==5 };
        valid |= segment.execute && entry>=base &&
            entry.checked_sub(base).and_then(|v|v.checked_add(if machine==183{4}else{1})).is_some_and(|n|n<=size);
        image.segments[image.count] = segment;
        image.count += 1;
    }
    if !valid || machine == 183 && entry % 4 != 0 { return Err(Error::Entry); }
    Ok(image)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub(crate) fn file() -> Vec<u8> {
        let mut b=vec![0;8192];
        b[..7].copy_from_slice(b"\x7fELF\x02\x01\x01");
        for (off,value) in [(16,2u16),(18,183),(20,1),(32,64),(52,64),(54,56),(56,1),
                            (64,1),(68,5),(72,4096),(96,64),(104,100),(112,4096)] {
            b[off..off+2].copy_from_slice(&value.to_le_bytes());
        }
        for off in [24,80] { b[off..off+8].copy_from_slice(&BASE.to_le_bytes()); }
        b
    }
    #[test]
    fn permission_machine_and_entry() {
        let mut b=file();
        let image=parse(&b,183).unwrap();
        assert!(image.executable(BASE));
        assert!(image.executable(BASE+63));
        assert!(!image.executable(BASE+64));
        assert!(!image.executable(BASE+PAGE-1));
        assert_eq!(parse(&b,62),Err(Error::Machine));
        b[24]=1;
        assert_eq!(parse(&b,183),Err(Error::Entry));
        b[24]=64;
        assert_eq!(parse(&b,183),Err(Error::Entry));
        b[68]=7;
        assert_eq!(parse(&b,183),Err(Error::Permission));
    }
    #[test]
    fn no_entirely_unbacked_executable_page() {
        let mut b=file();
        b[104..112].copy_from_slice(&PAGE.to_le_bytes());
        assert!(parse(&b,183).is_ok());
        b[104..112].copy_from_slice(&(PAGE+1).to_le_bytes());
        assert_eq!(parse(&b,183),Err(Error::Permission));
        b[96]=0;
        assert_eq!(parse(&b,183),Err(Error::Permission));
    }
    #[test]
    fn truncation_and_overlap() {
        let mut b=file();
        for n in 0..4160 { assert!(parse(&b[..n],183).is_err()); }
        b.copy_within(64..120,120);
        b[56]=2;
        assert_eq!(parse(&b,183),Err(Error::Overlap));
        b[120]=3;
        assert_eq!(parse(&b,183),Err(Error::Unsupported));
        for offset in [32,72,80,96,104] {
            let mut probe=file();
            probe[offset..offset+8].fill(255);
            assert!(parse(&probe,183).is_err());
        }
    }
}
