//! Reads block states, models and textures from the user's own Minecraft jar.

use anyhow::{Context, Result, anyhow, bail};
use rustc_hash::FxHashMap;
use serde_json::Value;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::path::{Path, PathBuf};

pub type V3 = [f32; 3];
pub fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
pub fn norm(a: V3) -> V3 {
    let l = dot(a, a).sqrt();
    a.map(|v| v / l)
}

/// Down, up, north, south, west, east.
pub const DIRS: [[i32; 3]; 6] = [[0, -1, 0], [0, 1, 0], [0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]];
pub const DIR_NAMES: [&str; 6] = ["down", "up", "north", "south", "west", "east"];

pub struct Texture {
    pub size: usize,
    /// Linear RGB plus alpha.
    pub pixels: Vec<[f32; 4]>,
}

#[derive(Clone)]
pub struct Quad {
    pub origin: V3,
    pub edge_u: V3,
    pub edge_v: V3,
    pub normal: V3,
    pub uv: [f32; 2],
    pub uv_u: [f32; 2],
    pub uv_v: [f32; 2],
    pub texture: usize,
    pub tint: V3,
    /// Index into `DIRS` when the face lies on the block boundary.
    pub cull: Option<usize>,
    /// Lit as if facing up, like plants and torches.
    pub flat: bool,
}

/// Everything the renderer and connection pass need to know about one block state.
pub struct BlockInfo {
    pub variants: Vec<Vec<Quad>>,
    /// Fills its cell on all six sides.
    pub full: bool,
    pub opaque: bool,
    pub light: u8,
    pub color: V3,
}

#[derive(Clone, PartialEq, Debug)]
pub struct BlockState {
    pub name: String,
    pub props: BTreeMap<String, String>,
}

impl BlockState {
    pub fn prop(&self, key: &str) -> &str {
        self.props.get(key).map_or("", |v| v)
    }
}

impl std::fmt::Display for BlockState {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "minecraft:{}", self.name)?;
        if !self.props.is_empty() {
            let props: Vec<_> = self.props.iter().map(|(k, v)| format!("{k}={v}")).collect();
            write!(f, "[{}]", props.join(","))?;
        }
        Ok(())
    }
}

pub struct Assets {
    pub jar: PathBuf,
    files: FxHashMap<String, Vec<u8>>,
    pub version: String,
    pub data_version: i32,
    textures: RefCell<(FxHashMap<String, usize>, Vec<Texture>)>,
}

const NOT_BLOCKS: [&str; 2] = ["item_frame", "glow_item_frame"];

impl Assets {
    pub fn load(jar: Option<PathBuf>) -> Result<Self> {
        let jar = match jar {
            Some(jar) => jar,
            None => newest_jar()?,
        };
        let file = std::fs::File::open(&jar).with_context(|| format!("opening {}", jar.display()))?;
        let mut zip = zip::ZipArchive::new(file)?;
        let mut files = FxHashMap::default();
        for i in 0..zip.len() {
            let mut entry = zip.by_index(i)?;
            let name = entry.name()?.to_string();
            let wanted = ["blockstates/", "models/block/", "textures/block/", "items/"];
            let short = name.strip_prefix("assets/minecraft/").unwrap_or(&name).to_string();
            if short == "version.json" || wanted.iter().any(|w| short.starts_with(w)) {
                let mut data = Vec::new();
                entry.read_to_end(&mut data)?;
                files.insert(short, data);
            }
        }
        let version: Value = serde_json::from_slice(
            files
                .get("version.json")
                .with_context(|| format!("{} is not a Minecraft client jar", jar.display()))?,
        )?;
        if !files.contains_key("blockstates/stone.json") {
            bail!(
                "{} has no block assets; it must be a client jar, not a server jar",
                jar.display()
            );
        }
        Ok(Self {
            jar,
            files,
            version: version["name"].as_str().context("version.json has no name")?.into(),
            data_version: version["world_version"]
                .as_i64()
                .context("version.json has no world_version")? as i32,
            textures: Default::default(),
        })
    }

    fn json(&self, path: &str) -> Result<Value> {
        let data = self.files.get(path).with_context(|| format!("missing {path}"))?;
        serde_json::from_slice(data).with_context(|| format!("reading {path}"))
    }

    pub fn block_names(&self) -> Vec<String> {
        let mut names: Vec<_> = self
            .files
            .keys()
            .filter_map(|f| f.strip_prefix("blockstates/")?.strip_suffix(".json"))
            .filter(|n| !NOT_BLOCKS.contains(n))
            .map(String::from)
            .collect();
        names.sort();
        names
    }

    /// Properties the block's own state file mentions, with their values.
    pub fn properties(&self, name: &str) -> Result<BTreeMap<String, BTreeSet<String>>> {
        let def = self.json(&format!("blockstates/{name}.json"))?;
        let mut props: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let mut add = |k: &str, v: &str| {
            for v in v.split('|') {
                props.entry(k.into()).or_default().insert(v.into());
            }
        };
        if let Some(variants) = def["variants"].as_object() {
            for key in variants.keys().filter(|k| !k.is_empty()) {
                for pair in key.split(',') {
                    let (k, v) = pair.split_once('=').context("malformed variant key")?;
                    add(k, v);
                }
            }
        }
        fn conditions(when: &Value, add: &mut dyn FnMut(&str, &str)) {
            for (k, v) in when.as_object().into_iter().flatten() {
                match v {
                    Value::Array(list) => list.iter().for_each(|w| conditions(w, add)),
                    Value::String(s) => add(k, s),
                    other => add(k, &other.to_string()),
                }
            }
        }
        for part in def["multipart"].as_array().into_iter().flatten() {
            conditions(&part["when"], &mut add);
        }
        for (key, values) in &mut props {
            // The first petal or leaf is drawn unconditionally, so no condition names it.
            if key == "flower_amount" || key == "segment_amount" {
                values.insert("1".into());
            }
            if values.contains("true") {
                values.insert("false".into());
            }
            if values.contains("low") || values.contains("tall") {
                values.insert("none".into());
            }
        }
        for (k, values) in extra_properties(name) {
            props
                .entry(k.into())
                .or_insert_with(|| values.iter().map(|v| v.to_string()).collect());
        }
        Ok(props)
    }

    /// Parses `name[prop=value]`, checks it against the game and fills in defaults.
    /// A block as the game saved it, including properties that don't change how it looks.
    pub fn parse_saved(&self, text: &str) -> Result<BlockState> {
        let (name, props) = text.split_once('[').unwrap_or((text, ""));
        let mut state = self.parse(name)?;
        for pair in props.trim_end_matches(']').split(',').filter(|p| !p.is_empty()) {
            let (k, v) = pair.split_once('=').with_context(|| format!("damaged block \"{text}\""))?;
            state.props.insert(k.into(), v.into());
        }
        Ok(state)
    }

    pub fn parse(&self, text: &str) -> Result<BlockState> {
        let text = text.trim();
        let text = text.strip_prefix("minecraft:").unwrap_or(text);
        let (name, given) = match text.split_once('[') {
            Some((n, rest)) => (n, rest.strip_suffix(']').ok_or_else(|| anyhow!("missing ] in \"{text}\""))?),
            None => (text, ""),
        };
        if !self.files.contains_key(&format!("blockstates/{name}.json")) || NOT_BLOCKS.contains(&name) {
            bail!(
                "unknown block \"{name}\" in Minecraft {}. Close names: {}",
                self.version,
                self.similar(name).join(", ")
            );
        }
        let known = self.properties(name)?;
        let mut props = BTreeMap::new();
        for (k, values) in &known {
            if let Some(v) = default_value(name, k, values) {
                props.insert(k.clone(), v);
            }
        }
        for pair in given.split(',').filter(|p| !p.trim().is_empty()) {
            let (k, v) = pair
                .split_once('=')
                .ok_or_else(|| anyhow!("expected prop=value in \"{text}\""))?;
            let (k, v) = (k.trim(), v.trim());
            if k == "waterlogged" && (v == "true" || v == "false") {
                props.insert(k.into(), v.into());
                continue;
            }
            let values = known.get(k).ok_or_else(|| {
                anyhow!(
                    "{name} has no property \"{k}\". It has: {}",
                    known.keys().cloned().collect::<Vec<_>>().join(", ")
                )
            })?;
            if !values.contains(v) {
                bail!(
                    "{name}[{k}] can't be \"{v}\". Values: {}",
                    values.iter().cloned().collect::<Vec<_>>().join(", ")
                );
            }
            props.insert(k.into(), v.into());
        }
        Ok(BlockState {
            name: name.into(),
            props,
        })
    }

    /// Checks an item name. Versions before 1.21.4 don't list their items, so anything passes there.
    pub fn check_item(&self, name: &str) -> Result<()> {
        if self.files.contains_key("items/stick.json") && !self.files.contains_key(&format!("items/{name}.json")) {
            bail!("unknown item \"{name}\" in Minecraft {}", self.version);
        }
        Ok(())
    }

    fn similar(&self, name: &str) -> Vec<String> {
        let words: Vec<_> = name.split('_').collect();
        let mut scored: Vec<_> = self
            .block_names()
            .into_iter()
            .map(|n| (n.split('_').filter(|w| words.contains(w)).count(), edit_distance(&n, name), n))
            .collect();
        scored.sort_by_key(|(shared, distance, _)| *distance as i32 - 3 * *shared as i32);
        scored.into_iter().take(6).map(|s| s.2).collect()
    }

    fn texture(&self, name: &str) -> Result<usize> {
        let name = name.strip_prefix("minecraft:").unwrap_or(name);
        if let Some(&id) = self.textures.borrow().0.get(name) {
            return Ok(id);
        }
        let path = format!("textures/{name}.png");
        let data = self.files.get(&path).with_context(|| format!("missing {path}"))?;
        let img = image::load_from_memory(data)?.to_rgba8();
        // Animated textures stack their frames vertically; the first one is enough.
        let size = img.width().min(img.height()) as usize;
        let pixels = (0..size * size)
            .map(|i| {
                let p = img.get_pixel((i % size) as u32, (i / size) as u32).0;
                [to_linear(p[0]), to_linear(p[1]), to_linear(p[2]), p[3] as f32 / 255.0]
            })
            .collect();
        let mut store = self.textures.borrow_mut();
        let id = store.1.len();
        store.1.push(Texture { size, pixels });
        store.0.insert(name.into(), id);
        Ok(id)
    }

    pub fn textures(&self) -> std::cell::Ref<'_, Vec<Texture>> {
        std::cell::Ref::map(self.textures.borrow(), |t| &t.1)
    }

    /// Flattens a model's parent chain into (elements, textures).
    fn model(&self, name: &str) -> Result<(Vec<Value>, BTreeMap<String, String>)> {
        let mut elements = None;
        let mut textures = BTreeMap::new();
        let mut next = Some(name.to_string());
        while let Some(name) = next {
            let name = name.strip_prefix("minecraft:").unwrap_or(&name).to_string();
            if name.starts_with("builtin/") {
                break;
            }
            let model = self.json(&format!("models/{name}.json"))?;
            for (k, v) in model["textures"].as_object().into_iter().flatten() {
                let v = v.as_str().or(v["sprite"].as_str()).context("malformed texture")?;
                textures.entry(k.clone()).or_insert_with(|| v.to_string());
            }
            if elements.is_none() {
                elements = model["elements"].as_array().cloned();
            }
            next = model["parent"].as_str().map(String::from);
        }
        Ok((elements.unwrap_or_default(), textures))
    }

    pub fn info(&self, state: &BlockState) -> Result<BlockInfo> {
        let variants = match state.name.as_str() {
            "air" | "cave_air" | "void_air" => vec![],
            "water" => vec![self.fluid("block/water_still", srgb(0x3F76E4), 14.0)?],
            "lava" => vec![self.fluid("block/lava_still", [1.0; 3], 14.0)?],
            _ => self.variants(state)?,
        };
        Ok(self.describe(state, variants))
    }

    /// Fluid with more fluid on top, which fills the whole cell.
    pub fn full_fluid(&self, state: &BlockState) -> Result<BlockInfo> {
        let quads = match state.name.as_str() {
            "water" => self.fluid("block/water_still", srgb(0x3F76E4), 16.0)?,
            _ => self.fluid("block/lava_still", [1.0; 3], 16.0)?,
        };
        Ok(self.describe(state, vec![quads]))
    }

    fn describe(&self, state: &BlockState, variants: Vec<Vec<Quad>>) -> BlockInfo {
        let textures = self.textures.borrow();
        let (mut full, mut opaque) = (false, false);
        let mut color = [0.0; 3];
        if let Some(quads) = variants.first() {
            let covers = |q: &&Quad| q.cull.is_some() && dot(q.edge_u, q.edge_u) > 0.99 && dot(q.edge_v, q.edge_v) > 0.99;
            full = (0..6).all(|d| quads.iter().filter(covers).any(|q| q.cull == Some(d)));
            let solid = |q: &Quad| textures.1[q.texture].pixels.iter().all(|p| p[3] > 0.99);
            opaque = full && (0..6).all(|d| quads.iter().filter(covers).any(|q| q.cull == Some(d) && solid(q)));
            let mut weight = 0.0;
            for q in quads {
                for p in &textures.1[q.texture].pixels {
                    for c in 0..3 {
                        color[c] += p[c] * q.tint[c] * p[3];
                    }
                    weight += p[3];
                }
            }
            color = color.map(|c| if weight > 0.0 { c / weight } else { 0.0 });
        }
        BlockInfo {
            variants,
            full,
            opaque,
            light: light_level(state),
            color,
        }
    }

    fn fluid(&self, texture: &str, tint: V3, height: f32) -> Result<Vec<Quad>> {
        let texture = self.texture(texture)?;
        Ok((1..6)
            .map(|d| {
                face(
                    d,
                    [0.0; 3],
                    [16.0, height, 16.0],
                    None,
                    0,
                    texture,
                    tint,
                    (height == 16.0 || d > 1).then_some(d),
                )
            })
            .collect())
    }

    fn variants(&self, state: &BlockState) -> Result<Vec<Vec<Quad>>> {
        let def = self.json(&format!("blockstates/{}.json", state.name))?;
        let list = |v: &Value| -> Vec<Value> { v.as_array().cloned().unwrap_or_else(|| vec![v.clone()]) };
        if let Some(variants) = def["variants"].as_object() {
            let matches = |key: &str| {
                key.is_empty()
                    || key
                        .split(',')
                        .all(|p| p.split_once('=').is_some_and(|(k, v)| state.prop(k) == v))
            };
            let (_, models) = variants
                .iter()
                .find(|(k, _)| matches(k))
                .with_context(|| format!("no model for {state}"))?;
            return list(models).iter().map(|m| self.placed_model(state, m)).collect();
        }
        fn applies(state: &BlockState, when: &Value) -> bool {
            when.as_object().is_none_or(|when| {
                when.iter().all(|(k, v)| match (k.as_str(), v) {
                    ("OR", Value::Array(l)) => l.iter().any(|w| applies(state, w)),
                    ("AND", Value::Array(l)) => l.iter().all(|w| applies(state, w)),
                    (_, Value::String(s)) => s.split('|').any(|s| s == state.prop(k)),
                    (_, Value::Bool(b)) => state.prop(k) == if *b { "true" } else { "false" },
                    _ => false,
                })
            })
        }
        let mut quads = vec![];
        for part in def["multipart"].as_array().context("block state has no models")? {
            if applies(state, &part["when"]) {
                quads.extend(self.placed_model(state, &list(&part["apply"])[0])?);
            }
        }
        Ok(vec![quads])
    }

    fn placed_model(&self, state: &BlockState, placed: &Value) -> Result<Vec<Quad>> {
        let (elements, textures) = self.model(placed["model"].as_str().context("variant has no model")?)?;
        if elements.is_empty() {
            return self.entity_block(state, &textures);
        }
        let resolve = |name: &str| -> Result<usize> {
            let mut name = name;
            // Newer versions sometimes leave out the # when one texture points to another.
            while name.starts_with('#') || textures.contains_key(name) {
                let key = name.trim_start_matches('#');
                name = textures
                    .get(key)
                    .with_context(|| format!("unresolved texture #{key} on {}", state.name))?;
            }
            self.texture(name)
        };
        let (rx, ry) = (placed["x"].as_i64().unwrap_or(0) / 90, placed["y"].as_i64().unwrap_or(0) / 90);
        let uvlock = placed["uvlock"].as_bool().unwrap_or(false);
        let mut quads = vec![];
        for element in &elements {
            let (from, to) = (vec3(&element["from"])?, vec3(&element["to"])?);
            for (dir, f) in element["faces"].as_object().context("element has no faces")? {
                let d = DIR_NAMES.iter().position(|n| n == dir).context("bad face name")?;
                let uv = f["uv"]
                    .as_array()
                    .map(|a| [0, 1, 2, 3].map(|i| a[i].as_f64().unwrap_or(0.0) as f32));
                let tint = if f.get("tintindex").is_some() {
                    tint(&state.name)
                } else {
                    [1.0; 3]
                };
                let turns = f["rotation"].as_i64().unwrap_or(0) / 90;
                let cull = f["cullface"].as_str().map(|_| d);
                let mut q = face(
                    d,
                    from,
                    to,
                    uv,
                    turns as usize,
                    resolve(f["texture"].as_str().context("face has no texture")?)?,
                    tint,
                    cull,
                );
                q.flat = element["shade"].as_bool() == Some(false);
                if element["rotation"]["angle"].is_number() {
                    tilt(&mut q, &element["rotation"])?;
                }
                for _ in 0..rx {
                    turn(&mut q, |v| [v[0], v[2], -v[1]]);
                }
                for _ in 0..ry {
                    turn(&mut q, |v| [-v[2], v[1], v[0]]);
                }
                if uvlock {
                    lock_uv(&mut q);
                }
                quads.push(q);
            }
        }
        Ok(quads)
    }

    /// Chests, beds, banners and the like are drawn by game code, not models, so approximate them with boxes.
    fn entity_block(&self, state: &BlockState, textures: &BTreeMap<String, String>) -> Result<Vec<Quad>> {
        let n = state.name.as_str();
        let color = |suffix: &str| n.strip_suffix(suffix).map(|c| format!("block/{c}_wool"));
        let particle = textures.get("particle").map(String::as_str);
        type Box3 = ([f32; 3], [f32; 3]);
        let (boxes, texture): (Vec<Box3>, String) = if let Some(wool) = color("_wall_banner") {
            (vec![([1.0, 0.0, 14.0], [15.0, 15.0, 15.5])], wool)
        } else if let Some(wool) = color("_banner") {
            (vec![([1.0, 1.0, 7.0], [15.0, 16.0, 8.0])], wool)
        } else if let Some(wool) = color("_bed") {
            (vec![([0.0, 3.0, 0.0], [16.0, 9.0, 16.0])], wool)
        } else {
            let Some(particle) = particle else { return Ok(vec![]) };
            let shape = if n.ends_with("chest") {
                ([1.0, 0.0, 1.0], [15.0, 14.0, 15.0])
            } else if n.contains("wall_hanging_sign") || n.ends_with("hanging_sign") {
                ([1.0, 0.0, 7.0], [15.0, 10.0, 9.0])
            } else if n.ends_with("wall_sign") {
                ([0.0, 4.0, 14.0], [16.0, 12.0, 16.0])
            } else if n.ends_with("_sign") {
                ([0.0, 8.0, 7.0], [16.0, 16.0, 9.0])
            } else if n.contains("wall_head") || n.contains("wall_skull") {
                ([4.0, 4.0, 8.0], [12.0, 12.0, 16.0])
            } else if n.ends_with("_head") || n.ends_with("_skull") {
                ([4.0, 0.0, 4.0], [12.0, 8.0, 12.0])
            } else if n == "decorated_pot" {
                ([1.0, 0.0, 1.0], [15.0, 16.0, 15.0])
            } else if n.ends_with("shulker_box") {
                ([0.0; 3], [16.0; 3])
            } else {
                return Ok(vec![]);
            };
            (vec![shape], particle.to_string())
        };
        let texture = self.texture(&texture)?;
        let turns = match state.prop("facing") {
            "east" => 1,
            "south" => 2,
            "west" => 3,
            _ => 0,
        };
        let mut quads = vec![];
        for (from, to) in boxes {
            for d in 0..6 {
                let mut q = face(d, from, to, None, 0, texture, [1.0; 3], None);
                for _ in 0..turns {
                    turn(&mut q, |v| [-v[2], v[1], v[0]]);
                }
                quads.push(q);
            }
        }
        Ok(quads)
    }
}

fn vec3(v: &Value) -> Result<V3> {
    let a = v.as_array().context("expected [x, y, z]")?;
    Ok([0, 1, 2].map(|i| a[i].as_f64().unwrap_or(0.0) as f32))
}

/// Texture coordinates the game derives from position when a face has none of its own.
fn position_uv(dir: usize, p: V3) -> [f32; 2] {
    let [x, y, z] = p;
    match dir {
        0 => [x, 16.0 - z],
        1 => [x, z],
        2 => [16.0 - x, 16.0 - y],
        3 => [x, 16.0 - y],
        4 => [z, 16.0 - y],
        _ => [16.0 - z, 16.0 - y],
    }
}

#[allow(clippy::too_many_arguments)]
fn face(dir: usize, a: V3, b: V3, uv: Option<[f32; 4]>, turns: usize, texture: usize, tint: V3, cull: Option<usize>) -> Quad {
    // Top-left, bottom-left, bottom-right as seen from outside the block.
    let c = match dir {
        0 => [[a[0], a[1], b[2]], [a[0], a[1], a[2]], [b[0], a[1], a[2]]],
        1 => [[a[0], b[1], a[2]], [a[0], b[1], b[2]], [b[0], b[1], b[2]]],
        2 => [[b[0], b[1], a[2]], [b[0], a[1], a[2]], [a[0], a[1], a[2]]],
        3 => [[a[0], b[1], b[2]], [a[0], a[1], b[2]], [b[0], a[1], b[2]]],
        4 => [[a[0], b[1], a[2]], [a[0], a[1], a[2]], [a[0], a[1], b[2]]],
        _ => [[b[0], b[1], b[2]], [b[0], a[1], b[2]], [b[0], a[1], a[2]]],
    };
    let [u1, v1, u2, v2] = uv.unwrap_or_else(|| {
        let (s, e) = (position_uv(dir, c[0]), position_uv(dir, c[2]));
        [s[0], s[1], e[0], e[1]]
    });
    let corner = |i: usize| match (i + turns) % 4 {
        0 => [u1 / 16.0, v1 / 16.0],
        1 => [u1 / 16.0, v2 / 16.0],
        2 => [u2 / 16.0, v2 / 16.0],
        _ => [u2 / 16.0, v1 / 16.0],
    };
    let (t0, t1, t2) = (corner(0), corner(1), corner(2));
    let c = c.map(|p| p.map(|v| v / 16.0));
    Quad {
        origin: c[0],
        edge_u: sub(c[2], c[1]),
        edge_v: sub(c[1], c[0]),
        normal: DIRS[dir].map(|v| v as f32),
        uv: t0,
        uv_u: [t2[0] - t1[0], t2[1] - t1[1]],
        uv_v: [t1[0] - t0[0], t1[1] - t0[1]],
        texture,
        tint,
        cull,
        flat: false,
    }
}

/// Quarter turn about the block centre.
fn turn(q: &mut Quad, r: impl Fn(V3) -> V3) {
    q.origin = r(q.origin.map(|v| v - 0.5)).map(|v| v + 0.5);
    q.edge_u = r(q.edge_u);
    q.edge_v = r(q.edge_v);
    q.normal = r(q.normal);
    if let Some(d) = q.cull {
        let turned = r(DIRS[d].map(|v| v as f32)).map(|v| v.round() as i32);
        q.cull = DIRS.iter().position(|&d| d == turned);
    }
}

fn tilt(q: &mut Quad, rotation: &Value) -> Result<()> {
    let origin = vec3(&rotation["origin"])?.map(|v| v / 16.0);
    let angle = (rotation["angle"].as_f64().unwrap_or(0.0) as f32).to_radians();
    let axis = match rotation["axis"].as_str() {
        Some("x") => 0,
        Some("y") => 1,
        _ => 2,
    };
    let (i, j) = ((axis + 1) % 3, (axis + 2) % 3);
    let scale = if rotation["rescale"].as_bool() == Some(true) {
        1.0 / angle.cos()
    } else {
        1.0
    };
    let spin = |v: V3, scale: f32| {
        let mut o = v;
        o[i] = (v[i] * angle.cos() - v[j] * angle.sin()) * scale;
        o[j] = (v[i] * angle.sin() + v[j] * angle.cos()) * scale;
        o
    };
    let moved = spin(sub(q.origin, origin), scale);
    q.origin = [0, 1, 2].map(|k| moved[k] + origin[k]);
    q.edge_u = spin(q.edge_u, scale);
    q.edge_v = spin(q.edge_v, scale);
    q.normal = spin(q.normal, 1.0);
    q.cull = None;
    Ok(())
}

fn lock_uv(q: &mut Quad) {
    let n = q.normal.map(|v| v.round() as i32);
    let Some(dir) = DIRS.iter().position(|&d| d == n) else {
        return;
    };
    let at = |p: V3| position_uv(dir, p.map(|v| v * 16.0)).map(|v| v / 16.0);
    let add = |a: V3, b: V3| [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
    let (o, u, v) = (at(q.origin), at(add(q.origin, q.edge_u)), at(add(q.origin, q.edge_v)));
    q.uv = o;
    q.uv_u = [u[0] - o[0], u[1] - o[1]];
    q.uv_v = [v[0] - o[0], v[1] - o[1]];
}

pub fn to_linear(c: u8) -> f32 {
    (c as f32 / 255.0).powf(2.2)
}

pub fn srgb(hex: u32) -> V3 {
    [16, 8, 0].map(|s| to_linear((hex >> s & 255) as u8))
}

fn tint(name: &str) -> V3 {
    // These share the tinted leaf model, but the game gives them no tint.
    if ["cherry_leaves", "pale_oak_leaves", "azalea_leaves", "flowering_azalea_leaves"].contains(&name) {
        return [1.0; 3];
    }
    srgb(match name {
        "birch_leaves" => 0x80A755,
        "spruce_leaves" => 0x619961,
        "lily_pad" => 0x208030,
        "leaf_litter" => 0xA17448,
        n if n.ends_with("_leaves") || n == "vine" => 0x77AB2F,
        "redstone_wire" => 0xFC3100,
        "attached_melon_stem" | "attached_pumpkin_stem" => 0xE0C71C,
        "water_cauldron" => 0x3F76E4,
        _ => 0x91BD59,
    })
}

fn light_level(s: &BlockState) -> u8 {
    let lit = s.prop("lit") == "true";
    match s.name.as_str() {
        "glowstone" | "sea_lantern" | "shroomlight" | "lava" | "fire" | "beacon" | "jack_o_lantern" | "lantern"
        | "end_gateway" | "end_portal" | "conduit" => 15,
        n if n.ends_with("froglight") || n.ends_with("copper_lantern") => 15,
        "torch" | "wall_torch" | "end_rod" | "copper_torch" | "copper_wall_torch" => 14,
        "soul_torch" | "soul_wall_torch" | "soul_lantern" | "soul_fire" | "crying_obsidian" => 10,
        "nether_portal" => 11,
        "enchanting_table" | "ender_chest" | "glow_lichen" => 7,
        "amethyst_cluster" => 5,
        "large_amethyst_bud" => 4,
        "magma_block" => 3,
        "sea_pickle" => 3 + 3 * s.prop("pickles").parse().unwrap_or(1),
        "cave_vines" | "cave_vines_plant" if s.prop("berries") == "true" => 14,
        "campfire" if lit => 15,
        "soul_campfire" if lit => 10,
        "redstone_lamp" if lit => 15,
        "furnace" | "blast_furnace" | "smoker" if lit => 13,
        "redstone_torch" | "redstone_wall_torch" if lit => 7,
        n if n.ends_with("candle") && lit => 3 * s.prop("candles").parse().unwrap_or(1),
        n if n.ends_with("copper_bulb") && lit => match n {
            n if n.contains("oxidized") => 4,
            n if n.contains("weathered") => 8,
            n if n.contains("exposed") => 12,
            _ => 15,
        },
        _ => 0,
    }
}

const HORIZONTAL: &[&str] = &["north", "east", "south", "west"];
const BOOL: &[&str] = &["false", "true"];
const SIXTEEN: &[&str] = &[
    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15",
];
const TWENTY_SIX: &[&str] = &[
    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15", "16", "17", "18", "19", "20", "21",
    "22", "23", "24", "25",
];

/// Real properties that don't change the model, so the state files leave them out.
fn extra_properties(name: &str) -> Vec<(&'static str, &'static [&'static str])> {
    let mut out = vec![];
    if name.ends_with("_leaves") {
        out.push(("persistent", BOOL));
    }
    if name.ends_with("chest") {
        out.push(("facing", HORIZONTAL));
        if name != "ender_chest" {
            out.push(("type", &["single", "left", "right"]));
        }
    }
    if name.contains("wall_sign")
        || name.contains("wall_hanging_sign")
        || name.contains("wall_banner")
        || name.contains("wall_head")
        || name.contains("wall_skull")
    {
        out.push(("facing", HORIZONTAL));
    } else if name.ends_with("_sign") || name.ends_with("_banner") || name.ends_with("_head") || name.ends_with("_skull") {
        out.push(("rotation", SIXTEEN));
        if name.ends_with("hanging_sign") {
            out.push(("attached", BOOL));
        }
    }
    if name.ends_with("_bed") {
        out.push(("facing", HORIZONTAL));
        out.push(("part", &["foot", "head"]));
    }
    if name == "decorated_pot" {
        out.push(("facing", HORIZONTAL));
    }
    if name.ends_with("shulker_box") {
        out.push(("facing", &["up", "down", "north", "east", "south", "west"]));
    }
    if name == "sugar_cane" || name == "cactus" {
        out.push(("age", SIXTEEN));
    }
    if ["kelp", "cave_vines", "twisting_vines", "weeping_vines"].contains(&name) {
        out.push(("age", TWENTY_SIX));
    }
    if name == "water" || name == "lava" {
        out.push(("level", SIXTEEN));
    }
    out
}

fn default_value(name: &str, prop: &str, values: &BTreeSet<String>) -> Option<String> {
    let preferred: &[&str] = match prop {
        "persistent" => &["true"],
        "lit" if name.contains("campfire") || name.contains("redstone_torch") => &["true"],
        "up" if name.ends_with("_wall") => &["true"],
        "facing"
            if name.ends_with("shulker_box")
                || name.contains("amethyst")
                || name == "end_rod"
                || name.ends_with("lightning_rod") =>
        {
            &["up"]
        }
        "face" => &["wall"],
        "half" => &["bottom", "lower"],
        "shape" => &["straight", "north_south"],
        "axis" => &["y", "x"],
        "type" => &["bottom", "single", "normal"],
        "part" => &["foot"],
        "hinge" => &["left"],
        "facing" if name == "hopper" => &["down"],
        "facing" => &["north"],
        "thickness" => &["tip"],
        "vertical_direction" => &["up"],
        _ => &["false", "none", "0", "1"],
    };
    let found = preferred.iter().find(|p| values.contains(**p));
    found.map(|p| p.to_string()).or_else(|| values.first().cloned())
}

fn edit_distance(a: &str, b: &str) -> usize {
    let b: Vec<_> = b.bytes().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.bytes().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let cost = diagonal + (ca != *cb) as usize;
            diagonal = row[j + 1];
            row[j + 1] = cost.min(row[j] + 1).min(diagonal + 1);
        }
    }
    row[b.len()]
}

/// Finds the newest vanilla client jar in the usual launcher folders.
fn newest_jar() -> Result<PathBuf> {
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .context("no home folder")?;
    let home = Path::new(&home);
    let mut roots = vec![
        home.join("Library/Application Support/minecraft/versions"),
        home.join("Library/Application Support/ModrinthApp/meta/versions"),
        home.join("Library/Application Support/PrismLauncher/libraries/com/mojang/minecraft"),
        home.join(".minecraft/versions"),
        home.join(".local/share/ModrinthApp/meta/versions"),
        home.join(".local/share/PrismLauncher/libraries/com/mojang/minecraft"),
    ];
    if let Ok(appdata) = std::env::var("APPDATA") {
        let appdata = Path::new(&appdata);
        roots.push(appdata.join(".minecraft/versions"));
        roots.push(appdata.join("ModrinthApp/meta/versions"));
        roots.push(appdata.join("PrismLauncher/libraries/com/mojang/minecraft"));
    }
    let mut best: Option<(i64, PathBuf)> = None;
    let folders = roots.iter().filter_map(|r| std::fs::read_dir(r).ok()).flatten().flatten();
    for jar in folders
        .filter_map(|f| std::fs::read_dir(f.path()).ok())
        .flatten()
        .flatten()
        .map(|f| f.path())
    {
        if jar.extension().is_some_and(|e| e == "jar")
            && let Some(version) = world_version(&jar)
            && best.as_ref().is_none_or(|(v, _)| version > *v)
        {
            best = Some((version, jar));
        }
    }
    best.map(|b| b.1).context(
        "no Minecraft client jar found. Launch any 1.20+ version once, or pass --jar /path/to/client.jar (or set PANDABUILD_JAR)",
    )
}

/// The data version of a stable vanilla client jar, or None for anything else.
fn world_version(jar: &Path) -> Option<i64> {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(jar).ok()?).ok()?;
    zip.by_name("assets/minecraft/blockstates/stone.json").ok()?;
    let version: Value = serde_json::from_reader(zip.by_name("version.json").ok()?).ok()?;
    version["stable"]
        .as_bool()
        .unwrap_or(false)
        .then(|| version["world_version"].as_i64())?
}
