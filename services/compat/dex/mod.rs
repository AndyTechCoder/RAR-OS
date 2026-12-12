//! DEX 035 admission. The format parser never jumps to code or takes a
//! callback. A second pass must resolve and verify every executable method.
#![forbid(unsafe_code)]
use super::{
    Error, Result, Text, dex_hash, limit,
    read::{Reader, index, u16le, u32le},
    require,
};

pub const STRINGS: usize = 512;
pub const TYPES: usize = 192;
pub const METHODS: usize = 192;
pub const FIELDS: usize = 64;
pub const CLASSES: usize = 16;
pub const REGISTERS: usize = 32;
pub const ARRAY_LIMIT: usize = 2;
pub const STRINGS_TYPE: &str = "[Ljava/lang/String;";
pub const INTS_TYPE: &str = "[I";
pub const UNITS: usize = 1024;
pub const TOTAL: usize = 8192;
const PROTOS: usize = 128;
const LISTS: usize = PROTOS + CLASSES;
const PARAMETERS: usize = 12;
const NONE: u32 = u32::MAX;

#[derive(Clone, Copy, Default)]
struct Section {
    count: usize,
    off: usize,
    end: usize,
}

fn slot(kind: u16) -> Result<usize> {
    Ok(match kind {
        0..=6 => usize::from(kind),
        0x1000 => 7,  // map_list
        0x1001 => 8,  // type_list
        0x2000 => 9,  // class_data_item
        0x2001 => 10, // code_item
        0x2002 => 11, // string_data_item
        _ => return Err(Error::Unsupported),
    })
}

fn sections(src: &[u8]) -> Result<[Section; 12]> {
    limit((112..=1048576).contains(&src.len()))?;
    require(
        &src[..8] == b"dex\n035\0"
            && index(src, 32)? == src.len()
            && src.len() % 4 == 0
            && index(src, 36)? == 112
            && u32le(src, 40)? == 0x12345678
            && src[44..52] == [0; 8],
    )?;
    if u32le(src, 8)? != dex_hash::adler(&src[12..]) || src[12..32] != dex_hash::sha1(&src[32..]) {
        return Err(Error::Integrity);
    }
    let data = index(src, 108)?;
    require(
        (112..src.len()).contains(&data) && data % 4 == 0 && src.len() - data == index(src, 104)?,
    )?;
    let map = index(src, 52)?;
    require(map >= data && map % 4 == 0)?;
    let entries = index(src, map)?;
    limit((1..=12).contains(&entries))?;
    let mut sections = [Section::default(); 12];
    let mut previous = 0;
    let max = [
        1, STRINGS, TYPES, PROTOS, FIELDS, METHODS, CLASSES, 1, LISTS, CLASSES, METHODS, STRINGS,
    ];
    for i in 0..entries {
        let start = map + 4 + i * 12;
        let k = slot(u16le(src, start)?)?;
        let count = index(src, start + 4)?;
        let off = index(src, start + 8)?;
        require(u16le(src, start + 2)? == 0 && sections[k].count == 0 && off < src.len())?;
        limit((1..=max[k]).contains(&count))?;
        if i == 0 {
            require(k == 0 && off == 0)?;
        } else {
            require(off > sections[previous].off)?;
            sections[previous].end = off;
        }
        require((off >= data) == (k >= 7) && (matches!(k, 9 | 11) || off % 4 == 0))?;
        sections[k] = Section {
            count,
            off,
            end: src.len(),
        };
        previous = k;
    }
    require(
        sections[0].end == 112
            && sections[7].off == map
            && sections[7].end == map + 4 + 12 * entries,
    )?;
    let mut at = 112;
    for (i, stride) in [4, 4, 12, 8, 8, 32].into_iter().enumerate() {
        let section = sections[i + 1];
        let header = 56 + i * 8;
        require(index(src, header)? == section.count && index(src, header + 4)? == section.off)?;
        if section.count == 0 {
            require(i == 3)?;
            continue;
        }
        require(section.off == at && section.end - at == stride * section.count)?;
        at = section.end;
    }
    require(
        at == data
            && sections[11].count == sections[1].count
            && sections[9].count == sections[6].count
            && sections[10].count > 0,
    )?;
    Ok(sections)
}

fn leb(r: &mut Reader<'_>) -> Result<u32> {
    let mut result = 0;
    for j in 0..5 {
        let b = r.byte()?;
        if j == 4 {
            require(b < 16)?;
        }
        result |= u32::from(b & 127) << (j * 7);
        if b & 128 == 0 {
            require(j == 0 || b != 0)?;
            return Ok(result);
        }
    }
    Err(Error::Format)
}
fn continuation(r: &mut Reader<'_>) -> Result<u16> {
    let byte = r.byte()?;
    require(byte & 192 == 128)?;
    Ok(u16::from(byte & 63))
}
fn read_string(r: &mut Reader<'_>) -> Result<Text<384>> {
    let length = leb(r)? as usize;
    limit(length <= 256)?;
    let mut units = [0u16; 256];
    for code in &mut units[..length] {
        let b = r.byte()?;
        *code = match b {
            1..=127 => u16::from(b),
            0xc2..=0xdf => (u16::from(b & 31) << 6) | continuation(r)?,
            0xe0..=0xef => {
                let v = (u16::from(b & 15) << 12) | (continuation(r)? << 6) | continuation(r)?;
                require(v >= 0x800)?;
                v
            }
            0xc0 => return Err(Error::Unsupported), // Embedded NUL is not an SDK string.
            _ => return Err(Error::Format),
        };
    }
    require(r.byte()? == 0)?;
    let mut text = Text::EMPTY;
    for item in char::decode_utf16(units.into_iter().take(length)) {
        text.push(item.map_err(|_| Error::Format)?.encode_utf8(&mut [0; 4]))?;
    }
    Ok(text)
}

fn padding(r: Reader<'_>) -> Result<()> {
    require(r.len() < 4 && r.0.iter().all(|&v| v == 0))
}
fn align(r: &mut Reader<'_>, end: usize) -> Result<()> {
    let n = (4 - (end - r.len()) % 4) % 4;
    require(r.take(n)?.iter().all(|&v| v == 0))
}
fn reference(n: u32, count: usize) -> Result<u16> {
    require((n as usize) < count)?;
    Ok(n as u16)
}
fn symbol_name(name: &str) -> bool {
    !name.is_empty()
        && !name.as_bytes()[0].is_ascii_digit()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'$'))
}
fn descriptor(name: &str) -> Result<()> {
    let body = name.trim_start_matches('[');
    limit(name.len() - body.len() <= 16)?;
    if body.starts_with('L') && body.ends_with(';') {
        require(body[1..body.len() - 1].split('/').all(symbol_name))
    } else {
        require(matches!(body, "I" | "B" | "C" | "F" | "S" | "J" | "D" | "Z") || name == "V")
    }
}
fn short(name: &str) -> u8 {
    if name.starts_with('[') {
        b'L'
    } else {
        name.as_bytes()[0]
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
struct List {
    items: [u16; PARAMETERS],
    n: usize,
}
impl List {
    fn slice(&self) -> &[u16] {
        &self.items[..self.n]
    }
}
#[derive(Clone, Copy, Default)]
struct TypeList {
    offset: u32,
    list: List,
    used: bool,
}
fn list(sets: &mut [TypeList], off: u32) -> Result<List> {
    if off == 0 {
        return Ok(List::default());
    }
    let value = sets
        .iter_mut()
        .find(|v| v.offset == off)
        .ok_or(Error::Format)?;
    value.used = true;
    Ok(value.list)
}
#[derive(Clone, Copy, Default)]
struct Proto {
    result: u16,
    params: List,
    words: usize,
}
#[derive(Clone, Copy, Default)]
pub struct Field {
    pub owner: u16,
    name: u16,
    pub kind: u16,
    access: u32,
}
impl Field {
    pub fn defined(&self) -> bool {
        self.access != 0
    }
}
#[derive(Clone, Copy, Default)]
pub struct Code<'a> {
    pub words: &'a [u8],
    pub registers: u16,
    pub ins: u16,
    pub outs: u16,
}
impl Code<'_> {
    pub fn units(self) -> usize {
        self.words.len() / 2
    }
    pub fn word(self, i: usize) -> Result<u16> {
        u16le(self.words, i.checked_mul(2).ok_or(Error::Bounds)?)
    }
}
#[derive(Clone, Copy, Default)]
pub struct Method<'a> {
    pub owner: u16,
    name: u16,
    proto: u16,
    access: u32,
    pub code: Option<Code<'a>>,
}
impl Method<'_> {
    pub fn defined(self) -> bool {
        self.access != 0
    }
    pub fn native(self) -> bool {
        self.access & 0x100 != 0
    }
    pub fn is_static(self) -> bool {
        self.access & 8 != 0
    }
    pub fn direct(self) -> bool {
        self.access & (8 | 2 | 0x10000) != 0
    }
    pub fn public(self) -> bool {
        self.access & 1 != 0
    }
    pub fn private(self) -> bool {
        self.access & 2 != 0
    }
    pub fn protected(self) -> bool {
        self.access & 4 != 0
    }
}
#[derive(Clone, Copy, Default)]
pub struct Class {
    flags: u32,
    pub kind: u16,
    pub parent: u16,
    interfaces: List,
}
impl Class {
    pub fn public(&self) -> bool {
        self.flags & 1 != 0
    }
    pub fn final_class(&self) -> bool {
        self.flags & 16 != 0
    }
    pub fn interfaces(&self) -> &[u16] {
        self.interfaces.slice()
    }
}

pub struct File<'a> {
    source: &'a [u8],
    section: [Section; 12],
    strings: [u32; STRINGS],
    names: [u16; TYPES],
    protos: [Proto; PROTOS],
    pub(super) fields: [Field; FIELDS],
    methods: [Method<'a>; METHODS],
    classes: [Class; CLASSES],
    total: usize,
}
impl<'a> File<'a> {
    pub fn parse(source: &'a [u8]) -> Result<Self> {
        let section = sections(source)?;
        let mut file = Self {
            source,
            section,
            strings: [0; STRINGS],
            names: [0; TYPES],
            protos: [Proto::default(); PROTOS],
            fields: [Field::default(); FIELDS],
            methods: [Method::default(); METHODS],
            classes: [Class::default(); CLASSES],
            total: 0,
        };
        file.identifiers()?;
        let mut lists = [TypeList::default(); LISTS];
        let lists = &mut lists[..section[8].count];
        file.type_lists(lists)?;
        file.prototypes(lists)?;
        file.members()?;
        file.definitions(lists)?;
        require(lists.iter().all(|l| l.used))?;
        Ok(file)
    }
    pub fn original(&self) -> &'a [u8] {
        self.source
    }
    pub fn total_units(&self) -> usize {
        self.total
    }
    pub fn type_count(&self) -> usize {
        self.section[2].count
    }
    pub fn fields(&self) -> &[Field] {
        &self.fields[..self.section[4].count]
    }
    pub fn methods(&self) -> &[Method<'a>] {
        &self.methods[..self.section[5].count]
    }
    pub fn classes(&self) -> &[Class] {
        &self.classes[..self.section[6].count]
    }
    pub fn method(&self, id: u16) -> Result<Method<'a>> {
        self.methods()
            .get(id as usize)
            .copied()
            .ok_or(Error::InvalidCode)
    }
    pub fn field(&self, id: u16) -> Result<Field> {
        self.fields()
            .get(id as usize)
            .copied()
            .ok_or(Error::InvalidCode)
    }
    pub fn string(&self, id: u16) -> Result<Text<384>> {
        let mut reader = self.string_data(id)?;
        read_string(&mut reader)
    }
    fn string_data(&self, id: u16) -> Result<Reader<'a>> {
        let at = *self.strings[..self.section[1].count]
            .get(id as usize)
            .ok_or(Error::Bounds)?;
        Ok(Reader(&self.source[at as usize..]))
    }
    // Identifiers and descriptors in this profile are ASCII only.
    fn ascii(&self, id: u16) -> Result<&'a str> {
        let mut r = self.string_data(id)?;
        let n = leb(&mut r)? as usize;
        let word = r.take(n)?;
        require(word.is_ascii() && r.byte()? == 0)?;
        core::str::from_utf8(word).map_err(|_| Error::Format)
    }
    pub fn ty(&self, id: u16) -> Result<&'a str> {
        let name = *self.names[..self.section[2].count]
            .get(id as usize)
            .ok_or(Error::InvalidCode)?;
        self.ascii(name)
    }
    pub fn find_type(&self, s: &str) -> Option<u16> {
        (0..self.section[2].count as u16).find(|&i| self.ty(i) == Ok(s))
    }
    pub fn name(&self, id: u16) -> Result<&'a str> {
        self.ascii(self.method(id)?.name)
    }
    pub fn field_name(&self, id: u16) -> Result<&'a str> {
        self.ascii(self.field(id)?.name)
    }
    fn prototype(&self, id: u16) -> Result<&Proto> {
        Ok(&self.protos[self.method(id)?.proto as usize])
    }
    pub fn params(&self, id: u16) -> Result<&[u16]> {
        Ok(self.prototype(id)?.params.slice())
    }
    pub fn result(&self, id: u16) -> Result<u16> {
        Ok(self.prototype(id)?.result)
    }
    pub fn signature(&self, id: u16) -> Result<Text<512>> {
        let mut result = Text::new("(")?;
        for &param in self.params(id)? {
            result.push(self.ty(param)?)?;
        }
        result.push(")")?;
        result.push(self.ty(self.result(id)?)?)?;
        Ok(result)
    }
    pub fn find_method(&self, owner: u16, name: &str, signature: &str) -> Option<u16> {
        (0..self.section[5].count as u16).find(|&i| {
            self.methods[i as usize].owner == owner
                && self.name(i) == Ok(name)
                && self.signature(i).is_ok_and(|s| s.as_str() == signature)
        })
    }
    fn reader(&self, k: usize) -> Reader<'a> {
        let s = self.section[k];
        Reader(&self.source[s.off..s.end])
    }
    fn identifiers(&mut self) -> Result<()> {
        let mut cursor = self.reader(11);
        let mut previous = None::<Text<384>>;
        for i in 0..self.section[1].count {
            let at = index(self.source, self.section[1].off + 4 * i)?;
            require(at == self.section[11].end - cursor.len())?;
            self.strings[i] = at as u32;
            let s = read_string(&mut cursor)?;
            if let Some(old) = previous {
                require(
                    old.as_str()
                        .encode_utf16()
                        .cmp(s.as_str().encode_utf16())
                        .is_lt(),
                )?;
            }
            previous = Some(s);
        }
        padding(cursor)?;
        for i in 0..self.section[2].count {
            let id = reference(
                u32le(self.source, self.section[2].off + 4 * i)?,
                self.section[1].count,
            )?;
            require(i == 0 || self.names[i - 1] < id)?;
            descriptor(self.ascii(id)?)?;
            self.names[i] = id;
        }
        Ok(())
    }
    fn type_lists(&self, sets: &mut [TypeList]) -> Result<()> {
        let mut r = self.reader(8);
        for set in sets {
            align(&mut r, self.section[8].end)?;
            set.offset = (self.section[8].end - r.len()) as u32;
            let n = r.word()? as usize;
            limit((1..=PARAMETERS).contains(&n))?;
            set.list.n = n;
            for item in &mut set.list.items[..n] {
                *item = u16le(r.take(2)?, 0)?;
                require(self.ty(*item)? != "V")?;
            }
        }
        padding(r)
    }
    fn prototypes(&mut self, sets: &mut [TypeList]) -> Result<()> {
        for i in 0..self.section[3].count {
            let p = self.section[3].off + 12 * i;
            let id = reference(u32le(self.source, p)?, self.section[1].count)?;
            let result = reference(u32le(self.source, p + 4)?, self.section[2].count)?;
            let args = list(sets, u32le(self.source, p + 8)?)?;
            let mut names = self.ascii(id)?.bytes();
            require(names.next() == Some(short(self.ty(result)?)))?;
            let mut words = 0;
            for &ty in args.slice() {
                let letter = short(self.ty(ty)?);
                require(names.next() == Some(letter))?;
                words += if matches!(letter, b'J' | b'D') { 2 } else { 1 };
            }
            require(names.next().is_none())?;
            if i > 0 {
                let prior = &self.protos[i - 1];
                require((prior.result, prior.params.slice()) < (result, args.slice()))?;
            }
            self.protos[i] = Proto {
                result,
                params: args,
                words,
            };
        }
        Ok(())
    }

    fn members(&mut self) -> Result<()> {
        for kind in [4, 5] {
            let mut last = None;
            for i in 0..self.section[kind].count {
                let off = self.section[kind].off + 8 * i;
                let owner = u16le(self.source, off)?;
                require(self.ty(owner)?.starts_with('L'))?;
                let ty = u16le(self.source, off + 2)?;
                let name = reference(u32le(self.source, off + 4)?, self.section[1].count)?;
                let key = (owner, name, ty);
                require(last.is_none_or(|prior| prior < key))?;
                last = Some(key);
                let word = self.ascii(name)?;
                if kind == 4 {
                    require(self.ty(ty)? != "V" && symbol_name(word))?;
                    if matches!(self.ty(ty)?, "B" | "C" | "S" | "Z" | "J" | "D") {
                        return Err(Error::Unsupported);
                    }
                    self.fields[i] = Field {
                        owner,
                        name,
                        kind: ty,
                        access: 0,
                    };
                } else {
                    require(
                        (ty as usize) < self.section[3].count
                            && (word == "<init>" || symbol_name(word)),
                    )?;
                    if word == "<init>" {
                        require(self.ty(self.protos[ty as usize].result)? == "V")?;
                    }
                    self.methods[i] = Method {
                        owner,
                        name,
                        proto: ty,
                        access: 0,
                        code: None,
                    };
                }
            }
        }
        Ok(())
    }

    fn definitions(&mut self, sets: &mut [TypeList]) -> Result<()> {
        let mut code = self.reader(10);
        let mut bodies = [(0u32, Code::default()); METHODS];
        let bodies = &mut bodies[..self.section[10].count];
        for (offset, input) in bodies.iter_mut() {
            align(&mut code, self.section[10].end)?;
            *offset = (self.section[10].end - code.len()) as u32;
            let header = code.take(16)?;
            let registers = u16le(header, 0)?;
            let ins = u16le(header, 2)?;
            let outs = u16le(header, 4)?;
            let units = index(header, 12)?;
            limit(
                registers as usize <= REGISTERS
                    && outs as usize <= REGISTERS
                    && (1..=UNITS).contains(&units)
                    && units <= TOTAL - self.total,
            )?;
            require(ins <= registers)?;
            if header[6..12] != [0; 6] {
                return Err(Error::Unsupported);
            }
            self.total += units;
            *input = Code {
                registers,
                ins,
                outs,
                words: code.take(2 * units)?,
            };
        }
        padding(code)?;
        let mut data = self.reader(9);
        for i in 0..self.section[6].count {
            let at = self.section[6].off + 32 * i;
            let kind = reference(u32le(self.source, at)?, self.section[2].count)?;
            let flags = u32le(self.source, at + 4)?;
            let parent = reference(u32le(self.source, at + 8)?, self.section[2].count)?;
            let interfaces = list(sets, u32le(self.source, at + 12)?)?;
            let source_file = u32le(self.source, at + 16)?;
            require(source_file == NONE || (source_file as usize) < self.section[1].count)?;
            require(
                flags & !0x11 == 0
                    && kind != parent
                    && self.ty(kind)?.starts_with('L')
                    && self.ty(parent)?.starts_with('L')
                    && !self.classes[..i].iter().any(|c| {
                        c.kind == kind || c.parent == kind || c.interfaces().contains(&kind)
                    }),
            )?;
            // User-supplied classes cannot shadow framework or runtime types.
            let name = self.ty(kind)?;
            if ["Landroid/", "Ljava/", "Ljavax/", "Ldalvik/"]
                .iter()
                .any(|s| name.starts_with(s))
            {
                return Err(Error::Policy);
            }
            for (pos, &face) in interfaces.slice().iter().enumerate() {
                require(
                    face != kind
                        && face != parent
                        && self.ty(face)?.starts_with('L')
                        && (pos == 0 || interfaces.items[pos - 1] < face),
                )?;
            }
            if u32le(self.source, at + 20)? != 0 || u32le(self.source, at + 28)? != 0 {
                return Err(Error::Unsupported);
            }
            require(index(self.source, at + 24)? == self.section[9].end - data.len())?;
            require(!self.classes[..i].iter().any(|c| {
                c.kind == parent && c.final_class() || interfaces.slice().contains(&c.kind)
            }))?;
            self.classes[i] = Class {
                flags,
                kind,
                parent,
                interfaces,
            };
            if leb(&mut data)? != 0 {
                return Err(Error::Unsupported);
            }
            let fields = leb(&mut data)? as usize;
            let direct = leb(&mut data)? as usize;
            let virtuals = leb(&mut data)? as usize;
            limit(
                fields <= self.fields().len()
                    && direct <= METHODS
                    && virtuals <= METHODS
                    && direct + virtuals <= self.methods().len(),
            )?;
            let mut id = 0;
            for j in 0..fields {
                id = delta(&mut data, id, j, self.fields().len())?;
                let access = leb(&mut data)?;
                require(visibility(access) && access & !7 == 0 && access != 0)?;
                let f = &mut self.fields[id as usize];
                require(f.owner == kind && !f.defined())?;
                f.access = access;
            }
            for (is_direct, n) in [(true, direct), (false, virtuals)] {
                let mut id = 0;
                for j in 0..n {
                    id = delta(&mut data, id, j, self.methods().len())?;
                    let access = leb(&mut data)?;
                    let code_off = leb(&mut data)?;
                    let mut m = self.method(id)?;
                    require(m.owner == kind && !m.defined() && access != 0 && visibility(access))?;
                    if access & !0x1011f != 0 {
                        return Err(Error::Unsupported);
                    }
                    m.access = access;
                    require(
                        is_direct == m.direct()
                            && (access & 0x10000 != 0) == (self.name(id)? == "<init>"),
                    )?;
                    if access & 0x10000 != 0 {
                        require(!m.is_static() && !m.native())?;
                    }
                    if m.native() {
                        require(m.is_static() && code_off == 0)?;
                    } else {
                        require(code_off != 0)?;
                        let entry = bodies
                            .iter_mut()
                            .find(|(addr, _)| *addr == code_off)
                            .ok_or(Error::Format)?;
                        entry.0 = 0;
                        let args =
                            self.protos[m.proto as usize].words + usize::from(!m.is_static());
                        require(entry.1.ins as usize == args)?;
                        m.code = Some(entry.1);
                    }
                    self.methods[id as usize] = m;
                }
            }
        }
        padding(data)?;
        require(bodies.iter().all(|(addr, _)| *addr == 0))?;
        for f in self.fields() {
            require(f.defined() && self.classes().iter().any(|c| c.kind == f.owner))?;
        }
        for (i, m) in self.methods().iter().enumerate() {
            let local = self.classes().iter().any(|c| c.kind == m.owner);
            if m.defined() != local {
                // DEX method IDs may use the receiving subclass as
                // owner for a method supplied by its framework parent.
                require(local && self.inherited_activity(i as u16)?)?;
            }
        }
        Ok(())
    }

    pub(super) fn inherited_activity(&self, id: u16) -> Result<bool> {
        let m = self.method(id)?;
        if m.defined()
            || !self
                .classes()
                .iter()
                .any(|c| c.kind == m.owner && self.ty(c.parent) == Ok("Landroid/app/Activity;"))
        {
            return Ok(false);
        }
        Ok(matches!(
            (self.name(id)?, self.signature(id)?.as_str()),
            ("setContentView", "(I)V" | "(Landroid/view/View;)V")
                | ("findViewById", "(I)Landroid/view/View;")
                | ("getString", "(I)Ljava/lang/String;")
                | ("startActivity", "(Landroid/content/Intent;)V")
                | ("requestPermissions", "([Ljava/lang/String;I)V")
                | ("checkSelfPermission", "(Ljava/lang/String;)I")
        ))
    }
}
fn visibility(bits: u32) -> bool {
    (bits & 7).count_ones() <= 1
}
fn delta(r: &mut Reader<'_>, id: u16, i: usize, total: usize) -> Result<u16> {
    let step = leb(r)?;
    require(i == 0 || step != 0)?;
    reference(u32::from(id).checked_add(step).ok_or(Error::Bounds)?, total)
}

#[cfg(test)]
mod tests {
    use super::super::{archive::Archive, bytes};
    use super::*;
    fn raw() -> Vec<u8> {
        let apk = bytes(include_str!("../../../tests/compat/trail.hex"));
        let pin = bytes(include_str!("../../../tests/compat/pinned.hex"));
        let mut out = [0; 16384];
        let archive = Archive::open(&apk, &pin.try_into().unwrap(), &mut out).unwrap();
        archive.extract("classes.dex", &mut out).unwrap().to_vec()
    }
    fn checksum(raw: &mut [u8]) {
        let hash = dex_hash::sha1(&raw[32..]);
        raw[12..32].copy_from_slice(&hash);
        let sum = dex_hash::adler(&raw[12..]);
        raw[8..12].copy_from_slice(&sum.to_le_bytes());
    }
    #[test]
    fn identifiers_methods_and_original_bytes() {
        for data in [
            include_str!("../../../tests/compat/trail.hex"),
            include_str!("../../../tests/compat/pages.hex"),
        ] {
            let apk = bytes(data);
            let pin = bytes(include_str!("../../../tests/compat/pinned.hex"));
            let mut out = [0; 16384];
            let a = Archive::open(&apk, &pin.try_into().unwrap(), &mut out).unwrap();
            let manifest = super::super::manifest::Manifest::parse(
                a.extract("AndroidManifest.xml", &mut out).unwrap(),
            )
            .unwrap();
            let input = a.extract("classes.dex", &mut out).unwrap();
            let dex = File::parse(input).unwrap();
            verify::check_all(&dex).unwrap();
            let home = dex.find_type(manifest.descriptor.as_str()).unwrap();
            assert_eq!(home, dex.classes()[0].kind);
            let init = dex
                .find_method(home, "onCreate", "(Landroid/os/Bundle;)V")
                .unwrap();
            assert_eq!(dex.method(init).unwrap().code.unwrap().ins, 2);
            assert_eq!(dex.original(), input);
            assert!(dex.total_units() > 70);
            if let Some(method) = dex.find_method(home, "advance", "(II)I") {
                let record = dex.method(method).unwrap();
                assert!(record.native() && record.is_static() && record.code.is_none());
            } else {
                assert_eq!(manifest.package.as_str(), "org.example.pages");
            }
        }
    }
    #[test]
    fn verifier_rejects_retargeting_wrong_argument_and_uncalled_constructors() {
        use instruction::{Op, decode};
        let input = raw();
        let file = File::parse(&input).unwrap();
        let owner = file.classes()[0].kind;
        let mid = file
            .find_method(owner, "onCreate", "(Landroid/os/Bundle;)V")
            .unwrap();
        let code = file.method(mid).unwrap().code.unwrap();
        let offset = code.words.as_ptr() as usize - input.as_ptr() as usize;
        let mut start = 0;
        let mut targets = 0;
        let mut reject = |offset: usize, word: u16| {
            let mut bytes = input.clone();
            bytes[offset..offset + 2].copy_from_slice(&word.to_le_bytes());
            checksum(&mut bytes);
            let f = File::parse(&bytes).unwrap();
            assert!(verify::check_all(&f).is_err(), "offset {offset}");
            targets += 1;
        };
        while (start as usize) < code.units() {
            let step = decode(code, start).unwrap();
            let pos = offset + 2 * usize::from(start);
            match step.op {
                Op::If(..) => {
                    reject(pos + 2, 1);
                    reject(pos + 2, 0x7000);
                }
                Op::New(..) => reject(pos, 0x0013), // replace allocation with an integer
                Op::Result { .. } => reject(pos, code.word(start as usize).unwrap() ^ 6),
                Op::Field { .. } => reject(pos + 2, 0xffff),
                Op::Call(..) => reject(pos + 4, 0xffff),
                Op::Return(_) => reject(pos, 0x00),
                _ => (),
            }
            start = step.next;
        }
        let init = file.find_method(owner, "<init>", "()V").unwrap();
        let constructor = file.method(init).unwrap().code.unwrap();
        let entry = constructor.words.as_ptr() as usize - input.as_ptr() as usize;
        reject(entry, 0x000e);
        assert!(targets > 30);
        for i in (0..code.words.len()).step_by(2) {
            let mut bytes = input.clone();
            bytes[offset + i] ^= 0xb3;
            checksum(&mut bytes);
            if let Ok(f) = File::parse(&bytes) {
                let _ = verify::check_all(&f);
            }
        }
    }
    #[test]
    fn bad_order_index_uleb_and_width_after_rechecksumming() {
        let raw = raw();
        let sec = sections(&raw).unwrap();
        for i in [
            36,
            40,
            48,
            52,
            56,
            60,
            76,
            sec[2].off,
            sec[8].off,
            sec[9].off,
            sec[10].off,
            sec[10].off + 2,
            sec[10].off + 8,
            sec[11].off,
        ] {
            let mut changed = raw.clone();
            changed[i..i + 4].fill(255);
            checksum(&mut changed);
            assert!(File::parse(&changed).is_err(), "offset {i}");
        }
        for n in (0..raw.len()).step_by(4) {
            assert!(File::parse(&raw[..n]).is_err());
        }
        for n in (0..raw.len()).step_by(3) {
            let mut changed = raw.clone();
            changed[n] ^= 0xe7;
            assert!(File::parse(&changed).is_err());
            checksum(&mut changed);
            let _ = File::parse(&changed);
        }
    }
}
pub mod instruction;
pub mod verify;
