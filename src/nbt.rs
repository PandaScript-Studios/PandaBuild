//! Named binary tags, written to and read from files.

use anyhow::{Context, Result, bail};
use serde_json::Value;
use std::io::Read;
use std::path::Path;

#[derive(Clone, Debug)]
pub enum Tag {
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    Str(String),
    Bytes(Vec<u8>),
    Ints(Vec<i32>),
    Longs(Vec<i64>),
    List(Vec<Tag>),
    Compound(Vec<(String, Tag)>),
}

pub fn compound<const N: usize>(items: [(&str, Tag); N]) -> Tag {
    Tag::Compound(items.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

fn write_str(out: &mut Vec<u8>, s: &str) {
    out.extend((s.len() as u16).to_be_bytes());
    out.extend(s.as_bytes());
}

impl Tag {
    pub fn get(&self, key: &str) -> Option<&Tag> {
        match self {
            Tag::Compound(items) => items.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    /// Removes a value from a compound and returns it.
    pub fn take(&mut self, key: &str) -> Option<Tag> {
        match self {
            Tag::Compound(items) => {
                let i = items.iter().position(|(k, _)| k == key)?;
                Some(items.swap_remove(i).1)
            }
            _ => None,
        }
    }

    pub fn int(&self) -> Option<i64> {
        match *self {
            Tag::Byte(v) => Some(v.into()),
            Tag::Short(v) => Some(v.into()),
            Tag::Int(v) => Some(v.into()),
            Tag::Long(v) => Some(v),
            _ => None,
        }
    }

    pub fn str(&self) -> Option<&str> {
        match self {
            Tag::Str(s) => Some(s),
            _ => None,
        }
    }

    fn id(&self) -> u8 {
        match self {
            Tag::Byte(_) => 1,
            Tag::Short(_) => 2,
            Tag::Int(_) => 3,
            Tag::Long(_) => 4,
            Tag::Float(_) => 5,
            Tag::Double(_) => 6,
            Tag::Bytes(_) => 7,
            Tag::Str(_) => 8,
            Tag::List(_) => 9,
            Tag::Compound(_) => 10,
            Tag::Ints(_) => 11,
            Tag::Longs(_) => 12,
        }
    }

    fn write(&self, out: &mut Vec<u8>) {
        match self {
            Tag::Byte(v) => out.extend(v.to_be_bytes()),
            Tag::Short(v) => out.extend(v.to_be_bytes()),
            Tag::Int(v) => out.extend(v.to_be_bytes()),
            Tag::Long(v) => out.extend(v.to_be_bytes()),
            Tag::Float(v) => out.extend(v.to_be_bytes()),
            Tag::Double(v) => out.extend(v.to_be_bytes()),
            Tag::Str(s) => write_str(out, s),
            Tag::Bytes(b) => {
                out.extend((b.len() as i32).to_be_bytes());
                out.extend(b);
            }
            Tag::Ints(l) => {
                out.extend((l.len() as i32).to_be_bytes());
                l.iter().for_each(|v| out.extend(v.to_be_bytes()));
            }
            Tag::Longs(l) => {
                out.extend((l.len() as i32).to_be_bytes());
                l.iter().for_each(|v| out.extend(v.to_be_bytes()));
            }
            Tag::List(l) => {
                out.push(l.first().map_or(0, Tag::id));
                out.extend((l.len() as i32).to_be_bytes());
                l.iter().for_each(|t| t.write(out));
            }
            Tag::Compound(items) => {
                for (k, v) in items {
                    out.push(v.id());
                    write_str(out, k);
                    v.write(out);
                }
                out.push(0);
            }
        }
    }

    /// Writes this compound as a gzipped file.
    pub fn save(&self, root: &str, path: &std::path::Path) -> Result<()> {
        let mut raw = vec![10];
        write_str(&mut raw, root);
        self.write(&mut raw);
        let mut gz = flate2::write::GzEncoder::new(std::fs::File::create(path)?, flate2::Compression::default());
        std::io::Write::write_all(&mut gz, &raw)?;
        gz.finish()?;
        Ok(())
    }
}

/// Reads a compressed NBT file, such as the ones a server saves.
pub fn read(path: &Path) -> Result<Value> {
    Ok(json(read_tag(path)?))
}

/// The same, keeping the exact type of every value.
pub fn read_tag(path: &Path) -> Result<Tag> {
    let mut bytes = vec![];
    flate2::read::GzDecoder::new(std::fs::File::open(path)?).read_to_end(&mut bytes)?;
    let mut from = &bytes[..];
    let [kind] = take(&mut from)?;
    text(&mut from)?;
    value(kind, &mut from)
}

pub fn json(tag: Tag) -> Value {
    match tag {
        Tag::Byte(v) => v.into(),
        Tag::Short(v) => v.into(),
        Tag::Int(v) => v.into(),
        Tag::Long(v) => v.into(),
        Tag::Float(v) => v.into(),
        Tag::Double(v) => v.into(),
        Tag::Str(v) => v.into(),
        Tag::Bytes(v) => v.into_iter().map(|b| b as i8).collect(),
        Tag::Ints(v) => v.into(),
        Tag::Longs(v) => v.into(),
        Tag::List(v) => v.into_iter().map(json).collect(),
        Tag::Compound(v) => v.into_iter().map(|(k, v)| (k, json(v))).collect(),
    }
}

fn take<const N: usize>(from: &mut &[u8]) -> Result<[u8; N]> {
    let (head, rest) = from.split_first_chunk().context("NBT file ends early")?;
    *from = rest;
    Ok(*head)
}

fn text(from: &mut &[u8]) -> Result<String> {
    let size = u16::from_be_bytes(take(from)?) as usize;
    let (head, rest) = from.split_at_checked(size).context("NBT file ends early")?;
    *from = rest;
    Ok(String::from_utf8_lossy(head).into_owned())
}

fn many<T>(from: &mut &[u8], one: impl Fn(&mut &[u8]) -> Result<T>) -> Result<Vec<T>> {
    let size = i32::from_be_bytes(take(from)?);
    (0..size).map(|_| one(from)).collect()
}

fn value(kind: u8, from: &mut &[u8]) -> Result<Tag> {
    Ok(match kind {
        1 => Tag::Byte(i8::from_be_bytes(take(from)?)),
        2 => Tag::Short(i16::from_be_bytes(take(from)?)),
        3 => Tag::Int(i32::from_be_bytes(take(from)?)),
        4 => Tag::Long(i64::from_be_bytes(take(from)?)),
        5 => Tag::Float(f32::from_be_bytes(take(from)?)),
        6 => Tag::Double(f64::from_be_bytes(take(from)?)),
        7 => Tag::Bytes(many(from, |f| Ok(take::<1>(f)?[0]))?),
        8 => Tag::Str(text(from)?),
        9 => {
            let [kind] = take(from)?;
            Tag::List(many(from, |f| value(kind, f))?)
        }
        10 => {
            let mut items = vec![];
            loop {
                let [kind] = take(from)?;
                if kind == 0 {
                    break Tag::Compound(items);
                }
                items.push((text(from)?, value(kind, from)?));
            }
        }
        11 => Tag::Ints(many(from, |f| Ok(i32::from_be_bytes(take(f)?)))?),
        12 => Tag::Longs(many(from, |f| Ok(i64::from_be_bytes(take(f)?)))?),
        // An empty list may have the end tag as its kind, and never asks for a value.
        _ => bail!("unknown NBT tag {kind}"),
    })
}
