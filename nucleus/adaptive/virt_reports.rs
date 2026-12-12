//! No MMIO in this module. Bound every completion before computing a
//! buffer offset and only deliver reports that have a SYN_REPORT.
#![forbid(unsafe_code)]
use super::{
    keymap::MAP,
    report::Report,
    seat_gate::{Batch, CAPACITY},
};

pub const DEPTH: u16 = 32;
const _: () = assert!(DEPTH as usize == CAPACITY && DEPTH as usize == u32::BITS as usize);
const BTN_LEFT: u16 = 0x110;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Device {
    Keyboard,
    Mouse,
}

fn has(field: &[u8], bit: u16) -> bool {
    field
        .get(usize::from(bit / 8))
        .is_some_and(|value| value & (1 << (bit & 7)) != 0)
}

pub fn identify(keys: &[u8], relative: &[u8], absolute: &[u8]) -> Option<Device> {
    if [keys, relative, absolute].iter().any(|s| s.len() > 128) || absolute.iter().any(|&v| v != 0)
    {
        return None;
    }
    let left = has(keys, BTN_LEFT);
    let x = has(relative, 0);
    let y = has(relative, 1);
    if left && x && y && MAP.iter().all(|&(v, _, _)| !has(keys, v)) {
        return Some(Device::Mouse);
    }
    if !left && !x && !y && MAP.iter().all(|&(v, _, _)| has(keys, v)) {
        return Some(Device::Keyboard);
    }
    None
}

// Every outstanding descriptor is available at the start of a drain.
// Hold the entire batch until all entries have passed, then reoffer them.
pub struct Drain {
    cursor: u16,
    end: u16,
    held: u32,
}
impl Drain {
    pub fn begin(cursor: u16, end: u16) -> Option<Self> {
        (end.wrapping_sub(cursor) <= DEPTH).then_some(Self {
            cursor,
            end,
            held: 0,
        })
    }
    pub fn slot(&self) -> Option<u16> {
        (self.cursor != self.end).then_some(self.cursor % DEPTH)
    }
    pub fn take(&mut self, id: u32, length: u32) -> Option<u16> {
        if self.cursor == self.end || id >= u32::from(DEPTH) || length != 8 {
            return None;
        }
        let bit = 1 << id;
        if self.held & bit != 0 {
            return None;
        }
        self.held |= bit;
        self.cursor = self.cursor.wrapping_add(1);
        Some(id as u16)
    }
}

pub struct Decoder {
    device: Device,
    deadline: u64,
    changes: u16,
    keys: Batch,
    movement: [i16; 2],
    left: bool,
    button: Option<bool>,
}
impl Decoder {
    pub const fn new(device: Device) -> Self {
        Self {
            device,
            deadline: 0,
            changes: 0,
            keys: Batch::new(),
            movement: [0, 0],
            left: false,
            button: None,
        }
    }
    pub fn valid(&self, now: u64) -> bool {
        self.changes == 0 || now < self.deadline
    }

    pub fn receive(&mut self, now: u64, event: u64, ready: &mut Batch) -> Option<()> {
        if !self.valid(now) {
            return None;
        }
        let kind = event as u16;
        let code = (event >> 16) as u16;
        let value = (event >> 32) as i32;
        if kind == 0 {
            if code != 0 || value != 0 {
                return None;
            }
            if self.changes > 0 {
                match self.device {
                    Device::Keyboard => {
                        while let Some(key) = self.keys.pop() {
                            ready.push(key)?;
                        }
                    }
                    Device::Mouse => {
                        if let Some(new) = self.button.take() {
                            self.left = new;
                        }
                        let [dx, dy] = self.movement;
                        ready.push(Report::Pointer {
                            dx,
                            dy,
                            left: self.left,
                        })?;
                        self.movement = [0; 2];
                    }
                }
                self.changes = 0;
                self.deadline = 0;
            }
            return Some(());
        }
        if self.changes >= DEPTH {
            return None;
        }
        if self.changes == 0 {
            self.deadline = now.checked_add(25)?;
        }
        self.changes += 1;
        match (self.device, kind, code, value) {
            (Device::Keyboard, 1, k, 0..=2) => {
                let &(_, _, symbol) = MAP.iter().find(|entry| entry.0 == k)?;
                // Repeats cannot reassert a held key or cause new text.
                if value != 2 {
                    self.keys.push(Report::Key {
                        code: symbol,
                        down: value == 1,
                    })?;
                }
            }
            (Device::Mouse, 1, BTN_LEFT, 0 | 1) if self.button.is_none() => {
                self.button = Some(value == 1);
            }
            (Device::Mouse, 2, 0 | 1, -255..=255) => {
                let v = &mut self.movement[usize::from(code)];
                let next = v.checked_add(value as i16)?;
                if next.unsigned_abs() > 255 {
                    return None;
                }
                *v = next;
            }
            _ => return None,
        }
        Some(())
    }
}

#[cfg(test)]
#[path = "../../tests/adaptive/virt_reports.rs"]
mod tests;
