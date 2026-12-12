//! Static System V executable and import-free JNI library loader. The load
//! plan contains immutable byte slices and software addresses exclusively.
//! Do not use it to make native page tables or call an input address.
#![forbid(unsafe_code)]
use super::super::{
    Cpu, Error, Result, limit,
    read::{index, region, u16le, u32le, u64le},
    require,
};

pub const PAGE: u64 = 4096;
pub const IMAGE_BYTES: usize = 256 * 1024;
pub const BASE: u64 = 0x10000;
pub const LOADS: usize = 8;
const TOP: u64 = 0x70000000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Format {
    Static,
    Library,
}

#[derive(Clone, Copy, Default)]
pub struct Segment<'a> {
    pub(crate) start: u64,
    pub(crate) mem: usize,
    pub(crate) file: &'a [u8],
    pub(crate) write: bool,
    pub(crate) execute: bool,
}
impl Segment<'_> {
    pub fn range(self) -> core::ops::Range<u64> {
        self.start..self.start + self.mem as u64
    }
    pub fn executable(self) -> bool {
        self.execute
    }
    pub fn writable(self) -> bool {
        self.write
    }
    pub fn data(&self) -> &[u8] {
        self.file
    }
}

pub struct Image<'a> {
    source: &'a [u8],
    cpu: Cpu,
    format: Format,
    entry: u64,
    loads: [Segment<'a>; LOADS],
    len: usize,
    total: usize,
    tables: Option<Exports<'a>>,
    phdr: Option<(u64, u16)>,
}
struct Exports<'a> {
    name: &'a str,
    symbols: &'a [u8],
    names: &'a [u8],
    count: usize,
}

fn usize64(bytes: &[u8], at: usize) -> Result<usize> {
    usize::try_from(u64le(bytes, at)?).map_err(|_| Error::Bounds)
}
fn add(a: u64, b: u64) -> Result<u64> {
    a.checked_add(b).ok_or(Error::Bounds)
}
fn align(value: u64) -> u64 {
    value & !(PAGE - 1)
}

impl<'a> Image<'a> {
    pub fn parse(bytes: &'a [u8], cpu: Cpu, format: Format) -> Result<Self> {
        limit((64..=4 * 1024 * 1024).contains(&bytes.len()))?;
        let shared = format == Format::Library;
        require(
            &bytes[..7] == b"\x7fELF\x02\x01\x01"
                && matches!(bytes[7], 0 | 3)
                && bytes[8..16] == [0; 8]
                && u16le(bytes, 16)? == if shared { 3 } else { 2 }
                && u16le(bytes, 18)? == cpu.machine()
                && u32le(bytes, 20)? == 1
                && u32le(bytes, 48)? == 0
                && u16le(bytes, 52)? == 64
                && u16le(bytes, 54)? == 56,
        )?;
        let entry = u64le(bytes, 24)?;
        require(shared == (entry == 0) && (cpu != Cpu::Arm64 || entry % 4 == 0))?;
        let ph = usize64(bytes, 32)?;
        let count = usize::from(u16le(bytes, 56)?);
        limit((1..=16).contains(&count))?;
        require(ph >= 64 && ph % 8 == 0)?;
        let headers = region(bytes, ph, 56 * count)?;
        let sh = usize64(bytes, 40)?;
        let sections = usize::from(u16le(bytes, 60)?);
        let strings = usize::from(u16le(bytes, 62)?);
        if sections == 0 {
            require(sh == 0 && strings == 0 && matches!(u16le(bytes, 58)?, 0 | 64))?;
        } else {
            require(
                sections <= 512
                    && strings < sections
                    && u16le(bytes, 58)? == 64
                    && sh >= 64
                    && sh % 8 == 0,
            )?;
            let table = region(bytes, sh, 64 * sections)?;
            require(table[..64] == [0; 64])?;
            for row in table.chunks_exact(64).skip(1) {
                let kind = u32le(row, 4)?;
                // Static programs have no link editor or thread-local
                // storage. Never treat outstanding relocations as applied.
                if !shared && (matches!(kind, 4 | 6 | 9 | 11 | 19) || u64le(row, 8)? & 0x400 != 0) {
                    return Err(Error::Unsupported);
                }
                if kind != 8 {
                    region(bytes, usize64(row, 24)?, usize64(row, 32)?)?;
                }
            }
        }
        let mut image = Self {
            source: bytes,
            cpu,
            format,
            entry,
            loads: [Segment::default(); LOADS],
            len: 0,
            total: 0,
            tables: None,
            phdr: None,
        };
        let bias = if shared { BASE } else { 0 };
        let mut dynamic = None;
        let mut stack = false;
        let mut declared_phdr = None;
        for h in headers.chunks_exact(56) {
            let kind = u32le(h, 0)?;
            let flags = u32le(h, 4)?;
            let offset = usize64(h, 8)?;
            let address = u64le(h, 16)?;
            let at = add(address, bias)?;
            let n = usize64(h, 32)?;
            let mem = usize64(h, 40)?;
            let alignment = u64le(h, 48)?;
            let file = region(bytes, offset, n)?;
            require(
                flags & !7 == 0
                    && n <= mem
                    && (alignment <= 1
                        || (alignment.is_power_of_two()
                            && alignment <= 0x200000
                            && address % alignment == offset as u64 % alignment)),
            )?;
            match kind {
                0 => (),
                1 => {
                    limit(image.len < LOADS && mem <= IMAGE_BYTES - image.total)?;
                    require(
                        mem > 0
                            && at >= BASE
                            && add(at, mem as u64)? <= TOP
                            && matches!(flags, 4 | 5 | 6)
                            && address % PAGE == offset as u64 % PAGE
                            && (!shared || alignment <= BASE),
                    )?;
                    if image.len > 0 {
                        let old = image.loads[image.len - 1];
                        require(align(old.range().end - 1) < align(at))?;
                    }
                    if offset <= ph && ph - offset <= n && headers.len() <= n - (ph - offset) {
                        require(image.phdr.is_none())?;
                        image.phdr = Some((at + (ph - offset) as u64, count as u16));
                    }
                    image.loads[image.len] = Segment {
                        start: at,
                        mem,
                        file,
                        write: flags & 2 != 0,
                        execute: flags & 1 != 0,
                    };
                    image.total += mem;
                    image.len += 1;
                }
                2 if shared => {
                    require(
                        n == mem
                            && n % 16 == 0
                            && (16..=1024).contains(&n)
                            && flags == 4
                            && dynamic.is_none(),
                    )?;
                    dynamic = Some((at, file));
                }
                6 => {
                    require(
                        image.len == 0
                            && declared_phdr.is_none()
                            && flags == 4
                            && n == headers.len()
                            && n == mem
                            && offset == ph,
                    )?;
                    declared_phdr = Some((at, count as u16));
                }
                0x6474e551 => {
                    require(!stack && flags == 6 && n == 0 && mem <= 65536)?;
                    stack = true;
                }
                // PT_NOTE carries optional metadata, never a loader.
                4 if flags == 4 => (),
                _ => return Err(Error::Unsupported),
            }
        }
        require(image.len > 0 && declared_phdr.is_none_or(|d| image.phdr == Some(d)))?;
        if shared {
            let (at, items) = dynamic.ok_or(Error::Unsupported)?;
            let mapped = image.file_range(at, items.len(), false)?;
            require(core::ptr::eq(items, mapped))?;
            image.tables = Some(image.exports(items, sections)?);
        } else {
            image.file_range(entry, if cpu == Cpu::Arm64 { 4 } else { 1 }, true)?;
        }
        Ok(image)
    }
    pub fn original(&self) -> &'a [u8] {
        self.source
    }
    pub fn mapped_bytes(&self) -> usize {
        self.total
    }
    pub fn segments(&self) -> &[Segment<'a>] {
        &self.loads[..self.len]
    }
    pub fn architecture(&self) -> Cpu {
        self.cpu
    }
    pub fn format(&self) -> Format {
        self.format
    }
    pub fn entry(&self) -> u64 {
        self.entry
    }
    pub fn program_headers(&self) -> Option<(u64, u16)> {
        self.phdr
    }
    pub(super) fn file_range(&self, addr: u64, n: usize, code: bool) -> Result<&'a [u8]> {
        for s in self.segments() {
            if s.range().contains(&addr) && (!code || s.execute) && !s.write {
                return region(s.file, (addr - s.start) as usize, n);
            }
        }
        Err(Error::Address)
    }

    fn exports(&self, data: &[u8], sections: usize) -> Result<Exports<'a>> {
        let mut tags = [None; 15];
        let mut terminal = false;
        for record in data.chunks_exact(16) {
            let value = u64le(record, 8)?;
            match usize64(record, 0)? {
                0 => {
                    require(value == 0)?;
                    terminal = true;
                }
                id @ (4 | 5 | 6 | 10 | 11 | 14) if !terminal => {
                    require(tags[id].replace(value).is_none())?;
                }
                _ => return Err(Error::Unsupported),
            }
        }
        let get = |i: usize| tags[i].ok_or(Error::Format);
        require(terminal && get(11)? == 24)?;
        let n = get(10)?;
        limit((2..=16384).contains(&n))?;
        let names = self.file_range(add(BASE, get(5)?)?, n as usize, false)?;
        require(names[0] == 0 && names.last() == Some(&0))?;
        let name = label(names, usize::try_from(get(14)?).map_err(|_| Error::Bounds)?)?;
        require(
            name.starts_with("lib")
                && name.ends_with(".so")
                && name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.')),
        )?;
        let hash = add(BASE, get(4)?)?;
        let hd = self.file_range(hash, 8, false)?;
        let buckets = index(hd, 0)?;
        let count = index(hd, 4)?;
        limit((1..=128).contains(&buckets) && (2..=128).contains(&count))?;
        let table = self.file_range(hash, 8 + 4 * (buckets + count), false)?;
        let symbols = self.file_range(add(BASE, get(6)?)?, 24 * count, false)?;
        require(symbols[..24] == [0; 24])?;
        let mut seen = [false; 128];
        for bucket in 0..buckets {
            let mut entry = index(table, 8 + bucket * 4)?;
            while entry != 0 {
                require(entry < count && !seen[entry])?;
                seen[entry] = true;
                let sym = &symbols[entry * 24..entry * 24 + 24];
                let key = label(names, index(sym, 0)?)?;
                require(sysv_hash(key) as usize % buckets == bucket)?;
                entry = index(table, 8 + 4 * (buckets + entry))?;
            }
        }
        require(index(table, 8 + 4 * buckets)? == 0 && seen[1..count].iter().all(|&v| v))?;
        let mut exports = [""; 128];
        for i in 1..count {
            let sym = &symbols[i * 24..i * 24 + 24];
            let section = usize::from(u16le(sym, 6)?);
            let key = label(names, index(sym, 0)?)?;
            require(
                sym[4] == 0x12
                    && sym[5] == 0
                    && section > 0
                    && section < 0xff00
                    && (sections == 0 || section < sections)
                    && !exports[..i].contains(&key)
                    && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'),
            )?;
            exports[i] = key;
            let address = add(BASE, u64le(sym, 8)?)?;
            let size = usize64(sym, 16)?;
            require(size > 0 && (self.cpu != Cpu::Arm64 || (address % 4 == 0 && size % 4 == 0)))?;
            self.file_range(address, size, true)?;
        }
        Ok(Exports {
            name,
            symbols,
            names,
            count,
        })
    }
    pub fn soname(&self) -> Option<&'a str> {
        self.tables.as_ref().map(|t| t.name)
    }
    pub fn export(&self, name: &str) -> Result<(u64, usize)> {
        let t = self.tables.as_ref().ok_or(Error::Unsupported)?;
        for i in 1..t.count {
            let sym = &t.symbols[24 * i..24 * i + 24];
            if label(t.names, index(sym, 0)?)? == name {
                return Ok((add(BASE, u64le(sym, 8)?)?, usize64(sym, 16)?));
            }
        }
        Err(Error::Unsupported)
    }
}

fn label(data: &[u8], start: usize) -> Result<&str> {
    let s = data.get(start..).ok_or(Error::Bounds)?;
    let n = s
        .iter()
        .take(513)
        .position(|&v| v == 0)
        .ok_or(Error::Bounds)?;
    require(n > 0 && s[..n].is_ascii())?;
    core::str::from_utf8(&s[..n]).map_err(|_| Error::Format)
}
fn sysv_hash(s: &str) -> u32 {
    let mut h = 0u32;
    for b in s.bytes() {
        h = (h << 4).wrapping_add(u32::from(b));
        let high = h & 0xf0000000;
        if high != 0 {
            h ^= high >> 24;
        }
        h &= !high;
    }
    h
}

#[cfg(test)]
mod tests {
    use super::super::super::{archive::Archive, bytes};
    use super::*;
    #[test]
    fn dynamic_abi_symbol_and_permissions() {
        let raw = bytes(include_str!("../../../tests/compat/trail.hex"));
        let pin = bytes(include_str!("../../../tests/compat/pinned.hex"));
        let mut scratch = [0; 16384];
        let zip = Archive::open(&raw, &pin.try_into().unwrap(), &mut scratch).unwrap();
        for cpu in [Cpu::Arm64, Cpu::X64] {
            let path = format!("lib/{}/libtrail.so", cpu.abi());
            let file = zip.extract(&path, &mut scratch).unwrap();
            let image = Image::parse(file, cpu, Format::Library).unwrap();
            assert_eq!(image.soname(), Some("libtrail.so"));
            let (pc, n) = image.export("Java_org_example_trail_Home_advance").unwrap();
            assert!(image.segments()[0].range().contains(&pc) && n >= 5);
            assert!(image.export("missing").is_err());
            assert!(Image::parse(file, cpu, Format::Static).is_err());
            for i in [
                4, 5, 16, 18, 24, 32, 40, 52, 54, 56, 64, 68, 72, 80, 96, 112, 120, 128, 152,
            ] {
                let mut bad = file.to_vec();
                bad[i] ^= if i == 56 { 255 } else { 1 };
                assert!(Image::parse(&bad, cpu, Format::Library).is_err(), "{i}");
            }
            for n in 0..file.len() {
                assert!(Image::parse(&file[..n], cpu, Format::Library).is_err());
            }
        }
    }
}
