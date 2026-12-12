//! A single launcher and optional private activity in binary XML. No resource code,
//! application callback, alias expansion or implicit permission granting.
#![forbid(unsafe_code)]
use super::{
    Error, Result, Rights, Text, limit,
    read::{Reader, index, u16le, u32le},
    require,
};

pub(crate) const NONE: u32 = u32::MAX;
pub(crate) const URI: &str = "http://schemas.android.com/apk/res/android";
const STRINGS: usize = 256;
type Name = Text<256>;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Manifest {
    pub package: Name,
    pub descriptor: Name,
    pub detail: Option<Name>,
    pub label: Name,
    pub version: u32,
    pub minimum: u32,
    pub target: u32,
    pub request: Rights,
}

fn length8(r: &mut Reader<'_>) -> Result<usize> {
    let a = r.byte()?;
    if a < 128 {
        return Ok(a.into());
    }
    let total = usize::from(a & 127) * 256 + usize::from(r.byte()?);
    require(total >= 128)?;
    Ok(total)
}
fn string(bytes: &[u8], utf8: bool) -> Result<(Name, usize)> {
    let mut r = Reader(bytes);
    let text = if utf8 {
        let units = length8(&mut r)?;
        let n = length8(&mut r)?;
        limit(n <= 256)?;
        let s = core::str::from_utf8(r.take(n)?).map_err(|_| Error::Format)?;
        require(s.encode_utf16().count() == units && r.byte()? == 0)?;
        Name::new(s)?
    } else {
        let units = usize::from(u16le(r.take(2)?, 0)?);
        limit(units <= 256)?;
        let mut text = Name::EMPTY;
        let chars = r
            .take(2 * units)?
            .chunks_exact(2)
            .map(|v| u16::from_le_bytes([v[0], v[1]]));
        for c in char::decode_utf16(chars) {
            let c = c.map_err(|_| Error::Format)?;
            text.push(c.encode_utf8(&mut [0; 4]))?;
        }
        require(r.take(2)? == [0, 0])?;
        text
    };
    require(!text.as_str().chars().any(char::is_control))?;
    Ok((text, bytes.len() - r.len()))
}

pub(crate) struct Pool<const N: usize = STRINGS> {
    values: [Name; N],
    count: usize,
    ids: [u32; N],
    mapped: usize,
}
impl<const N: usize> Pool<N> {
    pub(crate) fn plain(data: &[u8]) -> Result<Self> {
        let count = index(data, 8)?;
        let flags = u32le(data, 16)?;
        let start = index(data, 20)?;
        limit((1..=N).contains(&count))?;
        require(
            start == 28 + 4 * count
                && index(data, 12)? == 0
                && index(data, 24)? == 0
                && flags & !0x100 == 0,
        )?;
        let mut values = [Name::EMPTY; N];
        let mut off = start;
        for (i, value) in values.iter_mut().take(count).enumerate() {
            require(index(data, 28 + 4 * i)? == off - start)?;
            let (item, n) = string(data.get(off..).ok_or(Error::Bounds)?, flags == 0x100)?;
            off += n;
            *value = item;
        }
        require(data.len() - off < 4 && data[off..].iter().all(|&b| b == 0))?;
        Ok(Self {
            values,
            count,
            ids: [0; N],
            mapped: 0,
        })
    }
    pub(crate) fn decode(data: &[u8], map: &[u8]) -> Result<Self> {
        let mut pool = Self::plain(data)?;
        let mapped = map.len().checked_sub(8).ok_or(Error::Bounds)? / 4;
        require(mapped <= pool.count && map.len() == 8 + 4 * mapped)?;
        let ids = &mut pool.ids;
        for i in 0..mapped {
            let id = u32le(map, 8 + 4 * i)?;
            require(id != 0 && !ids[..i].contains(&id))?;
            ids[i] = id;
        }
        pool.mapped = mapped;
        Ok(pool)
    }
    pub(crate) fn count(&self) -> usize {
        self.count
    }
    pub(crate) fn mapped(&self) -> &[u32] {
        &self.ids[..self.mapped]
    }
    pub(crate) fn text(&self, id: u32) -> Result<&str> {
        self.values[..self.count]
            .get(id as usize)
            .map(|v| v.as_str())
            .ok_or(Error::Bounds)
    }
}
impl Pool {
    fn attribute(&self, ns: u32, id: u32, android: u32) -> Result<&str> {
        let name = self.text(id)?;
        if ns == NONE {
            require(name == "package" && id as usize >= self.mapped)?;
        } else {
            require(ns == android)?;
            let expected = match name {
                "label" => 0x01010001,
                "name" => 0x01010003,
                "enabled" => 0x0101000e,
                "debuggable" => 0x0101000f,
                "exported" => 0x01010010,
                "minSdkVersion" => 0x0101020c,
                "versionCode" => 0x0101021b,
                "versionName" => 0x0101021c,
                "targetSdkVersion" => 0x01010270,
                "allowBackup" => 0x01010280,
                "extractNativeLibs" => 0x010104ea,
                _ => return Err(Error::Unsupported),
            };
            require(self.ids[id as usize] == expected)?;
        }
        Ok(name)
    }
}

pub(crate) fn chunk<'a>(r: &mut Reader<'a>, header: usize) -> Result<(u16, &'a [u8])> {
    let kind = u16le(r.0, 0)?;
    let len = index(r.0, 4)?;
    require(len >= header && len % 4 == 0 && usize::from(u16le(r.0, 2)?) == header)?;
    Ok((kind, r.take(len)?))
}

#[derive(Clone, Copy)]
enum Value<'a> {
    Text(&'a str),
    Bool(bool),
    Int(u32),
}
struct Args<'a> {
    values: [Option<(&'a str, Value<'a>)>; 12],
}
impl<'a> Args<'a> {
    fn decode(pool: &'a Pool, node: &[u8], android: u32) -> Result<Self> {
        let count = usize::from(u16le(node, 28)?);
        limit(count <= 12)?;
        require(
            u16le(node, 24)? == 20
                && u16le(node, 26)? == 20
                && node.len() == 36 + 20 * count
                && node[30..36] == [0; 6],
        )?;
        let mut values = [None; 12];
        for (i, entry) in node[36..].chunks_exact(20).enumerate() {
            let name = pool.attribute(u32le(entry, 0)?, u32le(entry, 4)?, android)?;
            require(!values[..i].iter().flatten().any(|&(k, _)| k == name))?;
            let raw = u32le(entry, 8)?;
            let data = u32le(entry, 16)?;
            require(entry[12..15] == [8, 0, 0])?;
            let value = match entry[15] {
                3 => {
                    let s = pool.text(data)?;
                    require(raw == NONE || pool.text(raw)? == s)?;
                    Value::Text(s)
                }
                16 => {
                    if raw != NONE {
                        require(pool.text(raw)?.parse::<u32>() == Ok(data))?;
                    }
                    Value::Int(data)
                }
                18 => {
                    require(matches!(data, 0 | 1 | NONE))?;
                    if raw != NONE {
                        require(pool.text(raw)? == if data == 0 { "false" } else { "true" })?;
                    }
                    Value::Bool(data != 0)
                }
                _ => return Err(Error::Unsupported),
            };
            values[i] = Some((name, value));
        }
        Ok(Self { values })
    }
    fn get(&mut self, name: &str) -> Option<Value<'a>> {
        self.values
            .iter_mut()
            .find(|a| a.is_some_and(|(key, _)| key == name))?
            .take()
            .map(|(_, v)| v)
    }
    fn text(&mut self, name: &str) -> Result<&'a str> {
        match self.get(name) {
            Some(Value::Text(s)) if !s.is_empty() => Ok(s),
            _ => Err(Error::Format),
        }
    }
    fn integer(&mut self, name: &str) -> Result<u32> {
        match self.get(name) {
            Some(Value::Int(n)) => Ok(n),
            _ => Err(Error::Format),
        }
    }
    fn flag(&mut self, name: &str, default: bool) -> Result<bool> {
        match self.get(name) {
            Some(Value::Bool(b)) => Ok(b),
            None => Ok(default),
            _ => Err(Error::Format),
        }
    }
    fn done(self) -> Result<()> {
        if self.values.iter().any(Option::is_some) {
            Err(Error::Unsupported)
        } else {
            Ok(())
        }
    }
}

fn qualified(s: &str) -> bool {
    !s.is_empty()
        && s.split('.').all(|n| {
            !n.is_empty()
                && n.as_bytes()[0].is_ascii_alphabetic()
                && n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        })
}

impl Manifest {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        limit(bytes.len() <= 131072)?;
        let mut input = Reader(bytes);
        let (kind, xml) = chunk(&mut input, 8)?;
        require(kind == 3)?;
        input.done()?;
        let mut r = Reader(&xml[8..]);
        let (kind, table) = chunk(&mut r, 28)?;
        require(kind == 1)?;
        let (kind, map) = chunk(&mut r, 8)?;
        require(kind == 0x180)?;
        let pool = Pool::<STRINGS>::decode(table, map)?;
        let (kind, ns) = chunk(&mut r, 16)?;
        require(
            kind == 0x100
                && ns.len() == 24
                && u32le(ns, 12)? == NONE
                && pool.text(u32le(ns, 16)?)? == "android",
        )?;
        let android = u32le(ns, 20)?;
        require(pool.text(android)? == URI)?;
        let mut manifest = Self {
            package: Name::EMPTY,
            label: Name::EMPTY,
            descriptor: Name::EMPTY,
            detail: None,
            version: 0,
            minimum: 0,
            target: 0,
            request: Rights::VIEW.with(Rights::DOCUMENT),
        };
        let mut stack = [NONE; 5];
        let mut depth = 0;
        let mut application = false;
        let mut exported = false;
        let mut filter = false;
        let mut main = false;
        let mut launcher = false;
        for _ in 0..128 {
            let (kind, node) = chunk(&mut r, 16)?;
            require(u32le(node, 12)? == NONE)?;
            if kind == 0x101 {
                require(
                    depth == 0
                        && node.get(16..) == ns.get(16..)
                        && r.len() == 0
                        && main
                        && launcher
                        && manifest.version != 0
                        && manifest.minimum != 0
                        && !manifest.label.is_empty(),
                )?;
                return Ok(manifest);
            }
            require(u32le(node, 16)? == NONE)?;
            let name = u32le(node, 20)?;
            if kind == 0x103 {
                require(depth > 0 && name == stack[depth - 1] && node.len() == 24)?;
                depth -= 1;
                continue;
            }
            require(kind == 0x102 && depth < stack.len())?;
            let mut args = Args::decode(&pool, node, android)?;
            let parent = if depth == 0 {
                ""
            } else {
                pool.text(stack[depth - 1])?
            };
            let tag = pool.text(name)?;
            require(!tag.is_empty())?;
            match (parent, tag) {
                ("", "manifest") if depth == 0 && manifest.version == 0 => {
                    let package = args.text("package")?;
                    require(package.len() <= 160 && package.contains('.') && qualified(package))?;
                    manifest.package = Name::new(package)?;
                    manifest.version = args.integer("versionCode")?;
                    require(manifest.version > 0 && manifest.version <= 0x7fff_ffff)?;
                    if let Some(v) = args.get("versionName") {
                        require(matches!(v, Value::Text(_)))?;
                    }
                }
                ("manifest", "uses-sdk") if manifest.minimum == 0 && !application => {
                    manifest.minimum = args.integer("minSdkVersion")?;
                    manifest.target = args.integer("targetSdkVersion")?;
                    if !(24..=35).contains(&manifest.minimum)
                        || !(manifest.minimum..=35).contains(&manifest.target)
                    {
                        return Err(Error::Unsupported);
                    }
                }
                ("manifest", "uses-permission") if !application => {
                    let right = match args.text("name")? {
                        "android.permission.POST_NOTIFICATIONS" => Rights::NOTIFY,
                        "android.permission.ACCESS_COARSE_LOCATION" => Rights::COARSE,
                        "android.permission.ACCESS_FINE_LOCATION" => Rights::PRECISE,
                        _ => return Err(Error::Unsupported),
                    };
                    require(!manifest.request.allows(right))?;
                    manifest.request = manifest.request.with(right);
                }
                ("manifest", "application") if !application && manifest.minimum != 0 => {
                    manifest.label = Name::new(args.text("label")?)?;
                    limit(manifest.label.len() <= 64)?;
                    if !args.flag("enabled", true)?
                        || args.flag("debuggable", false)?
                        || args.flag("allowBackup", false)?
                        || !args.flag("extractNativeLibs", true)?
                    {
                        return Err(Error::Policy);
                    }
                    application = true;
                }
                ("application", "activity") => {
                    let activity = args.text("name")?;
                    exported = args.flag("exported", false)?;
                    require(args.flag("enabled", true)?)?;
                    let mut class = Name::EMPTY;
                    if activity.starts_with('.') || !activity.contains('.') {
                        class = manifest.package;
                        if !activity.starts_with('.') {
                            class.push(".")?;
                        }
                    }
                    class.push(activity)?;
                    require(
                        qualified(class.as_str())
                            && class
                                .as_str()
                                .strip_prefix(manifest.package.as_str())
                                .is_some_and(|suffix| suffix.starts_with('.')),
                    )?;
                    let mut descriptor = Name::new("L")?;
                    for part in class.as_str().split('.') {
                        if descriptor.len() > 1 {
                            descriptor.push("/")?;
                        }
                        descriptor.push(part)?;
                    }
                    descriptor.push(";")?;
                    if exported {
                        require(manifest.descriptor.is_empty())?;
                        manifest.descriptor = descriptor;
                    } else {
                        require(manifest.detail.replace(descriptor).is_none())?;
                    }
                    require(manifest.detail != Some(manifest.descriptor))?;
                }
                ("activity", "intent-filter") if exported && !filter => filter = true,
                ("intent-filter", "action") if !main => {
                    require(args.text("name")? == "android.intent.action.MAIN")?;
                    main = true;
                }
                ("intent-filter", "category") if !launcher => {
                    require(args.text("name")? == "android.intent.category.LAUNCHER")?;
                    launcher = true;
                }
                _ => return Err(Error::Unsupported),
            }
            args.done()?;
            stack[depth] = name;
            depth += 1;
        }
        Err(Error::Budget)
    }
}

#[cfg(test)]
mod tests {
    use super::super::bytes;
    use super::*;
    #[test]
    fn both_pools_and_declarations() {
        let small = bytes(include_str!("../../tests/compat/manifest8.hex"));
        let large = bytes(include_str!("../../tests/compat/manifest16.hex"));
        let m = Manifest::parse(&small).unwrap();
        assert_eq!(m, Manifest::parse(&large).unwrap());
        assert_eq!(m.label.as_str(), "Café · Tide");
        assert_eq!(m.package.as_str(), "example.tide");
        assert_eq!(m.descriptor.as_str(), "Lexample/tide/Harbor;");
        assert_eq!((m.version, m.minimum, m.target), (3, 24, 33));
        assert_eq!(
            m.request,
            Rights::VIEW
                .with(Rights::DOCUMENT)
                .with(Rights::NOTIFY)
                .with(Rights::COARSE)
        );
        for raw in [small, large] {
            for i in 0..raw.len() {
                assert!(Manifest::parse(&raw[..i]).is_err());
                let mut changed = raw.clone();
                changed[i] ^= 128;
                let _ = Manifest::parse(&changed);
            }
        }
    }
    #[test]
    fn resources_namespace_attributes_and_duplicates() {
        let a = bytes(include_str!("../../tests/compat/manifest8.hex"));
        let map = index(&a, 12).unwrap() + 8;
        let ns = map + index(&a, map + 4).unwrap();
        let root = ns + index(&a, ns + 4).unwrap();
        for i in [
            8,
            16,
            24,
            28,
            map + 8,
            map + 24,
            ns + 20,
            root + 16,
            root + 24,
            root + 26,
            root + 28,
            root + 36,
            root + 40,
            root + 44,
            root + 51,
            root + 56,
            root + 60,
            root + 71,
        ] {
            let mut b = a.clone();
            b[i] ^= 0x80;
            assert!(Manifest::parse(&b).is_err(), "offset {i}");
        }
        let mut b = a.clone();
        b.copy_within(root + 36..root + 56, root + 56);
        assert!(Manifest::parse(&b).is_err());
        let mut b = a;
        let tag = b.windows(8).position(|s| s == b"exported").unwrap();
        b[tag] = b'E';
        assert!(Manifest::parse(&b).is_err());
    }
}
