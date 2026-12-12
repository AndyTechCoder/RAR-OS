//! Exercise the actual negotiation, ring setup, DMA ownership transfer
//! and reset paths against a byte-addressed simulator with no MMIO.
use super::super::{keymap::MAP, report::Report};
use super::*;
const DISK: u64 = MMIO + 31 * 512;
const KEY: u64 = MMIO + 30 * 512;
const MOUSE: u64 = MMIO + 29 * 512;

struct Model {
    mem: Vec<u8>,
    reads: usize,
    writes: usize,
    fences: usize,
    corrupt: u8,
    last_write: usize,
}
impl Model {
    fn new() -> Self {
        let mut m = Self {
            mem: vec![0; 0xc000],
            reads: 0,
            writes: 0,
            fences: 0,
            corrupt: 0,
            last_write: 0,
        };
        for p in (MMIO..END_MMIO).step_by(512) {
            for (offset, v) in [
                (0, 0x74726976),
                (4, 2),
                (12, 0x554d4551),
                (16, 1),
                (0x34, 64),
            ] {
                m.set(p + offset, v);
            }
        }
        for (p, kind) in [(DISK, 2), (KEY, 18), (MOUSE, 18)] {
            m.set(p + 8, kind);
        }
        m.mem[0x4000..].fill(0xcc);
        m
    }
    fn region(&mut self, p: u64, w: usize) -> &mut [u8] {
        let end = p + w as u64;
        let offset = if p >= DMA && end <= END_DMA {
            p - DMA + 0x4000
        } else {
            assert!(p >= MMIO && end <= END_MMIO);
            p - MMIO
        } as usize;
        &mut self.mem[offset..offset + w]
    }
    fn set(&mut self, p: u64, v: u32) {
        self.region(p, 4).copy_from_slice(&v.to_le_bytes());
    }
    fn get(&mut self, p: u64) -> u32 {
        u32::from_le_bytes(self.region(p, 4).try_into().unwrap())
    }
    fn data(&mut self, p: u64, w: usize) -> &mut [u8] {
        assert!((DMA..END_DMA).contains(&p));
        assert_eq!(p as usize % w, 0);
        self.region(p, w)
    }
    fn complete(&mut self, base: u64, id: u32, len: u32, event: u64) {
        let n = self.r16(base + USED + 2);
        let slot = u64::from(n % DEPTH);
        let p = base + USED + 4 + 8 * slot;
        if id < 32 {
            self.region(base + DATA + 8 * u64::from(id), 8)
                .copy_from_slice(&event.to_le_bytes());
        }
        self.set(p, id);
        self.set(p + 4, len);
        self.region(base + USED + 2, 2)
            .copy_from_slice(&n.wrapping_add(1).to_le_bytes());
    }
}
impl Bus for Model {
    fn r8(&mut self, p: u64) -> u8 {
        let base = p & !511;
        assert!([KEY, MOUSE].contains(&base));
        assert_eq!(self.region(base + 0x100, 1), [0x11]);
        let sub = self.region(base + 0x101, 1)[0];
        let n = p - base;
        let device = if self.corrupt == 3 { KEY } else { base };
        if n == 0x102 {
            if self.corrupt == 1 {
                return 129;
            }
            if self.corrupt == 2 {
                self.set(base + 0xfc, 1);
            }
            return match (device, sub) {
                (KEY, 1) => 14,
                (MOUSE, 1) => 35,
                (MOUSE, 2) => 1,
                _ => 0,
            };
        }
        assert!(n >= 0x108);
        let i = n - 0x108;
        match (device, sub, i) {
            (KEY, 1, 0..=13) => MAP
                .iter()
                .filter(|e| u64::from(e.0 / 8) == i)
                .fold(0, |v, k| v | (1 << (k.0 % 8))),
            (MOUSE, 1, 34) => 1,
            (MOUSE, 1, 0..=33) => 0,
            (MOUSE, 2, 0) => 3,
            _ => panic!("capability extent"),
        }
    }
    fn r16(&mut self, p: u64) -> u16 {
        u16::from_le_bytes(self.data(p, 2).try_into().unwrap())
    }
    fn r32(&mut self, p: u64) -> u32 {
        assert_eq!(p % 4, 0);
        self.reads += 1;
        self.get(p)
    }
    fn r64(&mut self, p: u64) -> u64 {
        u64::from_le_bytes(self.data(p, 8).try_into().unwrap())
    }
    fn w8(&mut self, p: u64, v: u8) {
        assert!([KEY, MOUSE].contains(&(p & !511)) && matches!(p % 512, 0x100 | 0x101));
        self.region(p, 1)[0] = v;
    }
    fn w16(&mut self, p: u64, v: u16) {
        if matches!((p - DMA) % 0x4000, 0x1002) {
            assert!(self.fences > self.last_write, "publish before barrier");
        }
        self.last_write = self.fences;
        self.data(p, 2).copy_from_slice(&v.to_le_bytes());
    }
    fn w32(&mut self, p: u64, v: u32) {
        self.writes += 1;
        if p >= DMA {
            self.data(p, 4).copy_from_slice(&v.to_le_bytes());
            return;
        }
        let m = p & !511;
        assert!([KEY, MOUSE].contains(&m));
        match p - m {
            0x14 => assert_eq!(v, 1),
            0x20 => assert_eq!(v, self.get(m + 0x24)),
            0x24 => assert!(v <= 1),
            0x30 => assert_eq!(v, 0),
            0x38 => assert_eq!(v, 32),
            0x44 => assert_eq!(v, 1),
            0x50 => {
                assert_eq!(v, 0);
                assert_eq!(self.get(m + 0x70), 15);
            }
            0x64 => {
                assert_eq!(v, 1);
                self.set(m + 0x60, 0);
            }
            0x70 => {
                if self.corrupt == 4 && v == 0 {
                    self.set(p, 64);
                    return;
                }
                if self.corrupt == 5 && v == 11 {
                    return;
                }
                let prev = self.get(p);
                assert!(v == 0 || matches!((prev, v), (0, 1) | (1, 3) | (3, 11) | (11, 15)));
                if v == 15 {
                    assert_eq!(self.get(m + 0x44), 1);
                }
            }
            0x80 | 0x90 | 0xa0 => assert!((DMA..END_DMA).contains(&u64::from(v))),
            0x84 | 0x94 | 0xa4 => assert_eq!(v, 0),
            _ => panic!("write outside selected registers"),
        }
        self.set(p, v);
    }
    fn w64(&mut self, p: u64, v: u64) {
        self.last_write = self.fences;
        self.data(p, 8).copy_from_slice(&v.to_le_bytes());
    }
    fn fence(&mut self) {
        self.fences += 1;
    }
}

#[test]
fn two_independent_queues_round_robin_and_single_use() {
    let mut io = Model::new();
    let mut pair = Pair::new();
    pair.start(&mut io).unwrap();
    for (m, base) in [(KEY, DMA), (MOUSE, DMA + 0x4000)] {
        assert_eq!(io.get(m + 0x80) as u64, base);
        assert_eq!(io.get(m + 0x90) as u64, base + AVAIL);
        assert_eq!(io.get(m + 0xa0) as u64, base + USED);
        assert_eq!(io.r16(base + AVAIL), 1);
        assert_eq!(io.r16(base + AVAIL + 2), 32);
        assert_eq!(io.r16(base + USED + 2), 0);
        for id in 0..32 {
            assert_eq!(io.r64(base + 16 * id), base + DATA + 8 * id);
            assert_eq!(io.get(base + 16 * id + 8), 8);
            assert_eq!(io.get(base + 16 * id + 12), 2);
            assert_eq!(io.r16(base + AVAIL + 4 + 2 * id), id as u16);
        }
        io.set(m + 0x60, 1);
    }
    io.complete(DMA, 31, 8, 0x00000001_001e_0001);
    io.complete(DMA, 13, 8, 0);
    io.complete(DMA + 0x4000, 8, 8, 0xfffffff9_0001_0002);
    io.complete(DMA + 0x4000, 2, 8, 0);
    let mut ready = Batch::new();
    pair.poll(&mut io, 3, &mut ready).unwrap();
    assert_eq!(
        ready.pop(),
        Some(Report::Key {
            code: b'a',
            down: true
        })
    );
    assert_eq!(io.r16(DMA + AVAIL + 2), 34);
    assert_eq!(io.r16(DMA + AVAIL + 4), 31);
    assert_eq!(io.r16(DMA + AVAIL + 6), 13);
    assert_eq!(io.r64(DMA + DATA + 31 * 8), 0);
    assert_eq!(io.get(KEY + 0x60), 0);
    pair.poll(&mut io, 3, &mut ready).unwrap();
    assert_eq!(
        ready.pop(),
        Some(Report::Pointer {
            dx: 0,
            dy: -7,
            left: false
        })
    );
    assert_eq!(io.get(MOUSE + 0x60), 0);
    pair.poll(&mut io, 4, &mut ready).unwrap();
    assert_eq!(ready.pop(), None);
    pair.stop(&mut io);
    assert_eq!(io.get(MOUSE + 0x70) | io.get(KEY + 0x70), 0);
    assert_eq!(pair.start(&mut io), None);
    let count = io.reads;
    assert_eq!(pair.poll(&mut io, 4, &mut ready), None);
    assert_eq!(io.reads, count);
}

#[test]
fn missing_duplicate_or_wrong_inventory_is_read_only() {
    for (addr, word) in [
        (KEY, 0),
        (KEY + 4, 1),
        (KEY + 8, 0),
        (KEY + 12, 0),
        (DISK + 8, 0),
        (MMIO + 8, 18),
        (MMIO + 8, 2),
        (MMIO + 8, 1),
    ] {
        let mut io = Model::new();
        io.set(addr, word);
        let mut pair = Pair::new();
        assert_eq!(pair.start(&mut io), None);
        pair.stop(&mut io);
        assert_eq!(io.writes, 0);
    }
}
#[test]
fn partial_setup_retires_both_devices_and_reset_is_bounded() {
    for corrupt in 1..=8 {
        let mut io = Model::new();
        io.corrupt = corrupt;
        match corrupt {
            6 => io.set(KEY + 0x10, 0),
            7 => io.set(KEY + 0x34, 31),
            8 => io.set(KEY + 0x44, 1),
            _ => (),
        }
        let mut pair = Pair::new();
        assert_eq!(pair.start(&mut io), None);
        pair.stop(&mut io);
        assert_eq!(pair.start(&mut io), None);
        if corrupt != 4 {
            assert_eq!(io.get(KEY + 0x70) | io.get(MOUSE + 0x70), 0);
        }
        assert!(io.reads < 512);
    }
}
#[test]
fn config_error_lost_ownership_and_overrun_never_publish() {
    for fail in 0..10 {
        let mut io = Model::new();
        let mut pair = Pair::new();
        pair.start(&mut io).unwrap();
        io.complete(DMA, 6, 8, 0x00000001_001e_0001);
        match fail {
            0 => io.complete(DMA, 6, 8, 0),
            1 => io.complete(DMA, u32::MAX, 8, 0),
            2 => io.complete(DMA, 5, 7, 0),
            3 => io.set(KEY + 0x70, 79),
            4 => io.set(KEY + 0x60, 2),
            5 => io.set(KEY + 0xfc, 9),
            6 => io.set(MOUSE + 0x70, 143),
            7 => io.set(KEY + 0x44, 0),
            8 => {
                io.complete(DMA, 5, 8, 0);
                io.complete(DMA, 7, 9, 0);
            }
            _ => io.set(DMA + USED, 33 << 16),
        }
        let mut b = Batch::new();
        assert_eq!(pair.poll(&mut io, 1, &mut b), None);
        assert_eq!(b.pop(), None);
        assert_eq!(io.r16(DMA + AVAIL + 2), 32);
        pair.stop(&mut io);
    }
}

#[test]
fn descriptor_sequence_wraps_while_events_are_live() {
    let mut io = Model::new();
    let mut pair = Pair::new();
    pair.start(&mut io).unwrap();
    let mut b = Batch::new();
    for i in 0..2049 {
        for id in 0..32 {
            let data = if id % 2 == 0 { 0x00000001_0010_0001 } else { 0 };
            io.complete(DMA, id, 8, data);
        }
        pair.poll(&mut io, i, &mut b).unwrap();
        for _ in 0..16 {
            assert_eq!(
                b.pop(),
                Some(Report::Key {
                    code: b'q',
                    down: true
                })
            );
        }
        assert!(b.pop().is_none());
    }
    assert_eq!(io.r16(DMA + USED + 2), 32);
    assert_eq!(io.r16(DMA + AVAIL + 2), 64);
}
