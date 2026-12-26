//! Reads WorldEdit schematics back into blocks.

use crate::blocks::Palette;
use crate::nbt::{self, Tag};
use crate::world::{AIR, Entity, Pos, World};
use anyhow::{Context, Result, bail};
use std::path::Path;

/// Minecraft 1.20.5 changed how items are stored.
const NEW_ITEMS: i64 = 3837;

/// The blocks, contents and entities of a `.schem`, with its lowest corner at 0, 0, 0.
pub fn schem(path: &Path, palette: &mut Palette) -> Result<World> {
    let mut root = nbt::read_tag(path)?;
    // Version 3 wraps everything in one more compound and groups the blocks.
    if let Some(inner) = root.take("Schematic") {
        root = inner;
    }
    let size = |key| -> Result<i32> {
        let side = root
            .get(key)
            .and_then(Tag::int)
            .with_context(|| format!("no {key}: not a .schem file"))?;
        Ok(side as u16 as i32)
    };
    let [width, height, length] = [size("Width")?, size("Height")?, size("Length")?];
    let version = root.get("DataVersion").and_then(Tag::int).unwrap_or(0);
    let entities = root.take("Entities");
    // WorldEdit measures entities from the corner only since version 3.
    let corner = match root.get("Offset") {
        Some(Tag::Ints(p)) if root.get("Version").and_then(Tag::int) < Some(3) => {
            <Pos>::try_from(p.as_slice()).ok().context("damaged offset")?
        }
        _ => [0; 3],
    }
    .map(f64::from);
    let grouped = root.take("Blocks");
    let (mut blocks, cells) = match grouped {
        Some(blocks) => (blocks, "Data"),
        None => (root, "BlockData"),
    };

    let Some(Tag::Compound(names)) = blocks.take("Palette") else {
        bail!("no palette: not a .schem file");
    };
    let mut ids = vec![AIR; names.len()];
    for (name, index) in &names {
        let index = index.int().context("damaged palette")? as usize;
        *ids.get_mut(index).context("damaged palette")? = palette.saved_id(name)?;
    }
    let Some(Tag::Bytes(bytes)) = blocks.take(cells) else {
        bail!("no blocks: not a .schem file");
    };
    let mut world = World::default();
    let mut bytes = bytes.into_iter();
    for y in 0..height {
        for z in 0..length {
            for x in 0..width {
                let mut index = 0;
                for shift in (0..).step_by(7) {
                    let byte = bytes.next().context("the block list ends early")? as usize;
                    if shift > 21 {
                        bail!("damaged block list");
                    }
                    index |= (byte & 127) << shift;
                    if byte < 128 {
                        break;
                    }
                }
                let id = *ids.get(index).context("damaged block list")?;
                if id != AIR {
                    world.set([x, y, z], id);
                }
            }
        }
    }

    // Version 1 calls them TileEntities.
    let contents = blocks.take("BlockEntities").or_else(|| blocks.take("TileEntities"));
    for block in list(contents) {
        let at = position(&block).context("a block's contents have no position")?;
        let data = own_data(block);
        if version < NEW_ITEMS
            && data
                .iter()
                .any(|(k, v)| k == "Items" && matches!(v, Tag::List(l) if !l.is_empty()))
        {
            bail!("it holds items saved before Minecraft 1.20.5. Paste it in a newer version and save it again");
        }
        world.data.insert(at.map(|v| v as i32), data);
    }
    for entity in list(entities) {
        let [x, y, z] = position(&entity).context("an entity has no position")?;
        let id = entity.get("Id").and_then(Tag::str).context("an entity has no id")?;
        world.entities.push(Entity {
            id: id.trim_start_matches("minecraft:").into(),
            at: [x - corner[0] - 0.5, y - corner[1], z - corner[2] - 0.5],
            data: own_data(entity),
        });
    }
    Ok(world)
}

fn list(tag: Option<Tag>) -> Vec<Tag> {
    match tag {
        Some(Tag::List(items)) => items,
        _ => vec![],
    }
}

fn position(tag: &Tag) -> Option<[f64; 3]> {
    match tag.get("Pos")? {
        Tag::Ints(p) => <[i32; 3]>::try_from(p.as_slice()).ok().map(|p: Pos| p.map(f64::from)),
        Tag::List(p) => match p.as_slice() {
            &[Tag::Double(x), Tag::Double(y), Tag::Double(z)] => Some([x, y, z]),
            _ => None,
        },
        _ => None,
    }
}

/// Everything but the id and position, which version 3 keeps apart in `Data`.
fn own_data(mut tag: Tag) -> Vec<(String, Tag)> {
    let Tag::Compound(mut items) = tag.take("Data").unwrap_or(tag) else {
        return vec![];
    };
    items.retain(|(k, _)| !["Id", "id", "Pos", "x", "y", "z", "UUID"].contains(&k.as_str()));
    items
}
