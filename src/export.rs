//! Writes `.schem` (Sponge v2, for WorldEdit and FAWE) and `.litematic` files.

use crate::blocks::Palette;
use crate::script::Build;
use crate::world::{AIR, Pos};
use anyhow::{Context, Result, bail};
use rustc_hash::FxHashMap;
use std::io::Write;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

pub enum Tag {
    Short(i16),
    Int(i32),
    Long(i64),
    Str(String),
    Bytes(Vec<u8>),
    Ints(Vec<i32>),
    Longs(Vec<i64>),
    List(Vec<Tag>),
    Compound(Vec<(String, Tag)>),
}

fn compound<const N: usize>(items: [(&str, Tag); N]) -> Tag {
    Tag::Compound(items.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

fn write_str(out: &mut Vec<u8>, s: &str) {
    out.extend((s.len() as u16).to_be_bytes());
    out.extend(s.as_bytes());
}

impl Tag {
    fn id(&self) -> u8 {
        match self {
            Tag::Short(_) => 2,
            Tag::Int(_) => 3,
            Tag::Long(_) => 4,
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
            Tag::Short(v) => out.extend(v.to_be_bytes()),
            Tag::Int(v) => out.extend(v.to_be_bytes()),
            Tag::Long(v) => out.extend(v.to_be_bytes()),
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
}

pub fn export(build: &Build, path: &Path) -> Result<()> {
    let name = path
        .file_stem()
        .context("the output path needs a file name")?
        .to_string_lossy()
        .to_string();
    let (min, max) = build.world.bounds().context("nothing to export: the build is empty")?;
    let size: [i32; 3] = std::array::from_fn(|i| max[i] - min[i] + 1);
    let (root, tag) = match path.extension().and_then(|e| e.to_str()) {
        Some("schem") => ("Schematic", schem(build, min, size)?),
        Some("litematic") => ("", litematic(build, min, size, &name)?),
        _ => bail!("the output file must end in .schem or .litematic"),
    };
    let mut raw = vec![10];
    write_str(&mut raw, root);
    tag.write(&mut raw);
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let mut gz = flate2::write::GzEncoder::new(std::fs::File::create(path)?, flate2::Compression::default());
    gz.write_all(&raw)?;
    gz.finish()?;
    Ok(())
}

/// Cells in y, z, x order as indices into a compact palette whose first entry is air.
fn pack(build: &Build, min: Pos, size: Pos) -> (Vec<u32>, Vec<u16>) {
    let [w, h, l] = size.map(|v| v as usize);
    let mut cells = vec![0u32; w * h * l];
    let mut used = vec![AIR];
    let mut index = FxHashMap::default();
    for (p, id) in build.world.cells() {
        if id <= AIR {
            continue;
        }
        let i = *index.entry(id).or_insert_with(|| {
            used.push(id);
            used.len() as u32 - 1
        });
        let [x, y, z] = std::array::from_fn(|a| (p[a] - min[a]) as usize);
        cells[(y * l + z) * w + x] = i;
    }
    (cells, used)
}

fn schem(build: &Build, min: Pos, size: Pos) -> Result<Tag> {
    if size.iter().any(|&s| s > u16::MAX as i32) {
        bail!("too large for .schem");
    }
    let (cells, used) = pack(build, min, size);
    let mut data = Vec::with_capacity(cells.len());
    for mut v in cells {
        while v >= 128 {
            data.push(v as u8 & 127 | 128);
            v >>= 7;
        }
        data.push(v as u8);
    }
    let palette = used
        .iter()
        .enumerate()
        .map(|(i, &id)| (build.palette.states[id as usize].to_string(), Tag::Int(i as i32)));
    Ok(compound([
        ("Version", Tag::Int(2)),
        ("DataVersion", Tag::Int(build.palette.assets.data_version)),
        // WorldEdit pastes relative to the script's 0, 0, 0.
        (
            "Metadata",
            compound([
                ("WEOffsetX", Tag::Int(min[0])),
                ("WEOffsetY", Tag::Int(min[1])),
                ("WEOffsetZ", Tag::Int(min[2])),
            ]),
        ),
        ("Width", Tag::Short(size[0] as u16 as i16)),
        ("Height", Tag::Short(size[1] as u16 as i16)),
        ("Length", Tag::Short(size[2] as u16 as i16)),
        ("Offset", Tag::Ints(min.to_vec())),
        ("PaletteMax", Tag::Int(used.len() as i32)),
        ("Palette", Tag::Compound(palette.collect())),
        ("BlockData", Tag::Bytes(data)),
        ("BlockEntities", Tag::List(vec![])),
    ]))
}

fn litematic(build: &Build, min: Pos, size: Pos, name: &str) -> Result<Tag> {
    let (cells, used) = pack(build, min, size);
    let xyz = |v: Pos| compound([("x", Tag::Int(v[0])), ("y", Tag::Int(v[1])), ("z", Tag::Int(v[2]))]);
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis() as i64;
    let blocks = cells.iter().filter(|&&c| c != 0).count() as i32;
    let volume = cells.len() as i32;
    let region = compound([
        ("Position", xyz([0; 3])),
        ("Size", xyz(size)),
        (
            "BlockStatePalette",
            Tag::List(used.iter().map(|&id| state_tag(&build.palette, id)).collect()),
        ),
        ("BlockStates", Tag::Longs(pack_bits(&cells, used.len()))),
        ("Entities", Tag::List(vec![])),
        ("TileEntities", Tag::List(vec![])),
        ("PendingBlockTicks", Tag::List(vec![])),
        ("PendingFluidTicks", Tag::List(vec![])),
    ]);
    Ok(compound([
        ("Version", Tag::Int(6)),
        ("MinecraftDataVersion", Tag::Int(build.palette.assets.data_version)),
        (
            "Metadata",
            compound([
                ("Name", Tag::Str(name.into())),
                ("Author", Tag::Str("PandaBuild".into())),
                ("Description", Tag::Str(String::new())),
                ("RegionCount", Tag::Int(1)),
                ("TotalBlocks", Tag::Int(blocks)),
                ("TotalVolume", Tag::Int(volume)),
                ("TimeCreated", Tag::Long(now)),
                ("TimeModified", Tag::Long(now)),
                ("EnclosingSize", xyz(size)),
            ]),
        ),
        ("Regions", Tag::Compound(vec![(name.into(), region)])),
    ]))
}

fn state_tag(palette: &Palette, id: u16) -> Tag {
    let s = &palette.states[id as usize];
    let mut items = vec![("Name".to_string(), Tag::Str(format!("minecraft:{}", s.name)))];
    if !s.props.is_empty() {
        items.push((
            "Properties".into(),
            Tag::Compound(s.props.iter().map(|(k, v)| (k.clone(), Tag::Str(v.clone()))).collect()),
        ));
    }
    Tag::Compound(items)
}

/// Litematica packs entries back to back, letting them straddle two longs.
fn pack_bits(cells: &[u32], palette: usize) -> Vec<i64> {
    let bits = (usize::BITS - (palette - 1).leading_zeros()).max(2) as usize;
    let mut longs = vec![0u64; (cells.len() * bits).div_ceil(64)];
    for (i, &v) in cells.iter().enumerate() {
        let (word, shift) = (i * bits / 64, i * bits % 64);
        longs[word] |= (v as u64) << shift;
        if shift + bits > 64 {
            longs[word + 1] |= v as u64 >> (64 - shift);
        }
    }
    longs.into_iter().map(|l| l as i64).collect()
}
