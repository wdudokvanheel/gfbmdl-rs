//! Minimal FlatBuffers binary reader.
//!
//! This crate intentionally **does not** use the `flatbuffers` Rust crate nor any generated code.
//! We parse the FlatBuffers binary format directly, just enough for the `.gfbmdl` schema used by
//! Game Freak.

use thiserror::Error;

#[derive(Debug, Error)]
pub enum FbError {
    #[error("out of bounds read at {at} (need {need} bytes, len={len})")]
    Oob { at: usize, need: usize, len: usize },
    #[error("invalid root table offset")]
    InvalidRoot,
    #[error("invalid vtable")]
    InvalidVTable,
    #[error("invalid utf-8 string")]
    Utf8(#[from] std::str::Utf8Error),
    #[error("invalid data: {0}")]
    InvalidData(&'static str),
}

pub type Result<T> = std::result::Result<T, FbError>;

#[inline]
fn check(buf: &[u8], at: usize, need: usize) -> Result<()> {
    if at.checked_add(need).map(|e| e <= buf.len()).unwrap_or(false) {
        Ok(())
    } else {
        Err(FbError::Oob { at, need, len: buf.len() })
    }
}

#[inline]
fn read_u16_le(buf: &[u8], at: usize) -> Result<u16> {
    check(buf, at, 2)?;
    Ok(u16::from_le_bytes([buf[at], buf[at + 1]]))
}
#[inline]
fn read_u32_le(buf: &[u8], at: usize) -> Result<u32> {
    check(buf, at, 4)?;
    Ok(u32::from_le_bytes([buf[at], buf[at + 1], buf[at + 2], buf[at + 3]]))
}
#[inline]
fn read_i16_le(buf: &[u8], at: usize) -> Result<i16> {
    check(buf, at, 2)?;
    Ok(i16::from_le_bytes([buf[at], buf[at + 1]]))
}
#[inline]
fn read_i32_le(buf: &[u8], at: usize) -> Result<i32> {
    check(buf, at, 4)?;
    Ok(i32::from_le_bytes([buf[at], buf[at + 1], buf[at + 2], buf[at + 3]]))
}
#[inline]
fn read_f32_le(buf: &[u8], at: usize) -> Result<f32> {
    check(buf, at, 4)?;
    Ok(f32::from_le_bytes([buf[at], buf[at + 1], buf[at + 2], buf[at + 3]]))
}

/// A FlatBuffers file / buffer.
#[derive(Clone, Copy)]
pub struct FlatBuffer<'a> {
    pub bytes: &'a [u8],
}

impl<'a> FlatBuffer<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Self { bytes }
    }

    /// Root table position: u32 at offset 0, relative to 0.
    pub fn root_table(&self) -> Result<Table<'a>> {
        let off = read_u32_le(self.bytes, 0)? as usize;
        if off == 0 || off >= self.bytes.len() {
            return Err(FbError::InvalidRoot);
        }
        Ok(Table { fb: *self, pos: off })
    }

    pub fn u8(&self, at: usize) -> Result<u8> {
        check(self.bytes, at, 1)?;
        Ok(self.bytes[at])
    }
    pub fn u16(&self, at: usize) -> Result<u16> {
        read_u16_le(self.bytes, at)
    }
    pub fn u32(&self, at: usize) -> Result<u32> {
        read_u32_le(self.bytes, at)
    }
    pub fn i16(&self, at: usize) -> Result<i16> {
        read_i16_le(self.bytes, at)
    }
    pub fn i32(&self, at: usize) -> Result<i32> {
        read_i32_le(self.bytes, at)
    }
    pub fn f32(&self, at: usize) -> Result<f32> {
        read_f32_le(self.bytes, at)
    }

    /// Follow a u32 relative offset stored at `at`.
    ///
    /// FlatBuffers uses `0` to mean "null".
    pub fn indirect_opt(&self, at: usize) -> Result<Option<usize>> {
        let rel = self.u32(at)? as usize;
        if rel == 0 {
            return Ok(None);
        }
        let pos = at + rel;
        if pos >= self.bytes.len() {
            return Err(FbError::Oob { at: pos, need: 1, len: self.bytes.len() });
        }
        Ok(Some(pos))
    }

    /// Like [`indirect_opt`] but returns an error on null.
    pub fn indirect(&self, at: usize) -> Result<usize> {
        self.indirect_opt(at)?.ok_or(FbError::InvalidRoot)
    }

    pub fn string_at(&self, at: usize) -> Result<String> {
        let s_pos = self.indirect(at)?;
        let len = self.u32(s_pos)? as usize;
        let start = s_pos + 4;
        check(self.bytes, start, len)?;
        let s = std::str::from_utf8(&self.bytes[start..start + len])?;
        Ok(s.to_string())
    }

    pub fn vector_pos_len(&self, at: usize) -> Result<(usize, usize)> {
        let vpos = self.indirect(at)?;
        let count = self.u32(vpos)? as usize;
        Ok((vpos + 4, count))
    }
}

/// A FlatBuffers table at absolute position `pos`.
#[derive(Clone, Copy)]
pub struct Table<'a> {
    pub fb: FlatBuffer<'a>,
    pub pos: usize,
}

impl<'a> Table<'a> {
    fn vtable_pos(&self) -> Result<usize> {
        let vtoff = self.fb.i32(self.pos)?;
        if vtoff == 0 {
            return Err(FbError::InvalidVTable);
        }
        let vpos_i = (self.pos as i64) - (vtoff as i64);
        if vpos_i < 0 {
            return Err(FbError::InvalidVTable);
        }
        let vpos = vpos_i as usize;
        // validate minimal vtable
        let vtsz = self.fb.u16(vpos)? as usize;
        if vtsz < 4 || vpos + vtsz > self.fb.bytes.len() {
            return Err(FbError::InvalidVTable);
        }
        Ok(vpos)
    }

    /// Return the field offset relative to the table start for a given vtable offset.
    pub fn field_offset(&self, voffset: u16) -> Result<Option<usize>> {
        let vpos = self.vtable_pos()?;
        let vtsz = self.fb.u16(vpos)? as usize;
        let entry_off = vpos + voffset as usize;
        if entry_off + 2 > vpos + vtsz {
            return Ok(None);
        }
        let rel = self.fb.u16(entry_off)? as usize;
        if rel == 0 { Ok(None) } else { Ok(Some(rel)) }
    }

    #[inline]
    fn abs(&self, rel: usize) -> usize {
        self.pos + rel
    }

    pub fn get_u8(&self, voffset: u16, default: u8) -> Result<u8> {
        match self.field_offset(voffset)? {
            Some(rel) => self.fb.u8(self.abs(rel)),
            None => Ok(default),
        }
    }

    pub fn get_u32(&self, voffset: u16, default: u32) -> Result<u32> {
        match self.field_offset(voffset)? {
            Some(rel) => self.fb.u32(self.abs(rel)),
            None => Ok(default),
        }
    }

    pub fn get_i16(&self, voffset: u16, default: i16) -> Result<i16> {
        match self.field_offset(voffset)? {
            Some(rel) => self.fb.i16(self.abs(rel)),
            None => Ok(default),
        }
    }

    pub fn get_i32(&self, voffset: u16, default: i32) -> Result<i32> {
        match self.field_offset(voffset)? {
            Some(rel) => self.fb.i32(self.abs(rel)),
            None => Ok(default),
        }
    }

    pub fn get_f32(&self, voffset: u16, default: f32) -> Result<f32> {
        match self.field_offset(voffset)? {
            Some(rel) => self.fb.f32(self.abs(rel)),
            None => Ok(default),
        }
    }

    pub fn get_string(&self, voffset: u16) -> Result<Option<String>> {
        match self.field_offset(voffset)? {
            Some(rel) => {
                let at = self.abs(rel);
                match self.fb.indirect_opt(at)? {
                    Some(_) => self.fb.string_at(at).map(Some),
                    None => Ok(None),
                }
            }
            None => Ok(None),
        }
    }

    pub fn get_table(&self, voffset: u16) -> Result<Option<Table<'a>>> {
        match self.field_offset(voffset)? {
            Some(rel) => {
                let at = self.abs(rel);
                match self.fb.indirect_opt(at)? {
                    Some(pos) => Ok(Some(Table { fb: self.fb, pos })),
                    None => Ok(None),
                }
            }
            None => Ok(None),
        }
    }

    pub fn get_vector(&self, voffset: u16) -> Result<Option<Vector<'a>>> {
        match self.field_offset(voffset)? {
            Some(rel) => {
                let at = self.abs(rel);
                match self.fb.indirect_opt(at)? {
                    Some(_) => {
                        let (data_pos, len) = self.fb.vector_pos_len(at)?;
                        Ok(Some(Vector { fb: self.fb, data_pos, len }))
                    }
                    None => Ok(None),
                }
            }
            None => Ok(None),
        }
    }

    /// Inline struct at the field location.
    pub fn get_struct_pos(&self, voffset: u16) -> Result<Option<usize>> {
        Ok(self.field_offset(voffset)?.map(|rel| self.abs(rel)))
    }
}

/// A FlatBuffers vector.
#[derive(Clone, Copy)]
pub struct Vector<'a> {
    pub fb: FlatBuffer<'a>,
    pub data_pos: usize,
    pub len: usize,
}

impl<'a> Vector<'a> {
    pub fn len(&self) -> usize {
        self.len
    }

    pub fn table_at(&self, index: usize) -> Result<Table<'a>> {
        let at = self.data_pos + index * 4;
        let pos = self.fb.indirect(at)?;
        Ok(Table { fb: self.fb, pos })
    }

    pub fn u8_at(&self, index: usize) -> Result<u8> {
        self.fb.u8(self.data_pos + index)
    }

    pub fn u16_at(&self, index: usize) -> Result<u16> {
        self.fb.u16(self.data_pos + index * 2)
    }

    pub fn bytes_at(&self, byte_off: usize, byte_len: usize) -> Result<&'a [u8]> {
        check(self.fb.bytes, self.data_pos + byte_off, byte_len)?;
        Ok(&self.fb.bytes[self.data_pos + byte_off..self.data_pos + byte_off + byte_len])
    }
}
