//! Writes `.schem` (Sponge v2, for WorldEdit and FAWE) and `.litematic` files.

use crate::blocks::Palette;
use crate::nbt::{Tag, compound};
use crate::script::Build;
use crate::world::{AIR, Entity, Pos};
use anyhow::{Context, Result, bail};
use rustc_hash::FxHashMap;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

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
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    tag.save(root, path)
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

/// Saves the build the way structure blocks do, for the server's `place template`.
pub fn structure(build: &Build, path: &Path) -> Result<()> {
    let (min, max) = build.world.bounds().context("the build is empty")?;
    let ints = |p: Pos| Tag::List(p.map(Tag::Int).to_vec());
    let mut index = FxHashMap::default();
    let mut palette = vec![];
    let mut blocks = vec![];
    for (p, id) in build.world.cells() {
        if id <= AIR {
            continue;
        }
        let state = *index.entry(id).or_insert_with(|| {
            palette.push(state_tag(&build.palette, id));
            palette.len() as i32 - 1
        });
        let mut block = vec![
            ("state".to_string(), Tag::Int(state)),
            ("pos".into(), ints(std::array::from_fn(|i| p[i] - min[i]))),
        ];
        block.extend(build.world.data.get(&p).map(|d| ("nbt".into(), Tag::Compound(d.clone()))));
        blocks.push(Tag::Compound(block));
    }
    let entities = build.world.entities.iter().map(|e| {
        let at: [f64; 3] = std::array::from_fn(|i| e.corner()[i] - min[i] as f64);
        let mut nbt = vec![("id".to_string(), Tag::Str(format!("minecraft:{}", e.id)))];
        nbt.extend(e.data.clone());
        compound([
            ("pos", Tag::List(at.map(Tag::Double).to_vec())),
            ("blockPos", ints(at.map(|v| v.floor() as i32))),
            ("nbt", Tag::Compound(nbt)),
        ])
    });
    compound([
        ("DataVersion", Tag::Int(build.palette.assets.data_version)),
        ("size", ints(std::array::from_fn(|i| max[i] - min[i] + 1))),
        ("entities", Tag::List(entities.collect())),
        ("palette", Tag::List(palette)),
        ("blocks", Tag::List(blocks)),
    ])
    .save("", path)
}

/// The game's name for the data behind a block, which often covers several blocks.
fn block_entity(name: &str) -> &str {
    match name {
        n if n.ends_with("shulker_box") => "shulker_box",
        n if n.ends_with("copper_chest") => "copper_chest",
        n if n.ends_with("_shelf") => "shelf",
        "bee_nest" => "beehive",
        "spawner" => "mob_spawner",
        n => n,
    }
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
    let block_entities = block_data(build).map(|(p, id, data)| {
        let mut items = vec![
            ("Id".to_string(), Tag::Str(id)),
            (
                "Pos".into(),
                Tag::Ints(std::array::from_fn::<_, 3, _>(|i| p[i] - min[i]).to_vec()),
            ),
        ];
        items.extend(data);
        Tag::Compound(items)
    });
    let block_entities = block_entities.collect();
    let entities = build.world.entities.iter().map(|e| entity(e, "Id", e.corner()));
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
        ("BlockEntities", Tag::List(block_entities)),
        ("Entities", Tag::List(entities.collect())),
    ]))
}

/// Position, id and contents of every block that holds data.
fn block_data(build: &Build) -> impl Iterator<Item = (Pos, String, Vec<(String, Tag)>)> {
    build.world.data.iter().map(|(&p, data)| {
        let name = &build.palette.states[build.world.get(p) as usize].name;
        (p, format!("minecraft:{}", block_entity(name)), data.clone())
    })
}

fn entity(e: &Entity, id_key: &str, at: [f64; 3]) -> Tag {
    let mut items = vec![
        (id_key.to_string(), Tag::Str(format!("minecraft:{}", e.id))),
        ("Pos".into(), Tag::List(at.map(Tag::Double).to_vec())),
    ];
    items.extend(e.data.clone());
    Tag::Compound(items)
}

fn litematic(build: &Build, min: Pos, size: Pos, name: &str) -> Result<Tag> {
    let (cells, used) = pack(build, min, size);
    let xyz = |v: Pos| compound([("x", Tag::Int(v[0])), ("y", Tag::Int(v[1])), ("z", Tag::Int(v[2]))]);
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis() as i64;
    let blocks = cells.iter().filter(|&&c| c != 0).count() as i32;
    let volume = cells.len() as i32;
    let entities = build
        .world
        .entities
        .iter()
        .map(|e| entity(e, "id", std::array::from_fn(|i| e.corner()[i] - min[i] as f64)));
    let tiles = block_data(build).map(|(p, id, data)| {
        let mut items = vec![("id".to_string(), Tag::Str(id))];
        items.extend(
            ["x", "y", "z"]
                .into_iter()
                .zip(0..3)
                .map(|(k, i)| (k.into(), Tag::Int(p[i] - min[i]))),
        );
        items.extend(data);
        Tag::Compound(items)
    });
    let region = compound([
        ("Position", xyz([0; 3])),
        ("Size", xyz(size)),
        (
            "BlockStatePalette",
            Tag::List(used.iter().map(|&id| state_tag(&build.palette, id)).collect()),
        ),
        ("BlockStates", Tag::Longs(pack_bits(&cells, used.len()))),
        ("Entities", Tag::List(entities.collect())),
        ("TileEntities", Tag::List(tiles.collect())),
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
