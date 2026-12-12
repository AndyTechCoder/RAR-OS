//! Compiled application resources. Parse the entire signed set once.
//! The runtime stores only bounded, typed layouts and validated strings.
//! These IDs have no relationship to input handles or service rights.
#![forbid(unsafe_code)]
use super::{
    Error, Result,
    archive::Archive,
    limit,
    manifest::{Manifest, NONE, Pool, URI, chunk},
    read::{Reader, index, u16le, u32le},
    require,
    view::{CONTROLS, Role, legible},
};

#[path = "res_layout.rs"]
mod layout;
#[path = "res_table.rs"]
mod table;
use table::{Kind, Table};

const LIMIT: usize = 16 * 1024;
const STRINGS: usize = 24;
const LAYOUTS: usize = 4;
const BYTES: usize = 4096;

#[derive(Clone, Copy, Default, Debug, Eq, PartialEq)]
pub struct Literal {
    start: u16,
    size: u16,
}
#[derive(Clone, Copy, Default, Debug, Eq, PartialEq)]
pub enum Value {
    #[default]
    Empty,
    Inline(Literal),
    String(u32),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Extent {
    Fill,
    Wrap,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Widget {
    pub id: i32,
    pub role: Role,
    pub width: Extent,
    pub height: Extent,
    pub text: Value,
    pub hint: Value,
}
impl Widget {
    const EMPTY: Self = Self {
        id: -1,
        role: Role::Label,
        width: Extent::Wrap,
        height: Extent::Wrap,
        text: Value::Empty,
        hint: Value::Empty,
    };
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Layout {
    id: u32,
    land: bool,
    specs: [Widget; CONTROLS],
    count: usize,
}
impl Layout {
    const EMPTY: Self = Self {
        id: 0,
        land: false,
        specs: [Widget::EMPTY; CONTROLS],
        count: 0,
    };
    pub fn widgets(&self) -> &[Widget] {
        &self.specs[..self.count]
    }
    // The reflow contract is intentionally stricter than a relaunch.
    // Each node keeps its role and ordinal so references stay live.
    fn corresponds(&self, other: &Self) -> bool {
        self.count == other.count
            && self
                .widgets()
                .iter()
                .zip(other.widgets())
                .enumerate()
                .all(|(i, (l, r))| l.id == r.id && (i == 0 || l.role == r.role))
    }
}

#[derive(Clone, Copy, Default)]
struct StringResource {
    id: u32,
    default: Literal,
    land: Option<Literal>,
}
pub struct Bundle {
    content: [u8; BYTES],
    used: usize,
    layouts: [Layout; LAYOUTS * 2],
    total: usize,
    strings: [StringResource; STRINGS],
    count: usize,
    progress: bool,
}
impl Bundle {
    const EMPTY: Self = Self {
        content: [0; BYTES],
        used: 0,
        layouts: [Layout::EMPTY; LAYOUTS * 2],
        total: 0,
        strings: [StringResource {
            id: 0,
            default: Literal { start: 0, size: 0 },
            land: None,
        }; STRINGS],
        count: 0,
        progress: false,
    };
    fn intern(&mut self, v: &str) -> Result<Literal> {
        require(legible(v))?;
        limit(v.len() <= BYTES - self.used)?;
        let start = self.used;
        self.used += v.len();
        self.content[start..self.used].copy_from_slice(v.as_bytes());
        Ok(Literal {
            start: start as u16,
            size: v.len() as u16,
        })
    }
    fn text(&self, s: Literal) -> Result<&str> {
        let at = usize::from(s.start);
        let end = at + usize::from(s.size);
        let bytes = self.content[..self.used]
            .get(at..end)
            .ok_or(Error::Bounds)?;
        core::str::from_utf8(bytes).map_err(|_| Error::Format)
    }
    fn string(&self, id: u32, land: bool) -> Result<&str> {
        let value = self.strings[..self.count]
            .iter()
            .find(|entry| entry.id == id)
            .ok_or(Error::Execute)?;
        self.text(if land {
            value.land.unwrap_or(value.default)
        } else {
            value.default
        })
    }
    pub fn resolve(&self, value: Value, land: bool) -> Result<&str> {
        match value {
            Value::Empty => Ok(""),
            Value::Inline(s) => self.text(s),
            Value::String(id) => self.string(id, land),
        }
    }
    pub fn layout(&self, id: u32, land: bool) -> Result<&Layout> {
        self.layouts[..self.total]
            .iter()
            .rev()
            .find(|l| l.id == id && (!l.land || land))
            .ok_or(Error::Execute)
    }
    pub(crate) fn variants(&self) -> &[Layout] {
        &self.layouts[..self.total]
    }
    pub fn requires_original(&self) -> bool {
        self.progress
    }
    pub fn decode(
        archive: &Archive<'_>,
        manifest: &Manifest,
        scratch: &mut [u8],
    ) -> Result<Option<Self>> {
        let paths = archive.paths().filter(|p| p.starts_with("res/")).count();
        if !archive.paths().any(|p| p == "resources.arsc") {
            require(paths == 0)?;
            return Ok(None);
        }
        if manifest.target != 28 {
            return Err(Error::Unsupported);
        }
        limit(archive.source().len() <= LIMIT)?;
        let raw = archive.resource_table()?;
        limit(raw.len() <= LIMIT)?;
        let table = Table::parse(raw, manifest.package.as_str())?;
        let mut bundle = Self::EMPTY;
        let mut remaining = LIMIT - raw.len();
        // All strings must be linked before resolving any layout attribute.
        for item in table.values(Kind::String) {
            limit(bundle.count < STRINGS)?;
            let default = bundle.intern(table.text(item.default)?)?;
            let land = if item.land != NONE {
                Some(bundle.intern(table.text(item.land)?)?)
            } else {
                None
            };
            bundle.strings[bundle.count] = StringResource {
                id: item.id,
                default,
                land,
            };
            bundle.count += 1;
        }
        for item in table.values(Kind::Layout) {
            for (land, value) in [(false, item.default), (true, item.land)] {
                if value == NONE {
                    continue;
                }
                let path = table.path(item, land)?;
                limit(bundle.total < bundle.layouts.len())?;
                let len = archive.size(path)?;
                limit(len <= remaining)?;
                remaining -= len;
                let xml = archive.extract(path, scratch)?;
                let current = layout::parse(&table, &mut bundle, xml, item.id, land)?;
                if land {
                    require(current.corresponds(bundle.layout(item.id, false)?))?;
                }
                bundle.progress |= current
                    .widgets()
                    .iter()
                    .any(|w| matches!(w.role, Role::Progress | Role::Busy));
                bundle.layouts[bundle.total] = current;
                bundle.total += 1;
            }
        }
        // Each path was derived from a unique, verified resource name.
        // Exact cardinality therefore also detects stray XML and assets.
        require(bundle.total > 0 && bundle.total == paths)?;
        Ok(Some(bundle))
    }
}
