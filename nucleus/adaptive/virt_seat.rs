//! Modern Virtio input initialization and ownership transfer. The only
//! addresses are constants, bounded offsets and checked descriptor IDs.
#![forbid(unsafe_code)]
use super::{
    seat_gate::Batch,
    virt_reports::{self, DEPTH, Decoder, Device, Drain},
};

pub const MMIO: u64 = 0x0a00_0000;
pub const END_MMIO: u64 = MMIO + 0x4000;
pub const DMA: u64 = 0x4601_8000;
pub const END_DMA: u64 = DMA + 0x8000;
const AVAIL: u64 = 0x1000;
const USED: u64 = 0x2000;
const DATA: u64 = 0x3000;
const _: () = assert!(DEPTH <= 256 && END_DMA <= 0x5000_0000);

pub trait Bus {
    fn r8(&mut self, p: u64) -> u8;
    fn r16(&mut self, p: u64) -> u16;
    fn r32(&mut self, p: u64) -> u32;
    fn r64(&mut self, p: u64) -> u64;
    fn w8(&mut self, p: u64, v: u8);
    fn w16(&mut self, p: u64, v: u16);
    fn w32(&mut self, p: u64, v: u32);
    fn w64(&mut self, p: u64, v: u64);
    fn fence(&mut self);
}

fn discover(io: &mut impl Bus) -> Option<[u64; 2]> {
    let mut block = false;
    let mut devices = [0; 2];
    let mut next = 0;
    for m in (MMIO..END_MMIO).step_by(512) {
        if io.r32(m) != 0x74726976 {
            return None;
        }
        let kind = io.r32(m + 8);
        if kind == 0 {
            continue;
        }
        if io.r32(m + 4) != 2 || io.r32(m + 12) != 0x554d4551 {
            return None;
        }
        match kind {
            2 if !block => block = true,
            18 if next < devices.len() => {
                devices[next] = m;
                next += 1;
            }
            _ => return None,
        }
    }
    (block && next == 2).then_some(devices)
}
fn reset(io: &mut impl Bus, m: u64) -> bool {
    io.w32(m + 0x70, 0);
    io.fence();
    for _ in 0..32 {
        if io.r32(m + 0x70) == 0 {
            return true;
        }
    }
    false
}
fn negotiate(io: &mut impl Bus, m: u64) -> Option<()> {
    if !reset(io, m) {
        return None;
    }
    io.w32(m + 0x70, 1);
    io.w32(m + 0x70, 3);
    io.w32(m + 0x14, 1);
    if io.r32(m + 0x10) & 1 == 0 {
        return None;
    }
    for bank in [0, 1] {
        io.w32(m + 0x24, bank);
        io.w32(m + 0x20, bank);
    }
    io.w32(m + 0x70, 11);
    io.fence();
    (io.r32(m + 0x70) == 11).then_some(())
}

fn classify(io: &mut impl Bus, m: u64) -> Option<(Device, u32)> {
    let mut fields = [[0u8; 128]; 3];
    let mut size = [0; 3];
    let generation = io.r32(m + 0xfc);
    for i in 0..3 {
        io.w8(m + 0x100, 0x11);
        io.w8(m + 0x101, (i + 1) as u8);
        io.fence();
        let length = usize::from(io.r8(m + 0x102));
        size[i] = length;
        for (offset, v) in fields[i].get_mut(..length)?.iter_mut().enumerate() {
            *v = io.r8(m + 0x108 + offset as u64);
        }
    }
    if io.r32(m + 0xfc) != generation {
        return None;
    }
    let device = virt_reports::identify(
        &fields[0][..size[0]],
        &fields[1][..size[1]],
        &fields[2][..size[2]],
    )?;
    Some((device, generation))
}

struct Port {
    mmio: u64,
    base: u64,
    generation: u32,
    decoder: Decoder,
    used: u16,
}
impl Port {
    const fn new(device: Device, base: u64) -> Self {
        Self {
            mmio: 0,
            base,
            generation: 0,
            decoder: Decoder::new(device),
            used: 0,
        }
    }
    fn configure(&mut self, io: &mut impl Bus, m: u64, generation: u32) -> Option<()> {
        if self.mmio != 0 {
            return None;
        }
        self.mmio = m;
        self.generation = generation;
        io.w32(m + 0x30, 0);
        if io.r32(m + 0x34) < u32::from(DEPTH) || io.r32(m + 0x44) != 0 {
            return None;
        }
        let base = self.base;
        // Before QueueReady, all four permanently reserved pages are private.
        // Initialize the used bytes and guard every descriptor with a fixed
        // writable extent. The emulated board is the only DMA owner.
        for q in [0, AVAIL, USED, DATA] {
            for offset in (0..0x1000).step_by(8) {
                io.w64(base + q + offset, 0);
            }
        }
        io.w16(base + AVAIL, 1);
        for id in 0..DEPTH {
            let i = u64::from(id);
            let p = base + 16 * i;
            io.w64(p, base + DATA + 8 * i);
            io.w32(p + 8, 8);
            io.w16(p + 12, 2);
            io.w16(base + AVAIL + 4 + 2 * i, id);
        }
        io.fence();
        io.w16(base + AVAIL + 2, DEPTH);
        io.w32(m + 0x38, u32::from(DEPTH));
        for (r, p) in [(0x80, base), (0x90, base + AVAIL), (0xa0, base + USED)] {
            io.w32(m + r, p as u32);
            io.w32(m + r + 4, 0);
        }
        io.fence();
        io.w32(m + 0x44, 1);
        io.fence();
        if io.r32(m + 0x44) != 1 {
            return None;
        }
        io.w32(m + 0x70, 15);
        io.fence();
        if !self.stable(io, 0) {
            return None;
        }
        io.w32(m + 0x50, 0);
        Some(())
    }

    fn stable(&self, io: &mut impl Bus, now: u64) -> bool {
        let m = self.mmio;
        m != 0
            && self.decoder.valid(now)
            && io.r32(m + 0x70) == 15
            && io.r32(m + 0x44) == 1
            && io.r32(m + 0x60) & !1 == 0
            && io.r32(m + 0xfc) == self.generation
    }
    fn drain(&mut self, io: &mut impl Bus, now: u64, ready: &mut Batch) -> Option<bool> {
        if !self.stable(io, now) {
            return None;
        }
        let base = self.base;
        let end = io.r16(base + USED + 2);
        if end == self.used {
            return Some(false);
        }
        io.fence();
        let mut batch = Drain::begin(self.used, end)?;
        while let Some(s) = batch.slot() {
            let p = base + USED + 4 + 8 * u64::from(s);
            let id = batch.take(io.r32(p), io.r32(p + 4))?;
            let data = base + DATA + 8 * u64::from(id);
            self.decoder.receive(now, io.r64(data), ready)?;
            // The used and available cursors differ by exactly DEPTH, so
            // use the same slot modulo DEPTH. No publication until all pass.
            io.w64(data, 0);
            io.w16(base + AVAIL + 4 + 2 * u64::from(s), id);
        }
        if !self.stable(io, now) {
            return None;
        }
        io.fence();
        io.w16(base + AVAIL + 2, end.wrapping_add(DEPTH));
        io.fence();
        self.used = end;
        let m = self.mmio;
        if io.r32(m + 0x60) & 1 != 0 {
            io.w32(m + 0x64, 1);
        }
        io.w32(m + 0x50, 0);
        Some(true)
    }
}

pub struct Pair {
    ports: [Port; 2],
    attached: Option<[u64; 2]>,
    turn: usize,
    used: bool,
}
impl Pair {
    pub const fn new() -> Self {
        Self {
            ports: [
                Port::new(Device::Keyboard, DMA),
                Port::new(Device::Mouse, DMA + 0x4000),
            ],
            attached: None,
            turn: 0,
            used: false,
        }
    }
    pub fn start(&mut self, io: &mut impl Bus) -> Option<()> {
        if self.used {
            return None;
        }
        self.used = true;
        let inventory = discover(io)?;
        self.attached = Some(inventory);
        for m in inventory {
            negotiate(io, m)?;
            let (device, generation) = classify(io, m)?;
            let i = usize::from(device == Device::Mouse);
            self.ports[i].configure(io, m, generation)?;
        }
        self.stable(io, 0).then_some(())
    }
    pub fn stable(&self, io: &mut impl Bus, now: u64) -> bool {
        self.attached.is_some() && self.ports.iter().all(|p| p.stable(io, now))
    }
    pub fn poll(&mut self, io: &mut impl Bus, now: u64, ready: &mut Batch) -> Option<()> {
        let result = self.receive(io, now, ready);
        if result.is_none() {
            *ready = Batch::new();
        }
        result
    }

    fn receive(&mut self, io: &mut impl Bus, now: u64, ready: &mut Batch) -> Option<()> {
        if !self.stable(io, now) {
            return None;
        }
        for _ in 0..2 {
            let i = self.turn;
            self.turn ^= 1;
            if self.ports[i].drain(io, now, ready)? {
                break;
            }
        }
        self.stable(io, now).then_some(())
    }

    pub fn stop(&mut self, io: &mut impl Bus) {
        if let Some(inventory) = self.attached.take() {
            for m in inventory {
                // On a failed reset keep that DMA reservation inaccessible.
                // Even a successful reset never reassigns pages this boot.
                let _ = reset(io, m);
            }
        }
        self.ports = Self::new().ports;
    }
}

#[cfg(test)]
#[path = "../../tests/adaptive/virt_seat.rs"]
mod tests;
