//! Single polled i8042 with untranslated set 2 and a standard auxiliary mouse.
//! The hardware adapter supplies port access. Tests use an independent bus.
#![forbid(unsafe_code)]
use super::{
    keymap::MAP,
    report::Report,
    seat_gate::{Batch, CAPACITY},
};

pub trait Bus {
    fn status(&mut self) -> u8;
    fn read(&mut self) -> u8;
    fn command(&mut self, value: u8);
    fn write(&mut self, value: u8);
}

const READY: usize = 4096;
const PARTIAL: u64 = 25;

fn wait(bus: &mut impl Bus) -> Option<()> {
    for _ in 0..READY {
        let s = bus.status();
        if s & 0xc0 != 0 {
            return None;
        }
        if s & 2 == 0 {
            return Some(());
        }
        core::hint::spin_loop();
    }
    None
}
fn command(bus: &mut impl Bus, value: u8) -> Option<()> {
    wait(bus)?;
    bus.command(value);
    Some(())
}
fn send(bus: &mut impl Bus, value: u8) -> Option<()> {
    wait(bus)?;
    bus.write(value);
    Some(())
}
fn receive(bus: &mut impl Bus, mouse: bool) -> Option<u8> {
    for _ in 0..READY {
        let s = bus.status();
        if s & 0xc0 != 0 {
            return None;
        }
        if s & 1 != 0 {
            if (s & 32 != 0) != mouse {
                return None;
            }
            return Some(bus.read());
        }
        core::hint::spin_loop();
    }
    None
}
fn drain(bus: &mut impl Bus) -> Option<()> {
    for _ in 0..64 {
        let s = bus.status();
        if s & 0xc0 != 0 {
            return None;
        }
        if s & 1 == 0 {
            return Some(());
        }
        bus.read();
    }
    None
}
fn device(bus: &mut impl Bus, mouse: bool, value: u8) -> Option<()> {
    for _ in 0..3 {
        if mouse {
            command(bus, 0xd4)?;
        }
        send(bus, value)?;
        match receive(bus, mouse)? {
            0xfa => return Some(()),
            0xfe => (),
            _ => return None,
        }
    }
    None
}
fn config(bus: &mut impl Bus) -> Option<u8> {
    command(bus, 0x20)?;
    receive(bus, false)
}

pub fn start(bus: &mut impl Bus) -> Option<()> {
    command(bus, 0xad)?;
    command(bus, 0xa7)?;
    drain(bus)?;
    let before = config(bus)?;
    // Preserve non-device bits. Leave both clocks off during the write.
    command(bus, 0x60)?;
    send(bus, (before & !0x73) | 0x30)?;
    if config(bus)? & 0x73 != 0x30 {
        return None;
    }
    command(bus, 0xae)?;
    command(bus, 0xa8)?;
    if config(bus)? & 0x73 != 0 {
        return None;
    }
    for byte in [0xf5, 0xf0, 2, 0xf0, 0] {
        device(bus, false, byte)?;
    }
    if receive(bus, false)? != 2 {
        return None;
    }
    device(bus, true, 0xf6)?;
    device(bus, true, 0xf2)?;
    if receive(bus, true)? != 0 || config(bus)? & 0x73 != 0 {
        return None;
    }
    device(bus, true, 0xf4)?;
    device(bus, false, 0xf4)?;
    Some(())
}

pub fn stop(bus: &mut impl Bus) {
    // Even if a wedged port never goes ready, the one-shot gate has
    // already discarded the queue. No IRQ and no second consumer.
    let _ = command(bus, 0xad);
    let _ = command(bus, 0xa7);
    let _ = drain(bus);
}

#[derive(Clone, Copy)]
pub struct Decoder {
    extended: bool,
    release: bool,
    key_end: u64,
    pointer: [u8; 3],
    size: usize,
    mouse_end: u64,
}
impl Decoder {
    pub const EMPTY: Self = Self {
        extended: false,
        release: false,
        key_end: 0,
        pointer: [0; 3],
        size: 0,
        mouse_end: 0,
    };

    fn key(&mut self, now: u64, byte: u8, batch: &mut Batch) -> Option<()> {
        match byte {
            0xe0 if !self.extended && !self.release => {
                self.extended = true;
                self.key_end = now.checked_add(PARTIAL)?;
            }
            0xf0 if !self.release => {
                self.release = true;
                if !self.extended {
                    self.key_end = now.checked_add(PARTIAL)?;
                }
            }
            _ => {
                // E1 (Pause), E0 12 (Print Screen), lock keys, Alt, Meta
                // and all unknown positions retire without partial delivery.
                let pos = u16::from(byte) | (u16::from(self.extended) << 8);
                let &(_, _, code) = MAP.iter().find(|row| row.1 == pos)?;
                batch.push(Report::Key {
                    code,
                    down: !self.release,
                })?;
                self.extended = false;
                self.release = false;
                self.key_end = 0;
            }
        }
        Some(())
    }

    fn motion(&mut self, now: u64, byte: u8, batch: &mut Batch) -> Option<()> {
        if self.size == 0 {
            if byte & 0xce != 8 {
                return None;
            }
            self.mouse_end = now.checked_add(PARTIAL)?;
        }
        self.pointer[self.size] = byte;
        self.size += 1;
        if self.size == 3 {
            let [flags, x, y] = self.pointer;
            let dx = i16::from(x) - if flags & 16 != 0 { 256 } else { 0 };
            let dy = if flags & 32 != 0 { 256 } else { 0 } - i16::from(y);
            batch.push(Report::Pointer {
                dx,
                dy,
                left: flags & 1 != 0,
            })?;
            self.size = 0;
            self.mouse_end = 0;
            self.pointer = [0; 3];
        }
        Some(())
    }

    pub fn valid(&self, now: u64) -> bool {
        (self.key_end == 0 || now < self.key_end) && (self.mouse_end == 0 || now < self.mouse_end)
    }

    pub fn poll(&mut self, bus: &mut impl Bus, now: u64, batch: &mut Batch) -> Option<()> {
        if !self.valid(now) {
            return None;
        }
        for _ in 0..CAPACITY {
            let status = bus.status();
            if status & 0xc0 != 0 {
                return None;
            }
            if status & 1 == 0 {
                break;
            }
            let byte = bus.read();
            if status & 32 != 0 {
                self.motion(now, byte, batch)?;
            } else {
                self.key(now, byte, batch)?;
            }
        }
        Some(())
    }
}

// If a precondition fails, neither initialization nor cleanup owns a
// controller port. An interrupted initialization still needs cleanup.
pub struct Pair {
    decoder: Decoder,
    attempted: bool,
    retired: bool,
    active: bool,
}
impl Pair {
    pub const fn new() -> Self {
        Self {
            decoder: Decoder::EMPTY,
            attempted: false,
            retired: false,
            active: false,
        }
    }
    pub fn start(&mut self, bus: &mut impl Bus, masked: bool) -> bool {
        if !masked || self.attempted || self.retired {
            return false;
        }
        self.attempted = true;
        self.active = start(bus).is_some();
        self.active
    }
    pub fn current(&self, bus: &mut impl Bus, now: u64) -> bool {
        self.active && self.decoder.valid(now) && bus.status() & 0xc0 == 0
    }
    pub fn poll(&mut self, bus: &mut impl Bus, now: u64, batch: &mut Batch) -> Option<()> {
        if !self.active {
            return None;
        }
        self.decoder.poll(bus, now, batch)?;
        self.current(bus, now).then_some(())
    }
    pub fn stop(&mut self, bus: &mut impl Bus) {
        self.decoder = Decoder::EMPTY;
        self.active = false;
        if core::mem::take(&mut self.attempted) {
            self.retired = true;
            stop(bus);
        }
    }
}

#[cfg(test)]
#[path = "../../tests/adaptive/ps2.rs"]
mod tests;
