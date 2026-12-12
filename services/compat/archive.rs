//! APK signature scheme v2. Integrity covers the original bytes. Use no
//! ZIP filename or manifest authority until the signed digest is verified.
#![forbid(unsafe_code)]
use super::{
    Digest, Error, Result, digest, inflate, limit,
    read::{Reader, fixed, index, region, u16le, u32le, u64le},
    require,
    sha256::Sha256,
    signature::Publisher,
};

pub const MAX_FILE: usize = 1 << 20;
pub const MAX_INPUT: usize = 4 * MAX_FILE;
pub const MAX_ENTRIES: usize = 64;
const V2: u32 = 0x7109871a;
const RSA_PKCS1_SHA256: u32 = 0x0103;

fn measure(prefix: &[u8], directory: &[u8], footer: &[u8]) -> Result<Digest> {
    let mut eocd = *fixed::<22>(footer, 0)?;
    eocd[16..20].copy_from_slice(&(prefix.len() as u32).to_le_bytes());
    let pieces = [prefix, directory, &eocd];
    let count: usize = pieces.iter().map(|p| p.len().div_ceil(MAX_FILE)).sum();
    let mut hash = Sha256::new();
    hash.update(&[0x5a]).map_err(|_| Error::Bounds)?;
    hash.update(&(count as u32).to_le_bytes())
        .map_err(|_| Error::Bounds)?;
    for part in pieces {
        for chunk in part.chunks(MAX_FILE) {
            let n = (chunk.len() as u32).to_le_bytes();
            hash.update(&digest(&[&[0xa5], &n, chunk]))
                .map_err(|_| Error::Bounds)?;
        }
    }
    Ok(hash.finalize())
}

fn algorithm(sequence: Reader<'_>) -> Result<&[u8]> {
    let mut record = Reader(sequence.only()?);
    if record.word()? != RSA_PKCS1_SHA256 {
        return Err(Error::Unsupported);
    }
    record.only()
}

fn authenticate(block: &[u8], expected: &Digest, enrolled: &Digest) -> Result<()> {
    let size = block.len();
    require(
        size >= 44
            && u64le(block, 0)? == size as u64 - 8
            && u64le(block, size - 24)? == size as u64 - 8
            && &block[size - 16..] == b"APK Sig Block 42",
    )?;
    let entries = &block[8..size - 24];
    // A single pair. No ignored signature, signer, downgrade flag or attribute.
    require(u64le(entries, 0)? == entries.len() as u64 - 8 && u32le(entries, 8)? == V2)?;
    let signers = Reader(Reader(&entries[12..]).only()?);
    let mut signer = Reader(signers.only()?);
    let signed = signer.piece()?;
    let signature = algorithm(signer.sequence()?)?;
    let public = signer.only()?;
    let mut data = Reader(signed);
    let checksum = algorithm(data.sequence()?)?;
    let certificate = data.sequence()?.only()?;
    if !data.only()?.is_empty() {
        return Err(Error::Unsupported);
    }
    let key = Publisher::open(certificate, enrolled)?;
    if key.public_key() != public {
        return Err(Error::Signature);
    }
    key.verify(&[signed], signature)?;
    if checksum != expected {
        return Err(Error::Integrity);
    }
    Ok(())
}

#[derive(Clone, Copy)]
struct Entry<'a> {
    path: &'a str,
    packed: &'a [u8],
    offset: usize,
    size: usize,
    method: u16,
    crc: u32,
}
impl Entry<'_> {
    const EMPTY: Self = Self {
        path: "",
        packed: &[],
        offset: 0,
        size: 0,
        method: 0,
        crc: 0,
    };
    fn unpack<'b>(&self, scratch: &'b mut [u8], remaining: &mut usize) -> Result<&'b [u8]> {
        let out = scratch.get_mut(..self.size).ok_or(Error::Budget)?;
        if self.method == 0 {
            out.copy_from_slice(self.packed);
        } else {
            inflate::decode_bounded(self.packed, out, remaining)?;
        }
        if inflate::crc(out) != self.crc {
            return Err(Error::Integrity);
        }
        Ok(out)
    }
}

pub struct Archive<'a> {
    entries: [Entry<'a>; MAX_ENTRIES],
    count: usize,
    publisher: Digest,
    source: &'a [u8],
}

fn filename(value: &[u8]) -> Result<&str> {
    limit(!value.is_empty() && value.len() <= 240)?;
    let s = core::str::from_utf8(value).map_err(|_| Error::Format)?;
    require(s.split('/').all(|part| {
        !matches!(part, "" | "." | "..")
            && part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_.-+".contains(&b))
    }))?;
    Ok(s)
}
impl<'a> Archive<'a> {
    pub fn source(&self) -> &'a [u8] {
        self.source
    }
    pub fn publisher(&self) -> Digest {
        self.publisher
    }
    pub fn paths(&self) -> impl Iterator<Item = &'a str> + '_ {
        self.entries[..self.count].iter().map(|e| e.path)
    }
    /// Also check every entry's CRC, even files the current runtime ignores.
    /// Work is linear in bounded input and total expanded bytes. Directory
    /// duplicate comparisons are capped at 64 entries of 240 bytes each.
    pub fn open(bytes: &'a [u8], enrolled: &Digest, scratch: &mut [u8]) -> Result<Self> {
        limit((22..=MAX_INPUT).contains(&bytes.len()))?;
        let end = bytes.len() - 22;
        let footer = &bytes[end..];
        require(footer[..8] == *b"PK\x05\x06\0\0\0\0" && footer[20..] == [0, 0])?;
        // Also exclude another valid EOCD framing using a comment.
        for i in end.saturating_sub(65535)..end {
            if bytes[i..].starts_with(b"PK\x05\x06")
                && usize::from(u16le(bytes, i + 20)?) == end - i
            {
                return Err(Error::Format);
            }
        }
        let count = usize::from(u16le(footer, 10)?);
        limit((1..=MAX_ENTRIES).contains(&count))?;
        require(usize::from(u16le(footer, 8)?) == count)?;
        let start = index(footer, 16)?;
        require((24..=end).contains(&start) && index(footer, 12)? == end - start)?;
        let size = usize::try_from(u64le(bytes, start - 24)?).map_err(|_| Error::Bounds)?;
        let offset = start
            .checked_sub(size)
            .and_then(|i| i.checked_sub(8))
            .ok_or(Error::Bounds)?;
        let prefix = &bytes[..offset];
        let directory = &bytes[start..end];
        let checksum = measure(prefix, directory, footer)?;
        authenticate(&bytes[offset..start], &checksum, enrolled)?;
        Self::directory(bytes, prefix, directory, *enrolled, count, scratch)
    }
    fn directory(
        bytes: &'a [u8],
        prefix: &'a [u8],
        directory: &'a [u8],
        publisher: Digest,
        count: usize,
        scratch: &mut [u8],
    ) -> Result<Self> {
        let mut entries = [Entry::EMPTY; MAX_ENTRIES];
        let mut dir = Reader(directory);
        let mut locals = Reader(prefix);
        let mut aggregate = 0;
        let mut remaining = inflate::MAX_BLOCKS;
        for pos in 0..count {
            let row = dir.take(46)?;
            require(row[..4] == *b"PK\x01\x02" && u16le(row, 6)? <= 20 && row[30..36] == [0; 6])?;
            let attrs = u32le(row, 38)?;
            require(attrs & 0x18 == 0 && matches!((attrs >> 28) & 15, 0 | 8))?;
            let flags = u16le(row, 8)?;
            let method = u16le(row, 10)?;
            if !matches!(method, 0 | 8) || flags & !0x800 != 0 {
                return Err(Error::Unsupported);
            }
            let plain = index(row, 24)?;
            let packed = index(row, 20)?;
            limit(plain <= MAX_FILE && plain <= MAX_INPUT - aggregate)?;
            aggregate += plain;
            require(method != 0 || plain == packed)?;
            let name = dir.take(usize::from(u16le(row, 28)?))?;
            let path = filename(name)?;
            require(
                !entries[..pos]
                    .iter()
                    .any(|e| e.path.eq_ignore_ascii_case(path)),
            )?;
            require(index(row, 42)? == prefix.len() - locals.len())?;
            let local = locals.take(30)?;
            require(
                local[..4] == *b"PK\x03\x04"
                    && local[4..28] == row[6..30]
                    && local[28..] == [0; 2]
                    && locals.take(name.len())? == name,
            )?;
            let entry = Entry {
                path,
                offset: prefix.len() - locals.len(),
                packed: locals.take(packed)?,
                size: plain,
                method,
                crc: u32le(row, 16)?,
            };
            entry.unpack(scratch, &mut remaining)?;
            entries[pos] = entry;
        }
        dir.done()?;
        locals.done()?;
        Ok(Self {
            entries,
            count,
            publisher,
            source: bytes,
        })
    }
    pub fn extract<'b>(&self, path: &str, scratch: &'b mut [u8]) -> Result<&'b [u8]> {
        let entry = self.entries[..self.count]
            .iter()
            .find(|e| e.path == path)
            .ok_or(Error::Unsupported)?;
        entry.unpack(scratch, &mut { inflate::MAX_BLOCKS })
    }
    // Borrow from the authenticated source. Alignment is relative to
    // the ZIP file regardless of where its bytes happen to be stored.
    pub(crate) fn resource_table(&self) -> Result<&'a [u8]> {
        let entry = self.entries[..self.count]
            .iter()
            .find(|e| e.path == "resources.arsc")
            .ok_or(Error::Format)?;
        if entry.method != 0 {
            return Err(Error::Unsupported);
        }
        require(entry.offset % 4 == 0)?;
        Ok(entry.packed)
    }
    pub fn size(&self, path: &str) -> Result<usize> {
        self.entries[..self.count]
            .iter()
            .find(|e| e.path == path)
            .map(|e| e.size)
            .ok_or(Error::Unsupported)
    }
}

/// Verify the laboratory publisher's detached Linux statement. The program
/// digest covers all bytes including sections the loader will never map.
pub struct Statement<'a> {
    pub(crate) input: &'a [u8],
    pub(crate) package: &'a str,
    pub(crate) publisher: Digest,
    pub(crate) cpu: super::Cpu,
    pub(crate) requested: super::Rights,
    pub(crate) version: u32,
}
impl<'a> Statement<'a> {
    pub fn verify(input: &'a [u8], record: &'a [u8], publisher: &Publisher<'_>) -> Result<Self> {
        use super::{Cpu, Rights};
        limit((64..=MAX_INPUT).contains(&input.len()))?;
        require(record.len() == 384 && &record[..8] == b"RARELF00")?;
        let id = publisher.identity();
        if record[48..80] != id {
            return Err(Error::Signature);
        }
        publisher.verify(&[b"RAR-LINUX-EXEC-0\0", &record[..128]], &record[128..])?;
        if digest(&[input]) != record[16..48] {
            return Err(Error::Integrity);
        }
        let version = u32le(record, 12)?;
        let requested = Rights::parse(u16le(record, 10)?)?;
        if !Rights::VIEW
            .with(Rights::DOCUMENT)
            .with(Rights::PROCESS)
            .allows(requested)
        {
            return Err(Error::Policy);
        }
        let cpu = Cpu::parse(u16le(record, 8)?)?;
        require(
            version > 0 && u16le(input, 18)? == cpu.machine() && requested.allows(Rights::VIEW),
        )?;
        let name = region(record, 80, 48)?;
        let used = name.iter().position(|&b| b == 0).unwrap_or(name.len());
        require(name[used..].iter().all(|&v| v == 0))?;
        let package = core::str::from_utf8(&name[..used]).map_err(|_| Error::Format)?;
        require(package.split('.').all(|s| {
            !s.is_empty()
                && s.as_bytes()[0].is_ascii_alphabetic()
                && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        }))?;
        Ok(Self {
            input,
            package,
            publisher: id,
            cpu,
            requested,
            version,
        })
    }
    pub fn input(&self) -> &'a [u8] {
        self.input
    }
    pub fn name(&self) -> &'a str {
        self.package
    }
    pub fn signer(&self) -> Digest {
        self.publisher
    }
    pub fn cpu(&self) -> super::Cpu {
        self.cpu
    }
    pub fn rights(&self) -> super::Rights {
        self.requested
    }
    pub fn generation(&self) -> u32 {
        self.version
    }
}
#[cfg(test)]
#[path = "../../tests/compat/archives.rs"]
mod archives;
