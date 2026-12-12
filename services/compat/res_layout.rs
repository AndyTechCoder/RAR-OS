//! The XML map is indexed by the name's position in the *local* pool.
//! Do not resolve an app reference, literal or raw spelling as another.
#![forbid(unsafe_code)]
use super::{
    Bundle, CONTROLS, Error, Extent, Kind, Layout, NONE, Pool, Reader, Result, Role, Table, URI,
    Value, Widget, chunk, limit, require, u16le, u32le,
};

type Names = Pool<96>;
const ATTRS: [(&str, u32); 6] = [
    ("id", 0x010100d0),
    ("layout_width", 0x010100f4),
    ("layout_height", 0x010100f5),
    ("orientation", 0x010100c4),
    ("text", 0x0101014f),
    ("hint", 0x01010150),
];

fn node<'a>(r: &mut Reader<'a>, expected: u16, fixed: bool) -> Result<&'a [u8]> {
    let (ty, n) = chunk(r, 16)?;
    require(ty == expected && u32le(n, 12)? == NONE && n.len() >= 24 && (!fixed || n.len() == 24))?;
    Ok(n)
}

struct Attribute<'a> {
    name: &'a str,
    raw: Option<&'a str>,
    ty: u8,
    data: u32,
}
impl<'a> Attribute<'a> {
    fn read(pool: &'a Names, ns: u32, bytes: &[u8]) -> Result<Self> {
        require(u32le(bytes, 0)? == ns && u16le(bytes, 12)? == 8 && bytes[14] == 0)?;
        let key = u32le(bytes, 4)?;
        require((key as usize) < pool.mapped().len())?;
        let raw = u32le(bytes, 8)?;
        Ok(Self {
            name: pool.text(key)?,
            raw: if raw == NONE {
                None
            } else {
                Some(pool.text(raw)?)
            },
            ty: bytes[15],
            data: u32le(bytes, 16)?,
        })
    }
    fn reference(&self, table: &Table, kind: Kind) -> Result<u32> {
        require(self.ty == 1)?;
        let name = table.lookup(kind, self.data)?;
        if let Some(raw) = self.raw {
            let reference = match kind {
                Kind::Id => raw
                    .strip_prefix("@id/")
                    .or_else(|| raw.strip_prefix("@+id/")),
                Kind::String => raw.strip_prefix("@string/"),
                Kind::Layout => return Err(Error::Unsupported),
            };
            require(reference == Some(name))?;
        }
        Ok(self.data)
    }
    fn content(&self, pool: &Names, table: &Table, out: &mut Bundle, hint: bool) -> Result<Value> {
        let value = match self.ty {
            1 => Value::String(self.reference(table, Kind::String)?),
            3 => {
                let s = pool.text(self.data)?;
                require(self.raw.is_none_or(|raw| raw == s))?;
                Value::Inline(out.intern(s)?)
            }
            _ => return Err(Error::Format),
        };
        // Even a currently unselected configuration must fit the
        // semantic control. Resolve against both string configurations.
        for land in [false, true] {
            let text = out.resolve(value, land)?;
            limit(text.len() <= if hint { 128 } else { 384 })?;
        }
        Ok(value)
    }
    fn enumeration(&self, choices: [(&str, i32); 2]) -> Result<bool> {
        require(matches!(self.ty, 0x10 | 0x11))?;
        let pos = choices
            .iter()
            .position(|&(_, v)| v == self.data as i32)
            .ok_or(Error::Unsupported)?;
        require(self.raw.is_none_or(|r| r == choices[pos].0))?;
        Ok(pos == 1)
    }
    fn extent(&self) -> Result<Extent> {
        Ok(
            if self.enumeration([("match_parent", -1), ("wrap_content", -2)])? {
                Extent::Wrap
            } else {
                Extent::Fill
            },
        )
    }
}

fn element(
    pool: &Names,
    table: &Table,
    out: &mut Bundle,
    ns: u32,
    tag: u32,
    n: &[u8],
    root: bool,
) -> Result<Widget> {
    let role = match (root, pool.text(tag)?) {
        (true, "LinearLayout") => Role::Row,
        (false, "TextView") => Role::Label,
        (false, "EditText") => Role::Edit,
        (false, "Button") => Role::Button,
        (false, "ProgressBar") => Role::Busy,
        _ => return Err(Error::Unsupported),
    };
    let mut w = Widget {
        role,
        ..Widget::EMPTY
    };
    let count = usize::from(u16le(n, 28)?);
    let special = usize::from(u16le(n, 30)?);
    require(
        u32le(n, 16)? == NONE
            && u16le(n, 24)? == 20
            && u16le(n, 26)? == 20
            && u32le(n, 32)? == 0
            && count <= ATTRS.len()
            && n.len() == 36 + 20 * count,
    )?;
    let mut seen = [false; 6];
    let mut index = 0;
    for (i, bytes) in n[36..].chunks_exact(20).enumerate() {
        let a = Attribute::read(pool, ns, bytes)?;
        let which = ATTRS
            .iter()
            .position(|&(k, _)| a.name == k)
            .ok_or(Error::Unsupported)?;
        require(!seen[which])?;
        seen[which] = true;
        match a.name {
            "id" => {
                w.id = a.reference(table, Kind::Id)? as i32;
                index = i + 1;
            }
            "layout_width" => w.width = a.extent()?,
            "layout_height" => w.height = a.extent()?,
            "orientation" if root => {
                if a.enumeration([("horizontal", 0), ("vertical", 1)])? {
                    w.role = Role::Column;
                }
            }
            "text" if matches!(role, Role::Label | Role::Button | Role::Edit) => {
                w.text = a.content(pool, table, out, false)?;
            }
            "hint" if role == Role::Edit => {
                w.hint = a.content(pool, table, out, true)?;
            }
            _ => return Err(Error::Unsupported),
        }
    }
    require((special == 0 || special == index) && seen[1] && seen[2])?;
    require(!matches!(role, Role::Button | Role::Edit) || w.id > 0)?;
    Ok(w)
}
fn end(r: &mut Reader<'_>, tag: u32) -> Result<()> {
    let n = node(r, 0x103, true)?;
    require(u32le(n, 16)? == NONE && u32le(n, 20)? == tag)
}
pub(super) fn parse(
    table: &Table,
    out: &mut Bundle,
    xml: &[u8],
    id: u32,
    land: bool,
) -> Result<Layout> {
    let mut all = Reader(xml);
    let (kind, outer) = chunk(&mut all, 8)?;
    require(kind == 3)?;
    all.done()?;
    let mut r = Reader(&outer[8..]);
    let (kind, strings) = chunk(&mut r, 28)?;
    require(kind == 1)?;
    let (kind, map) = chunk(&mut r, 8)?;
    require(kind == 0x180)?;
    let pool = Names::decode(strings, map)?;
    for (i, &id) in pool.mapped().iter().enumerate() {
        let name = pool.text(i as u32)?;
        let expected = ATTRS
            .iter()
            .find(|&&(key, _)| name == key)
            .ok_or(Error::Unsupported)?;
        require(id == expected.1)?;
    }
    let ns = node(&mut r, 0x100, true)?;
    let prefix = u32le(ns, 16)?;
    let uri = u32le(ns, 20)?;
    let label = pool.text(prefix)?;
    require(
        !label.is_empty()
            && !matches!(label, "xml" | "xmlns")
            && (label.as_bytes()[0].is_ascii_alphabetic() || label.starts_with('_'))
            && label
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
            && pool.text(uri)? == URI,
    )?;
    let mut layout = Layout {
        id,
        land,
        ..Layout::EMPTY
    };
    let root = node(&mut r, 0x102, false)?;
    let name = u32le(root, 20)?;
    layout.specs[0] = element(&pool, table, out, uri, name, root, true)?;
    layout.count = 1;
    while u16le(r.0, 0)? == 0x102 {
        limit(layout.count < CONTROLS)?;
        let child = node(&mut r, 0x102, false)?;
        let tag = u32le(child, 20)?;
        let spec = element(&pool, table, out, uri, tag, child, false)?;
        require(spec.id < 0 || !layout.widgets().iter().any(|w| w.id == spec.id))?;
        layout.specs[layout.count] = spec;
        layout.count += 1;
        end(&mut r, tag)?;
    }
    require(layout.count > 1)?;
    end(&mut r, name)?;
    let close = node(&mut r, 0x101, true)?;
    require(u32le(close, 16)? == prefix && u32le(close, 20)? == uri)?;
    r.done()?;
    Ok(layout)
}
