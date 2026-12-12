//! Checked software addressing for original application bytes. No OS
//! mappings, host pointer conversions, executable output or shared heap.
#![forbid(unsafe_code)]
use super::{
    Error, Result,
    elf::{Format, Image, LOADS, PAGE},
};

pub const STACK_BYTES: usize = 65536;
pub const STACK_TOP: u64 = 0x7fff_0000;
pub const HEAP: u64 = 0x7200_0000;
pub const MAX: usize = super::elf::IMAGE_BYTES + STACK_BYTES + 65536;

#[derive(Clone, Copy, Default)]
struct Span {
    at: u64,
    size: usize,
    start: usize,
    write: bool,
    exec: usize,
}

pub struct Space<'m> {
    data: &'m mut [u8],
    spans: [Span; LOADS + 2],
    heap: usize,
    code: Option<(u64, u64)>,
}
impl<'m> Drop for Space<'m> {
    fn drop(&mut self) {
        self.data.fill(0);
        core::hint::black_box(&mut self.data);
    }
}
impl<'m> Space<'m> {
    pub fn load(image: &Image<'_>, data: &'m mut [u8]) -> Result<Self> {
        if data.len() > MAX || data.len() < image.mapped_bytes() + STACK_BYTES {
            return Err(Error::Memory);
        }
        data.fill(0);
        let mut spans = [Span::default(); LOADS + 2];
        let mut used = 0;
        for (i, part) in image.segments().iter().enumerate() {
            data[used..used + part.file.len()].copy_from_slice(part.file);
            spans[i] = Span {
                at: part.start,
                size: part.mem,
                start: used,
                write: part.write,
                exec: if part.execute { part.file.len() } else { 0 },
            };
            used += part.mem;
        }
        spans[LOADS] = Span {
            at: STACK_TOP - STACK_BYTES as u64,
            size: STACK_BYTES,
            start: used,
            write: true,
            exec: 0,
        };
        used += STACK_BYTES;
        spans[LOADS + 1] = Span {
            at: HEAP,
            size: 0,
            start: used,
            write: true,
            exec: 0,
        };
        Ok(Self {
            data,
            spans,
            heap: used,
            code: None,
        })
    }
    pub fn copy_to<'a>(&self, data: &'a mut [u8]) -> Result<Space<'a>> {
        if data.len() != self.data.len() {
            return Err(Error::Memory);
        }
        data.copy_from_slice(self.data);
        Ok(Space {
            data,
            spans: self.spans,
            heap: self.heap,
            code: self.code,
        })
    }
    pub fn program_break(&mut self, wanted: u64) -> u64 {
        let span = &mut self.spans[LOADS + 1];
        if let Some(n) = wanted
            .checked_sub(HEAP)
            .and_then(|n| usize::try_from(n).ok())
        {
            if n <= 65536 && n <= self.data.len() - self.heap {
                if n < span.size {
                    self.data[self.heap + n..self.heap + span.size].fill(0);
                }
                span.size = n;
            }
        }
        HEAP + span.size as u64
    }
    pub fn used(&self) -> usize {
        self.heap + self.spans[LOADS + 1].size
    }
    fn bytes(
        &self,
        addr: u64,
        n: usize,
        write: bool,
        execute: bool,
    ) -> Result<core::ops::Range<usize>> {
        for span in &self.spans {
            let Some(off) = addr.checked_sub(span.at) else {
                continue;
            };
            let size = if execute { span.exec } else { span.size };
            if off >= size as u64 {
                continue;
            }
            let i = off as usize;
            if write && !span.write || n > size - i {
                return Err(Error::Address);
            }
            return Ok(span.start + i..span.start + i + n);
        }
        Err(Error::Address)
    }
    pub fn read(&self, addr: u64, n: usize) -> Result<&[u8]> {
        Ok(&self.data[self.bytes(addr, n, false, false)?])
    }
    pub fn write(&mut self, addr: u64, bytes: &[u8]) -> Result<()> {
        let at = self.bytes(addr, bytes.len(), true, false)?;
        self.data[at].copy_from_slice(bytes);
        Ok(())
    }
    pub fn writable(&self, addr: u64, n: usize) -> Result<()> {
        self.bytes(addr, n, true, false).map(|_| ())
    }
    fn number(&self, addr: u64, n: usize, fetch: bool) -> Result<u64> {
        if !matches!(n, 1 | 2 | 4 | 8) {
            return Err(Error::Bounds);
        }
        let data = &self.data[self.bytes(addr, n, false, fetch)?];
        Ok(match n {
            1 => data[0].into(),
            2 => u16::from_le_bytes(data.try_into().unwrap()).into(),
            4 => u32::from_le_bytes(data.try_into().unwrap()).into(),
            _ => u64::from_le_bytes(data.try_into().unwrap()),
        })
    }
    pub(super) fn constrain(&mut self, start: u64, end: u64) {
        self.code = Some((start, end));
    }
    pub fn fetch(&self, addr: u64, n: usize) -> Result<u64> {
        if let Some((start, end)) = self.code {
            if addr < start || addr >= end || n as u64 > end - addr {
                return Err(Error::Execute);
            }
        }
        self.number(addr, n, true)
    }
    pub fn get(&self, addr: u64, n: usize) -> Result<u64> {
        self.number(addr, n, false)
    }
    // Serve a decoder from at most one executable file-backed span.
    // Preserve a JNI leaf's narrower symbol boundary, including when the
    // last byte of the symbol is also the last byte of a load.
    pub(super) fn instruction(&self, addr: u64, out: &mut [u8; 15]) -> Result<usize> {
        let cap = if let Some((start, end)) = self.code {
            if addr < start || addr >= end {
                return Err(Error::Execute);
            }
            (end - addr).min(15) as usize
        } else {
            15
        };
        for span in &self.spans {
            if let Some(offset) = addr.checked_sub(span.at)
                && offset < span.exec as u64
            {
                let offset = offset as usize;
                let n = cap.min(span.exec - offset);
                let start = span.start + offset;
                if n == 15 {
                    out.copy_from_slice(&self.data[start..start + 15]);
                } else {
                    out[..n].copy_from_slice(&self.data[start..start + n]);
                }
                return Ok(n);
            }
        }
        Err(Error::Address)
    }
    pub fn put(&mut self, addr: u64, n: usize, value: u64) -> Result<()> {
        if !matches!(n, 1 | 2 | 4 | 8) {
            return Err(Error::Bounds);
        }
        self.write(addr, &value.to_le_bytes()[..n])
    }

    pub fn process_stack(&mut self, image: &Image<'_>, name: &str) -> Result<u64> {
        if image.format() != Format::Static
            || name.is_empty()
            || name.len() > 160
            || name.as_bytes().contains(&0)
        {
            return Err(Error::Format);
        }
        let text = STACK_TOP - 1 - name.len() as u64;
        self.write(text, name.as_bytes())?;
        self.put(STACK_TOP - 1, 1, 0)?;
        // argc, argv[0], argv terminator, envp terminator, then auxv.
        let mut data = [0u64; 18];
        data[..10].copy_from_slice(&[1, text, 0, 0, 6, PAGE, 9, image.entry(), 31, text]);
        let mut end = 10;
        if let Some((address, count)) = image.program_headers() {
            data[10..16].copy_from_slice(&[3, address, 4, 56, 5, u64::from(count)]);
            end += 6;
        }
        let bottom = (text - (end as u64 + 2) * 8) & !15;
        for (i, &word) in data[..end + 2].iter().enumerate() {
            self.put(bottom + 8 * i as u64, 8, word)?;
        }
        Ok(bottom)
    }
}

#[cfg(test)]
impl Space<'_> {
    pub(crate) fn same_bytes(&self, other: &Space<'_>) -> bool {
        self.data == other.data
    }

    // In labelled decoder tests only, supply one arbitrary instruction.
    pub(super) fn test_prefix(&mut self, data: &[u8]) {
        self.data[..data.len()].copy_from_slice(data);
    }
}

impl Space<'_> {
    pub(crate) fn replicate(&mut self, parent: &Self) -> Result<()> {
        if self.data.len() != parent.data.len() {
            return Err(Error::Memory);
        }
        self.data.copy_from_slice(parent.data);
        self.spans = parent.spans;
        self.heap = parent.heap;
        self.code = parent.code;
        Ok(())
    }
    pub(crate) fn clear(&mut self) {
        self.data.fill(0);
        self.spans.fill(Span::default());
        self.code = None;
    }
}
