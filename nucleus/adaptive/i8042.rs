//! The only ports used by the set 2 / auxiliary profile on the q35 board.
use super::shared::ps2;
use crate::{input, out};

pub struct Ports;

impl Ports {
    pub fn interrupts_masked(&self) -> bool {
        // SAFETY: read the existing master and slave PIC masks. No changes
        // to interrupt configuration. CPU is in the non-nesting trap path.
        unsafe { input(0x21) & 2 != 0 && input(0xa1) & 16 != 0 }
    }
}

// SAFETY: the gate invokes ps2 only on this virtual board with IF clear.
// Ports are constants. The command register accepts no output-port writes,
// CPU control or host values. Reads follow status checks. This is PIO only.
impl ps2::Bus for Ports {
    fn status(&mut self) -> u8 {
        unsafe { input(0x64) }
    }
    fn read(&mut self) -> u8 {
        unsafe { input(0x60) }
    }
    fn command(&mut self, value: u8) {
        if matches!(value, 0x20 | 0x60 | 0xad | 0xae | 0xa7 | 0xa8 | 0xd4) {
            unsafe {
                out(0x64, value);
            }
        }
    }
    fn write(&mut self, value: u8) {
        unsafe {
            out(0x60, value);
        }
    }
}
