//! Bounded one-word arrays. Handles stay in the ordinary object table.
//! Reference slots are exact String handles or null, never coerced integers.
#![forbid(unsafe_code)]
use super::{
    super::{
        Error, Result,
        dex::{ARRAY_LIMIT, File, INTS_TYPE, STRINGS_TYPE},
    },
    heap::{Body, Heap},
};

#[derive(Clone, Copy)]
pub struct Array {
    length: u8,
    strings: bool,
    values: [i32; ARRAY_LIMIT],
}

impl Array {
    pub(super) fn len(self) -> usize {
        self.length as usize
    }
    pub(super) fn entries(&self) -> &[i32] {
        &self.values[..self.len()]
    }
    pub(super) fn roots(&self) -> &[i32] {
        if self.strings { self.entries() } else { &[] }
    }
    fn index(self, i: i32) -> Result<usize> {
        if (0..i32::from(self.length)).contains(&i) {
            Ok(i as usize)
        } else {
            Err(Error::Bounds)
        }
    }
}

impl Heap {
    pub(super) fn new_array(
        &mut self,
        file: &File<'_>,
        ty: u16,
        count: i32,
        initial: Option<&[i32]>,
    ) -> Result<i32> {
        let strings = match file.ty(ty)? {
            STRINGS_TYPE => true,
            INTS_TYPE => false,
            _ => return Err(Error::InvalidCode),
        };
        if !(0..=ARRAY_LIMIT as i32).contains(&count) {
            return Err(Error::Bounds);
        }
        let mut a = Array {
            length: count as u8,
            strings,
            values: [0; ARRAY_LIMIT],
        };
        if let Some(values) = initial {
            if values.len() != a.len() {
                return Err(Error::InvalidCode);
            }
            for (i, &value) in values.iter().enumerate() {
                self.valid_element(strings, value)?;
                a.values[i] = value;
            }
        }
        self.alloc(ty, Body::Array(a))
    }
    fn valid_element(&self, strings: bool, value: i32) -> Result<()> {
        if strings && value != 0 && !matches!(self.body(value)?, Body::Text(..)) {
            return Err(Error::Execute);
        }
        Ok(())
    }
    pub(super) fn array(&self, handle: i32, strings: Option<bool>) -> Result<Array> {
        match self.body(handle)? {
            Body::Array(a) if strings.is_none_or(|kind| kind == a.strings) => Ok(*a),
            _ => Err(Error::Execute),
        }
    }
    pub(super) fn load_element(&self, handle: i32, index: i32, strings: bool) -> Result<i32> {
        let a = self.array(handle, Some(strings))?;
        Ok(a.values[a.index(index)?])
    }
    pub(super) fn store_element(
        &mut self,
        handle: i32,
        index: i32,
        strings: bool,
        value: i32,
    ) -> Result<()> {
        let i = self.array(handle, Some(strings))?.index(index)?;
        self.valid_element(strings, value)?;
        let Body::Array(a) = self.edit(handle)? else {
            return Err(Error::Execute);
        };
        a.values[i] = value;
        Ok(())
    }
}
