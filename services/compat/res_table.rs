//! Classic, dense, single-package resources. All offsets below are
//! relative to their own enclosing object and lengths include the header.
#![forbid(unsafe_code)]
use super::{
    Error, LAYOUTS, NONE, Pool, Reader, Result, STRINGS, chunk, index, limit, require, u16le, u32le,
};

const ALL: usize = 32 + STRINGS + LAYOUTS;
const ORIENTATION: u32 = 0x80;
const PUBLIC: u32 = 0x40000000;
const CONFIG: usize = 64;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Kind {
    Id,
    String,
    Layout,
}
impl Kind {
    fn parse(s: &str) -> Result<Self> {
        match s {
            "id" => Ok(Self::Id),
            "string" => Ok(Self::String),
            "layout" => Ok(Self::Layout),
            _ => Err(Error::Unsupported),
        }
    }
    fn bound(self) -> usize {
        match self {
            Self::Id => 32,
            Self::String => STRINGS,
            Self::Layout => LAYOUTS,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Item {
    pub id: u32,
    kind: Kind,
    key: u32,
    pub default: u32,
    pub land: u32,
    flags: u16,
}
impl Item {
    const EMPTY: Self = Self {
        id: 0,
        kind: Kind::Id,
        key: NONE,
        default: NONE,
        land: NONE,
        flags: 0,
    };
}

pub(super) struct Table {
    global: Pool<64>,
    keys: Pool<64>,
    items: [Item; ALL],
    count: usize,
}

fn pool<const N: usize>(r: &mut Reader<'_>) -> Result<Pool<N>> {
    let (ty, s) = chunk(r, 28)?;
    require(ty == 1)?;
    Pool::plain(s)
}
fn key_name(s: &str) -> bool {
    (1..=64).contains(&s.len())
        && s.as_bytes()[0].is_ascii_lowercase()
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}
fn distinct<const N: usize>(pool: &Pool<N>) -> Result<()> {
    for n in 0..pool.count() as u32 {
        let s = pool.text(n)?;
        require(key_name(s))?;
        for prior in 0..n {
            require(pool.text(prior)? != s)?;
        }
    }
    Ok(())
}
fn package_name(data: &[u8], name: &str) -> Result<()> {
    let mut expected = name.encode_utf16();
    require(name.encode_utf16().count() < 128)?;
    for at in (12..268).step_by(2) {
        require(u16le(data, at)? == expected.next().unwrap_or(0))?;
    }
    Ok(())
}

impl Table {
    pub(super) fn values(&self, kind: Kind) -> impl Iterator<Item = Item> + '_ {
        self.items[..self.count]
            .iter()
            .copied()
            .filter(move |v| v.kind == kind)
    }
    pub(super) fn lookup(&self, kind: Kind, id: u32) -> Result<&str> {
        let item = self
            .values(kind)
            .find(|v| v.id == id)
            .ok_or(Error::Format)?;
        self.keys.text(item.key)
    }
    pub(super) fn text(&self, index: u32) -> Result<&str> {
        self.global.text(index)
    }
    pub(super) fn path(&self, item: Item, land: bool) -> Result<&str> {
        let path = self.text(if land { item.land } else { item.default })?;
        let prefix = if land {
            "res/layout-land/"
        } else {
            "res/layout/"
        };
        require(
            path.strip_prefix(prefix)
                .and_then(|p| p.strip_suffix(".xml"))
                == Some(self.keys.text(item.key)?),
        )?;
        Ok(path)
    }
    pub(super) fn parse(bytes: &[u8], name: &str) -> Result<Self> {
        let mut r = Reader(bytes);
        let (ty, root) = chunk(&mut r, 12)?;
        r.done()?;
        require(ty == 2 && index(root, 8)? == 1)?;
        let mut r = Reader(&root[12..]);
        let global = pool(&mut r)?;
        let (ty, p) = chunk(&mut r, 288)?;
        r.done()?;
        require(ty == 0x200 && index(p, 8)? == 0x7f && index(p, 284)? == 0)?;
        package_name(p, name)?;
        let mut r = Reader(&p[288..]);
        require(index(p, 268)? == p.len() - r.len())?;
        let types = pool::<3>(&mut r)?;
        require(index(p, 276)? == p.len() - r.len())?;
        let keys = pool::<64>(&mut r)?;
        require(index(p, 272)? <= types.count() && index(p, 280)? <= keys.count())?;
        distinct(&keys)?;
        distinct(&types)?;
        let mut table = Self {
            global,
            keys,
            items: [Item::EMPTY; ALL],
            count: 0,
        };
        let mut seen = [false; 3];
        // A type specification is followed by one default and at most
        // one landscape chunk, in either configuration order.
        for _ in 0..types.count() {
            let (ty, spec) = chunk(&mut r, 16)?;
            require(ty == 0x202 && spec[9..12] == [0; 3])?;
            let number = spec[8];
            let at = usize::from(number).checked_sub(1).ok_or(Error::Format)?;
            let kind = Kind::parse(types.text(at as u32)?)?;
            require(!seen[at])?;
            seen[at] = true;
            let n = index(spec, 12)?;
            limit((1..=kind.bound()).contains(&n) && n <= ALL - table.count)?;
            require(spec.len() == 16 + 4 * n)?;
            let first = table.count;
            let last = first + n;
            let entries = &mut table.items[first..last];
            for (i, item) in entries.iter_mut().enumerate() {
                item.id = 0x7f000000 | (u32::from(number) << 16) | i as u32;
                item.kind = kind;
            }
            let mut configs = [false; 2];
            for _ in 0..2 {
                if r.0.is_empty() || u16le(r.0, 0)? != 0x201 {
                    break;
                }
                let (ty, data) = chunk(&mut r, 20 + CONFIG)?;
                require(
                    ty == 0x201
                        && data[8] == number
                        && data[9..12] == [0; 3]
                        && index(data, 12)? == n,
                )?;
                let land = configuration(&data[20..20 + CONFIG])?;
                require(!configs[usize::from(land)] && (!land || kind != Kind::Id))?;
                configs[usize::from(land)] = true;
                populate(data, entries, land)?;
            }
            require(configs[0])?;
            let mut varied = false;
            for i in 0..n {
                let item = entries[i];
                let mask = u32le(spec, 16 + 4 * i)?;
                if mask & !(ORIENTATION | PUBLIC) != 0 {
                    return Err(Error::Unsupported);
                }
                require((mask & ORIENTATION != 0) == (item.land != NONE))?;
                varied |= item.land != NONE;
                require(item.default != NONE && !entries[..i].iter().any(|e| e.key == item.key))?;
                table.keys.text(item.key)?;
                if kind != Kind::Id {
                    table.global.text(item.default)?;
                    if item.land != NONE {
                        table.global.text(item.land)?;
                    }
                }
            }
            require(varied == configs[1])?;
            table.count = last;
        }
        r.done()?;
        Ok(table)
    }
}

fn configuration(bytes: &[u8]) -> Result<bool> {
    require(index(bytes, 0)? == CONFIG)?;
    if bytes[4..12]
        .iter()
        .chain(bytes[13..].iter())
        .any(|&v| v != 0)
    {
        return Err(Error::Unsupported);
    }
    match bytes[12] {
        0 => Ok(false),
        2 => Ok(true),
        _ => Err(Error::Unsupported),
    }
}
fn populate(data: &[u8], items: &mut [Item], land: bool) -> Result<()> {
    let base = 20 + CONFIG;
    let entries = index(data, 16)?;
    require(entries == base + 4 * items.len() && entries <= data.len())?;
    let data_len = data.len() - entries;
    require(data_len % 16 == 0 && data_len / 16 <= items.len())?;
    let mut visited = [false; 32];
    let mut count = 0;
    for (i, item) in items.iter_mut().enumerate() {
        let off = u32le(data, base + 4 * i)?;
        if off == NONE {
            continue;
        }
        let offset = off as usize;
        require(offset % 16 == 0 && offset < data_len && !visited[offset / 16])?;
        visited[offset / 16] = true;
        count += 1;
        let at = entries + offset;
        let flags = u16le(data, at + 2)?;
        let key = u32le(data, at + 4)?;
        require(
            u16le(data, at)? == 8
                && matches!(flags, 0 | 2)
                && key != NONE
                && u16le(data, at + 8)? == 8
                && data[at + 10] == 0,
        )?;
        if item.key != NONE {
            require(item.key == key && item.flags == flags)?;
        }
        item.key = key;
        item.flags = flags;
        let ty = data[at + 11];
        let value = u32le(data, at + 12)?;
        match item.kind {
            Kind::Id => require(ty == 0x12 && value == 0)?,
            _ => require(ty == 3 && value != NONE)?,
        }
        if land {
            item.land = value;
        } else {
            item.default = value;
        }
    }
    require(count > 0 && count * 16 == data_len)
}
