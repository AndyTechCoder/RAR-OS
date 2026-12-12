//! Fixed MMIO and DMA leaf for two trusted coherent virtual devices.
//! CPU runs at EL1 with IRQs masked. Each task root has the same secure
//! mappings. These addresses have no EL0 alias and are never reclaimed.
use super::shared::virt_seat::{Bus, DMA, END_DMA, END_MMIO, MMIO};
use core::arch::asm;
pub struct Ports;
const _: () = assert!(MMIO == super::virt::BLOCK && DMA >= super::virt_net::END);

fn check(p: u64, width: u64) {
    assert!(
        p % width == 0
            && ((MMIO..=END_MMIO - width).contains(&p) || (DMA..=END_DMA - width).contains(&p))
    );
}

// SAFETY: each volatile access is naturally aligned and contained in a
// mapped range checked immediately before use. No Rust reference, typed
// slice or caller-controlled address is ever formed for these pages.
// Queue ownership changes only via the ordered used/available indices.
impl Bus for Ports {
    fn r8(&mut self, p: u64) -> u8 {
        check(p, 1);
        unsafe { (p as *const u8).read_volatile() }
    }
    fn r16(&mut self, p: u64) -> u16 {
        check(p, 2);
        unsafe { (p as *const u16).read_volatile() }
    }
    fn r32(&mut self, p: u64) -> u32 {
        check(p, 4);
        unsafe { (p as *const u32).read_volatile() }
    }
    fn r64(&mut self, p: u64) -> u64 {
        check(p, 8);
        unsafe { (p as *const u64).read_volatile() }
    }
    fn w8(&mut self, p: u64, v: u8) {
        check(p, 1);
        unsafe { (p as *mut u8).write_volatile(v) }
    }
    fn w16(&mut self, p: u64, v: u16) {
        check(p, 2);
        unsafe { (p as *mut u16).write_volatile(v) }
    }
    fn w32(&mut self, p: u64, v: u32) {
        check(p, 4);
        unsafe { (p as *mut u32).write_volatile(v) }
    }
    fn w64(&mut self, p: u64, v: u64) {
        check(p, 8);
        unsafe { (p as *mut u64).write_volatile(v) }
    }
    fn fence(&mut self) {
        unsafe {
            asm!("dmb sy", options(nostack));
        }
    }
}
