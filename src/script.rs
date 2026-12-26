//! Runs Luau build scripts against a world.

use crate::assets::Assets;
use crate::blocks::{Palette, connect};
use crate::world::{AIR, Pos, UNSET, World, hash};
use anyhow::{Context, Result, bail};
use fastnoise_lite::{CellularReturnType, FastNoiseLite, FractalType, NoiseType};
use mlua::{Function, Lua, MultiValue, Table, UserData, UserDataMethods, Value, VmState};
use std::cell::RefCell;
use std::path::{Component, Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

const LIMIT: f64 = 4096.0;
const MAX_CELLS: i64 = 200_000_000;
const TIMEOUT: Duration = Duration::from_secs(120);

pub struct Build {
    pub world: World,
    pub palette: Palette,
    pub log: Vec<String>,
}

struct Canvas {
    /// The last world is the one being drawn on; `part` pushes a fresh one.
    worlds: Vec<World>,
    palette: Palette,
    log: Vec<String>,
}

type Shared = Rc<RefCell<Canvas>>;
type LuaResult<T> = mlua::Result<T>;

fn fail(e: impl Into<anyhow::Error>) -> mlua::Error {
    mlua::Error::runtime(format!("{:#}", e.into()))
}

impl Canvas {
    fn world(&mut self) -> &mut World {
        self.worlds.last_mut().expect("the root world is never popped")
    }
}

enum Brush {
    Block(u16),
    Mix(Vec<(u16, f32)>),
    Function(Function),
}

impl Brush {
    fn new(canvas: &Shared, value: Value) -> LuaResult<Self> {
        let id = |v: &mlua::LuaString| canvas.borrow_mut().palette.id(&v.to_str()?).map_err(fail);
        Ok(match value {
            Value::String(s) => Self::Block(id(&s)?),
            Value::Function(f) => Self::Function(f),
            Value::Table(t) => {
                let mut mix: Vec<(u16, f32)> = vec![];
                for item in t.sequence_values::<Value>() {
                    match item? {
                        Value::String(s) => mix.push((id(&s)?, 1.0)),
                        Value::Integer(n) if !mix.is_empty() => mix.last_mut().unwrap().1 = n as f32,
                        Value::Number(n) if !mix.is_empty() => mix.last_mut().unwrap().1 = n as f32,
                        _ => return Err(mlua::Error::runtime("a mix looks like {\"stone\", 3, \"andesite\", 1}")),
                    }
                }
                if mix.is_empty() {
                    return Err(mlua::Error::runtime("empty block mix"));
                }
                Self::Mix(mix)
            }
            other => {
                return Err(mlua::Error::runtime(format!(
                    "expected a block, a mix or a function, got {}",
                    other.type_name()
                )));
            }
        })
    }

    fn at(&self, canvas: &Shared, p: Pos) -> LuaResult<Option<u16>> {
        match self {
            Self::Block(id) => Ok(Some(*id)),
            Self::Mix(mix) => {
                let total: f32 = mix.iter().map(|m| m.1).sum();
                let mut pick = hash(p, 77) * total;
                for (id, weight) in mix {
                    pick -= weight;
                    if pick < 0.0 {
                        return Ok(Some(*id));
                    }
                }
                Ok(mix.last().map(|m| m.0))
            }
            Self::Function(f) => match f.call::<Value>((p[0], p[1], p[2]))? {
                Value::Nil | Value::Boolean(false) => Ok(None),
                // Skip building a Brush for the common case; this runs once per cell.
                Value::String(s) => Ok(Some(canvas.borrow_mut().palette.id(&s.to_str()?).map_err(fail)?)),
                other => Brush::new(canvas, other)?.at(canvas, p),
            },
        }
    }

    fn paint(&self, canvas: &Shared, p: Pos) -> LuaResult<()> {
        if let Some(id) = self.at(canvas, p)? {
            canvas.borrow_mut().world().set(p, id);
        }
        Ok(())
    }
}

fn cell(v: [f64; 3]) -> LuaResult<Pos> {
    if v.iter().any(|c| c.is_nan() || c.abs() > LIMIT) {
        return Err(mlua::Error::runtime(format!("position {v:?} is outside ±{LIMIT}")));
    }
    Ok(v.map(|c| (c + 0.5).floor() as i32))
}

fn area(a: [f64; 3], b: [f64; 3]) -> LuaResult<(Pos, Pos)> {
    let (a, b) = (cell(a)?, cell(b)?);
    let min = std::array::from_fn(|i| a[i].min(b[i]));
    let max: Pos = std::array::from_fn(|i| a[i].max(b[i]));
    let cells: i64 = (0..3).map(|i| (max[i] - min[i]) as i64 + 1).product();
    if cells > MAX_CELLS {
        return Err(mlua::Error::runtime(format!(
            "that box has {cells} cells; the limit is {MAX_CELLS}"
        )));
    }
    Ok((min, max))
}

fn each((min, max): (Pos, Pos), mut f: impl FnMut(Pos) -> LuaResult<()>) -> LuaResult<()> {
    for y in min[1]..=max[1] {
        for z in min[2]..=max[2] {
            for x in min[0]..=max[0] {
                f([x, y, z])?;
            }
        }
    }
    Ok(())
}

struct Part {
    cells: Vec<(Pos, u16)>,
    canvas: Shared,
}

impl UserData for Part {
    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_method("paste", |_, part, (x, y, z, options): (f64, f64, f64, Option<Table>)| {
            let at = cell([x, y, z])?;
            let (mut turns, mut mirror, mut keep) = (0, false, false);
            if let Some(o) = options {
                turns = o.get::<Option<i32>>("turn")?.unwrap_or(0).rem_euclid(4) as usize;
                mirror = o.get::<Option<bool>>("mirror")?.unwrap_or(false);
                keep = o.get::<Option<bool>>("keep")?.unwrap_or(false);
            }
            let canvas = &mut *part.canvas.borrow_mut();
            let mut turned = rustc_hash::FxHashMap::default();
            for &(p, id) in &part.cells {
                let new = match turned.get(&id) {
                    Some(&new) => new,
                    None => {
                        let new = if id == AIR {
                            AIR
                        } else {
                            canvas.palette.turned(id, turns, mirror).map_err(fail)?
                        };
                        turned.insert(id, new);
                        new
                    }
                };
                let (mut px, mut pz) = (if mirror { -p[0] } else { p[0] }, p[2]);
                for _ in 0..turns {
                    (px, pz) = (-pz, px);
                }
                let to = [at[0] + px, at[1] + p[1], at[2] + pz];
                if !keep || canvas.world().get(to) <= AIR {
                    canvas.world().set(to, new);
                }
            }
            Ok(())
        });
    }
}

pub fn run_file(assets: Rc<Assets>, path: &Path) -> Result<Build> {
    let source = std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    let folder = path.canonicalize()?.parent().context("script has no folder")?.to_path_buf();
    let name = path.file_name().context("script has no name")?.to_string_lossy().to_string();
    run(assets, &source, &name, Some(folder))
}

pub fn run(assets: Rc<Assets>, source: &str, name: &str, folder: Option<PathBuf>) -> Result<Build> {
    let canvas = Rc::new(RefCell::new(Canvas {
        worlds: vec![World::default()],
        palette: Palette::new(assets)?,
        log: vec![],
    }));
    let lua = Lua::new();
    if let Err(e) = start(&lua, &canvas, source, name, folder) {
        let log = canvas.borrow().log.join("\n");
        bail!(
            "{e}{}",
            if log.is_empty() {
                String::new()
            } else {
                format!("\n\nprinted before the error:\n{log}")
            }
        );
    }
    let (mut world, log) = {
        let mut c = canvas.borrow_mut();
        (std::mem::take(c.world()), std::mem::take(&mut c.log))
    };
    // Closures inside the VM still hold the canvas; dropping the VM releases it.
    drop(lua);
    let mut palette = Rc::into_inner(canvas).context("script state leaked")?.into_inner().palette;
    connect(&mut world, &mut palette)?;
    Ok(Build { world, palette, log })
}

fn start(lua: &Lua, canvas: &Shared, source: &str, name: &str, folder: Option<PathBuf>) -> LuaResult<()> {
    let g = lua.globals();
    macro_rules! api {
        ($name:literal, |$lua:tt, $canvas:ident, $args:tt : $types:ty| $body:block) => {{
            let $canvas = canvas.clone();
            g.set($name, lua.create_function(move |$lua, $args: $types| $body)?)?;
        }};
    }

    api!("set", |_, canvas, (x, y, z, block): (f64, f64, f64, Value)| {
        Brush::new(&canvas, block)?.paint(&canvas, cell([x, y, z])?)
    });
    api!("get", |lua, canvas, (x, y, z): (f64, f64, f64)| {
        let mut c = canvas.borrow_mut();
        let id = c.world().get(cell([x, y, z])?);
        if id <= AIR {
            return Ok(Value::Nil);
        }
        Ok(Value::String(lua.create_string(&c.palette.states[id as usize].name)?))
    });
    api!("fill", |_,
                  canvas,
                  (x1, y1, z1, x2, y2, z2, block): (
        f64,
        f64,
        f64,
        f64,
        f64,
        f64,
        Value
    )| {
        let brush = Brush::new(&canvas, block)?;
        each(area([x1, y1, z1], [x2, y2, z2])?, |p| brush.paint(&canvas, p))
    });
    api!("sphere", |_, canvas, (x, y, z, r, block): (f64, f64, f64, Value, Value)| {
        let r = match r {
            Value::Table(t) => [t.get(1)?, t.get(2)?, t.get(3)?],
            v => {
                [v.as_f64()
                    .or(v.as_integer().map(|i| i as f64))
                    .ok_or_else(|| mlua::Error::runtime("radius must be a number or {rx, ry, rz}"))?; 3]
            }
        };
        let brush = Brush::new(&canvas, block)?;
        each(area([x - r[0], y - r[1], z - r[2]], [x + r[0], y + r[1], z + r[2]])?, |p| {
            let d: f64 = [x, y, z]
                .iter()
                .zip(p)
                .zip(r)
                .map(|((c, p), r)| ((p as f64 - c) / r.max(0.5)).powi(2))
                .sum();
            if d <= 1.0 { brush.paint(&canvas, p) } else { Ok(()) }
        })
    });
    api!(
        "cylinder",
        |_, canvas, (x, y, z, r, height, block): (f64, f64, f64, f64, f64, Value)| {
            let brush = Brush::new(&canvas, block)?;
            each(area([x - r, y, z - r], [x + r, y + height - 1.0, z + r])?, |p| {
                let d = (p[0] as f64 - x).powi(2) + (p[2] as f64 - z).powi(2);
                if d <= r * r { brush.paint(&canvas, p) } else { Ok(()) }
            })
        }
    );
    api!("top", |_, canvas, (x, z, from): (f64, f64, Option<f64>)| {
        let mut c = canvas.borrow_mut();
        let start = cell([x, from.unwrap_or(320.0), z])?;
        Ok((start[1] - 640..=start[1])
            .rev()
            .find(|&y| c.world().get([start[0], y, start[2]]) > AIR))
    });
    api!("exposed", |_, canvas, (x, y, z): (f64, f64, f64)| {
        let mut c = canvas.borrow_mut();
        let p = cell([x, y, z])?;
        Ok(crate::assets::DIRS
            .iter()
            .any(|d| c.world().get([p[0] + d[0], p[1] + d[1], p[2] + d[2]]) <= AIR))
    });
    api!("repaint", |lua, canvas, (f, rest): (Function, MultiValue)| {
        let limits: Vec<f64> = rest
            .iter()
            .filter_map(|v| v.as_f64().or(v.as_integer().map(|i| i as f64)))
            .collect();
        let limits = match limits[..] {
            [] => None,
            [a, b, c, d, e, f] => Some(area([a, b, c], [d, e, f])?),
            _ => return Err(mlua::Error::runtime("repaint(fn) or repaint(fn, x1, y1, z1, x2, y2, z2)")),
        };
        // Decide everything first so the function sees the build as it was.
        let cells = canvas.borrow_mut().world().cells();
        let mut changes = vec![];
        for (p, id) in cells {
            if id == AIR || limits.is_some_and(|(a, b)| (0..3).any(|i| p[i] < a[i] || p[i] > b[i])) {
                continue;
            }
            let name = lua.create_string(&canvas.borrow().palette.states[id as usize].name)?;
            let new = match f.call::<Value>((p[0], p[1], p[2], name))? {
                Value::Nil | Value::Boolean(false) => None,
                v => Brush::new(&canvas, v)?.at(&canvas, p)?,
            };
            changes.extend(new.map(|n| (p, n)));
        }
        for (p, id) in changes {
            canvas.borrow_mut().world().set(p, id);
        }
        Ok(())
    });
    api!("part", |_, canvas, f: Function| {
        canvas.borrow_mut().worlds.push(World::default());
        let result = f.call::<()>(());
        let world = canvas.borrow_mut().worlds.pop().unwrap_or_default();
        result?;
        Ok(Part {
            cells: world.cells(),
            canvas: canvas.clone(),
        })
    });
    api!("print", |_, canvas, values: MultiValue| {
        let line: LuaResult<Vec<_>> = values.iter().map(|v| v.to_string()).collect();
        canvas.borrow_mut().log.push(line?.join(" "));
        Ok(())
    });
    g.set(
        "hash",
        lua.create_function(|_, (x, y, z, seed): (f64, f64, f64, Option<u32>)| Ok(hash(cell([x, y, z])?, seed.unwrap_or(0))))?,
    )?;
    g.set("noise", lua.create_function(noise)?)?;
    g.set(
        "include",
        lua.create_function(move |lua, file: String| {
            let folder = folder
                .as_ref()
                .ok_or_else(|| mlua::Error::runtime("include needs the script to be a file"))?;
            if Path::new(&file)
                .components()
                .any(|c| !matches!(c, Component::Normal(_) | Component::CurDir))
            {
                return Err(mlua::Error::runtime("include only reads files next to the script"));
            }
            let source = std::fs::read_to_string(folder.join(&file)).map_err(|e| mlua::Error::runtime(format!("{file}: {e}")))?;
            lua.load(source).set_name(format!("={file}")).eval::<Value>()
        })?,
    )?;

    lua.load(include_str!("prelude.luau")).set_name("=prelude").exec()?;
    lua.sandbox(true)?;
    let started = Instant::now();
    lua.set_interrupt(move |_| {
        if started.elapsed() > TIMEOUT {
            return Err(mlua::Error::runtime("the script ran for more than 120 seconds"));
        }
        Ok(VmState::Continue)
    });
    lua.load(source).set_name(format!("={name}")).exec()
}

fn noise(lua: &Lua, o: Table) -> LuaResult<Function> {
    let mut n = FastNoiseLite::with_seed(o.get::<Option<i32>>("seed")?.unwrap_or(0));
    n.set_frequency(Some(1.0 / o.get::<Option<f32>>("size")?.unwrap_or(32.0)));
    n.set_noise_type(Some(NoiseType::OpenSimplex2));
    let octaves = o.get::<Option<i32>>("octaves")?.unwrap_or(1);
    let kind = o.get::<Option<String>>("kind")?.unwrap_or("smooth".into());
    match kind.as_str() {
        "smooth" => n.set_fractal_type(Some(if octaves > 1 { FractalType::FBm } else { FractalType::None })),
        "ridged" => n.set_fractal_type(Some(FractalType::Ridged)),
        "cells" | "cracks" => {
            n.set_noise_type(Some(NoiseType::Cellular));
            n.set_cellular_return_type(Some(if kind == "cells" {
                CellularReturnType::CellValue
            } else {
                CellularReturnType::Distance2Sub
            }));
        }
        _ => return Err(mlua::Error::runtime("noise kind is smooth, ridged, cells or cracks")),
    }
    n.set_fractal_octaves(Some(octaves));
    lua.create_function(move |_, (x, y, z): (f32, f32, Option<f32>)| {
        Ok(match z {
            Some(z) => n.get_noise_3d(x, y, z),
            None => n.get_noise_2d(x, y),
        })
    })
}

/// Size, block count and most used blocks, for the agent to sanity check.
pub fn summary(build: &Build) -> String {
    let Some((min, max)) = build.world.bounds() else {
        return "The script placed no blocks.".into();
    };
    let mut counts = std::collections::BTreeMap::<&str, usize>::new();
    let mut total = 0;
    for (_, id) in build.world.cells() {
        if id != UNSET && id != AIR {
            *counts.entry(&build.palette.states[id as usize].name).or_default() += 1;
            total += 1;
        }
    }
    let mut counts: Vec<_> = counts.into_iter().collect();
    counts.sort_by_key(|c| std::cmp::Reverse(c.1));
    let top: Vec<_> = counts.iter().take(25).map(|(n, c)| format!("{n} {c}")).collect();
    let mut out = format!(
        "{}x{}x{} (x {}..{}, y {}..{}, z {}..{}), {total} blocks, {} kinds\n{}",
        max[0] - min[0] + 1,
        max[1] - min[1] + 1,
        max[2] - min[2] + 1,
        min[0],
        max[0],
        min[1],
        max[1],
        min[2],
        max[2],
        counts.len(),
        top.join(", "),
    );
    if !build.log.is_empty() {
        out += &format!("\n\nprinted:\n{}", build.log.join("\n"));
    }
    out
}
