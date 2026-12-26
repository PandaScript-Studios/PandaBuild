//! Named binary tags, written to and read from files.

use anyhow::{Context, Result, bail};
use serde_json::{Map, Value};
use std::io::Read;
use std::path::Path;

#[derive(Clone, Debug)]
pub enum Tag {
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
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
    fn id(&self) -> u8 {
        match self {
            Tag::Byte(_) => 1,
            Tag::Short(_) => 2,
            Tag::Int(_) => 3,
            Tag::Long(_) => 4,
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
    let mut bytes = vec![];
    flate2::read::GzDecoder::new(std::fs::File::open(path)?).read_to_end(&mut bytes)?;
    let mut from = &bytes[..];
    let [kind] = take(&mut from)?;
    text(&mut from)?;
    value(kind, &mut from)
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

fn value(kind: u8, from: &mut &[u8]) -> Result<Value> {
    let list = |kind: u8, from: &mut &[u8]| -> Result<Value> {
        let size = i32::from_be_bytes(take(from)?);
        (0..size).map(|_| value(kind, from)).collect()
    };
    Ok(match kind {
        1 => i8::from_be_bytes(take(from)?).into(),
        2 => i16::from_be_bytes(take(from)?).into(),
        3 => i32::from_be_bytes(take(from)?).into(),
        4 => i64::from_be_bytes(take(from)?).into(),
        5 => f32::from_be_bytes(take(from)?).into(),
        6 => f64::from_be_bytes(take(from)?).into(),
        7 => list(1, from)?,
        8 => text(from)?.into(),
        9 => {
            let [kind] = take(from)?;
            list(kind, from)?
        }
        10 => {
            let mut map = Map::new();
            loop {
                let [kind] = take(from)?;
                if kind == 0 {
                    break map.into();
                }
                let key = text(from)?;
                map.insert(key, value(kind, from)?);
            }
        }
        11 => list(3, from)?,
        12 => list(4, from)?,
        // An empty list may have the end tag as its kind, and never asks for a value.
        _ => bail!("unknown NBT tag {kind}"),
    })
}
