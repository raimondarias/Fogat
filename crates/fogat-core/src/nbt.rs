//! Minecraft's binary format (NBT), read in place: it says where each value is
//! so that one can be replaced without touching any other byte of the file.

use serde_json::{json, Map, Value};
use std::ops::Range;

pub const BYTE: u8 = 1;
pub const INT: u8 = 3;
pub const TEXT: u8 = 8;
const COMPOUND: u8 = 10;
/// Minecraft's own limit; a file made to break us could go deeper.
const MAX_DEPTH: usize = 512;

/// A named value inside a compound.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub kind: u8,
    /// Where its value is, without its name.
    pub span: Range<usize>,
}

#[derive(Debug, Clone, Copy)]
pub struct Nbt<'a> {
    data: &'a [u8],
    at: usize,
    /// Bedrock writes its numbers the other way round.
    little: bool,
}

impl<'a> Nbt<'a> {
    pub fn new(data: &'a [u8], little: bool) -> Self {
        Self {
            data,
            at: 0,
            little,
        }
    }

    /// Whether it is one whole compound, with nothing missing nor left over.
    pub fn is_whole(mut self) -> bool {
        self.open().is_some() && self.skip(COMPOUND, 0).is_some() && self.at == self.data.len()
    }

    /// What is inside the compound at `path`, from the root.
    pub fn entries(mut self, path: &[&str]) -> Option<Vec<Entry>> {
        self.open()?;
        let mut found = self.compound()?;
        for step in path {
            let next = found
                .into_iter()
                .find(|entry| entry.name == *step && entry.kind == COMPOUND)?;
            self.at = next.span.start;
            found = self.compound()?;
        }
        Some(found)
    }

    /// Everything in it, to look at: what is not a number, a text, a list nor a
    /// compound does not exist in this format.
    pub fn to_json(mut self) -> Option<Value> {
        self.open()?;
        self.value(COMPOUND, 0)
    }

    fn value(&mut self, kind: u8, depth: usize) -> Option<Value> {
        if depth > MAX_DEPTH {
            return None;
        }
        Some(match kind {
            BYTE => json!(self.u8()? as i8),
            2 => json!(self.number(2)? as i16),
            INT => json!(self.number(4)? as i32),
            4 => json!(self.number(8)? as i64),
            5 => json!(f32::from_bits(self.number(4)? as u32)),
            6 => json!(f64::from_bits(self.number(8)?)),
            TEXT => json!(self.text()?),
            7 | 11 | 12 => {
                let each = match kind {
                    7 => BYTE,
                    11 => INT,
                    _ => 4,
                };
                let count = self.length()?;
                Value::Array(
                    (0..count)
                        .map(|_| self.value(each, depth + 1))
                        .collect::<Option<_>>()?,
                )
            }
            9 => {
                let inner = self.u8()?;
                let count = self.length()?;
                if inner == 0 {
                    return Some(json!([]));
                }
                Value::Array(
                    (0..count)
                        .map(|_| self.value(inner, depth + 1))
                        .collect::<Option<_>>()?,
                )
            }
            COMPOUND => {
                let mut map = Map::new();
                loop {
                    let inner = self.u8()?;
                    if inner == 0 {
                        break Value::Object(map);
                    }
                    let name = self.text()?;
                    map.insert(name, self.value(inner, depth + 1)?);
                }
            }
            _ => return None,
        })
    }

    fn number(&mut self, bytes: usize) -> Option<u64> {
        let add = |all: u64, byte: &u8| (all << 8) | u64::from(*byte);
        let raw = self.take(bytes)?;
        Some(if self.little {
            raw.iter().rev().fold(0, add)
        } else {
            raw.iter().fold(0, add)
        })
    }

    pub fn text_at(mut self, entry: &Entry) -> Option<String> {
        self.at = entry.span.start;
        (entry.kind == TEXT).then(|| self.text()).flatten()
    }

    pub fn int_at(mut self, entry: &Entry) -> Option<i32> {
        self.at = entry.span.start;
        match entry.kind {
            BYTE => self.u8().map(|b| i32::from(b as i8)),
            INT => self.int(),
            _ => None,
        }
    }

    /// Goes past the root's kind and name.
    fn open(&mut self) -> Option<()> {
        (self.u8()? == COMPOUND).then_some(())?;
        self.text().map(drop)
    }

    fn compound(&mut self) -> Option<Vec<Entry>> {
        let mut entries = Vec::new();
        loop {
            let kind = self.u8()?;
            if kind == 0 {
                return Some(entries);
            }
            let name = self.text()?;
            let start = self.at;
            self.skip(kind, 1)?;
            entries.push(Entry {
                name,
                kind,
                span: start..self.at,
            });
        }
    }

    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let end = self.at.checked_add(count)?;
        let taken = self.data.get(self.at..end)?;
        self.at = end;
        Some(taken)
    }

    fn u8(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }

    fn int(&mut self) -> Option<i32> {
        let bytes: [u8; 4] = self.take(4)?.try_into().ok()?;
        Some(if self.little {
            i32::from_le_bytes(bytes)
        } else {
            i32::from_be_bytes(bytes)
        })
    }

    fn length(&mut self) -> Option<usize> {
        usize::try_from(self.int()?).ok()
    }

    fn text(&mut self) -> Option<String> {
        let bytes: [u8; 2] = self.take(2)?.try_into().ok()?;
        let length = if self.little {
            u16::from_le_bytes(bytes)
        } else {
            u16::from_be_bytes(bytes)
        };
        let text = self.take(usize::from(length))?;
        Some(String::from_utf8_lossy(text).into_owned())
    }

    fn skip(&mut self, kind: u8, depth: usize) -> Option<()> {
        if depth > MAX_DEPTH {
            return None;
        }
        match kind {
            1 => self.take(1).map(drop),
            2 => self.take(2).map(drop),
            3 | 5 => self.take(4).map(drop),
            4 | 6 => self.take(8).map(drop),
            7 | 11 | 12 => {
                let each = [1, 4, 8][usize::from(kind.saturating_sub(10))];
                let count = self.length()?;
                self.take(count.checked_mul(each)?).map(drop)
            }
            TEXT => self.text().map(drop),
            9 => {
                let inner = self.u8()?;
                let count = self.length()?;
                if inner == 0 {
                    return Some(());
                }
                (0..count).try_for_each(|_| self.skip(inner, depth + 1))
            }
            COMPOUND => loop {
                let inner = self.u8()?;
                if inner == 0 {
                    return Some(());
                }
                self.text()?;
                self.skip(inner, depth + 1)?;
            },
            _ => None,
        }
    }
}
