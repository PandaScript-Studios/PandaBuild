//! The palette shared by a build, and the neighbour updates the game would normally do.

use crate::assets::{Assets, BlockInfo, BlockState};
use crate::world::{AIR, Pos, UNSET, World};
use anyhow::Result;
use rustc_hash::FxHashMap;
use std::rc::Rc;

pub struct Palette {
    pub assets: Rc<Assets>,
    pub states: Vec<BlockState>,
    pub infos: Vec<BlockInfo>,
    ids: FxHashMap<String, u16>,
}

impl Palette {
    pub fn new(assets: Rc<Assets>) -> Result<Self> {
        let mut p = Self {
            assets,
            states: vec![],
            infos: vec![],
            ids: Default::default(),
        };
        let air = p.assets.parse("air")?;
        p.push(air.clone())?;
        p.push(air)?;
        Ok(p)
    }

    fn push(&mut self, state: BlockState) -> Result<u16> {
        let id = u16::try_from(self.states.len())?;
        self.infos.push(self.assets.info(&state)?);
        self.ids.insert(state.to_string(), id);
        self.states.push(state);
        Ok(id)
    }

    pub fn id(&mut self, text: &str) -> Result<u16> {
        if let Some(&id) = self.ids.get(text) {
            return Ok(id);
        }
        let state = self.assets.parse(text)?;
        let id = self.state_id(state)?;
        self.ids.insert(text.into(), id);
        Ok(id)
    }

    pub fn saved_id(&mut self, text: &str) -> Result<u16> {
        let state = self.assets.parse_saved(text)?;
        self.state_id(state)
    }

    pub fn state_id(&mut self, state: BlockState) -> Result<u16> {
        match self.ids.get(&state.to_string()) {
            Some(&id) => Ok(id),
            None => self.push(state),
        }
    }

    /// The same block after mirroring (x axis) and then turning clockwise.
    pub fn turned(&mut self, id: u16, quarter_turns: usize, mirror: bool) -> Result<u16> {
        let old = &self.states[id as usize];
        let spin = |dir: &str| -> Option<&'static str> {
            let mut i = SIDES.iter().position(|s| *s == dir)?;
            if mirror && i % 2 == 1 {
                i = 4 - i;
            }
            Some(SIDES[(i + quarter_turns) % 4])
        };
        let mut new = BlockState {
            name: old.name.clone(),
            props: Default::default(),
        };
        for (k, v) in &old.props {
            let key = spin(k).unwrap_or(k);
            let value = match k.as_str() {
                "axis" if quarter_turns % 2 == 1 && v == "x" => "z".into(),
                "axis" if quarter_turns % 2 == 1 && v == "z" => "x".into(),
                "hinge" if mirror => if v == "left" { "right" } else { "left" }.into(),
                "type" if mirror && v == "left" => "right".into(),
                "type" if mirror && v == "right" => "left".into(),
                "rotation" => {
                    let r: usize = v.parse()?;
                    let r = if mirror { (16 - r) % 16 } else { r };
                    ((r + quarter_turns * 4) % 16).to_string()
                }
                // Rail shapes such as ascending_east or south_west.
                "shape" => {
                    let mut parts: Vec<_> = v.split('_').map(|p| spin(p).unwrap_or(p)).collect();
                    let rank = |s: &str| ["north", "south", "east", "west"].iter().position(|x| *x == s);
                    if parts.len() == 2
                        && let (Some(a), Some(b)) = (rank(parts[0]), rank(parts[1]))
                    {
                        let straight_across = a / 2 == b / 2 && a / 2 == 1;
                        if a > b {
                            parts.swap(0, 1);
                        }
                        if straight_across {
                            parts = vec!["east", "west"];
                        }
                    }
                    parts.join("_")
                }
                _ => spin(v).map_or_else(|| v.clone(), String::from),
            };
            new.props.insert(key.into(), value);
        }
        self.state_id(new)
    }
}

const SIDES: [&str; 4] = ["north", "east", "south", "west"];
const STEP: [Pos; 4] = [[0, 0, -1], [1, 0, 0], [0, 0, 1], [-1, 0, 0]];

fn side(name: &str) -> usize {
    SIDES.iter().position(|s| *s == name).unwrap_or(0)
}
fn shift(p: Pos, by: Pos) -> Pos {
    [p[0] + by[0], p[1] + by[1], p[2] + by[2]]
}

fn is_pane(n: &str) -> bool {
    n.ends_with("_pane") || n.ends_with("_bars")
}

/// Whether the block at `p` offers a full face towards horizontal side `towards`.
fn sturdy(palette: &Palette, id: u16, towards: usize) -> bool {
    let s = &palette.states[id as usize];
    if s.name.ends_with("_leaves") || s.name.contains("pumpkin") || s.name == "melon" || s.name.ends_with("shulker_box") {
        return false;
    }
    palette.infos[id as usize].full
        || (s.name.ends_with("_stairs") && side(s.prop("facing")) == towards)
        || (s.name.ends_with("_slab") && s.prop("type") == "double")
}

/// Pasting a schematic doesn't trigger block updates, so do the ones that matter here:
/// stair corners, fence, wall, pane and redstone connections, snowy grass, and upper halves.
pub fn connect(world: &mut World, palette: &mut Palette) -> Result<()> {
    let mut cells = world.cells();
    // Walls depend on the wall above them, so work from the top down.
    cells.sort_by_key(|(p, _)| std::cmp::Reverse(p[1]));
    for (p, id) in cells {
        if id <= AIR {
            continue;
        }
        let mut s = palette.states[id as usize].clone();
        let above = world.get(shift(p, [0, 1, 0]));
        let near = STEP.map(|d| world.get(shift(p, d)));
        let name = s.name.clone();
        let mut put = |k: &str, v: &str| s.props.insert(k.into(), v.into());

        if name.ends_with("_stairs") {
            put("shape", stair_shape(world, palette, p, id));
        } else if name.ends_with("_fence") || is_pane(&name) || name.ends_with("_wall") {
            let joins: [bool; 4] = std::array::from_fn(|i| {
                let other = &palette.states[near[i] as usize];
                let o = other.name.as_str();
                let gate = o.ends_with("_fence_gate") && side(other.prop("facing")) % 2 != i % 2;
                sturdy(palette, near[i], (i + 2) % 4)
                    || if name.ends_with("_fence") {
                        gate || o.ends_with("_fence") && (o == "nether_brick_fence") == (name == "nether_brick_fence")
                    } else {
                        is_pane(o) || o.ends_with("_wall") || (gate && name.ends_with("_wall"))
                    }
            });
            if name.ends_with("_wall") {
                let top = &palette.states[above as usize];
                let top_wall = top.name.ends_with("_wall");
                let covered = above > AIR && palette.infos[above as usize].full;
                for i in 0..4 {
                    let tall = covered || (top_wall && top.prop(SIDES[i]) != "none");
                    put(
                        SIDES[i],
                        if !joins[i] {
                            "none"
                        } else if tall {
                            "tall"
                        } else {
                            "low"
                        },
                    );
                }
                let straight = joins[0] == joins[2] && joins[1] == joins[3] && joins[0] != joins[1];
                let post = !straight
                    || if top_wall {
                        top.prop("up") == "true"
                    } else {
                        above > AIR && !covered
                    };
                put("up", if post { "true" } else { "false" });
            } else {
                for i in 0..4 {
                    put(SIDES[i], if joins[i] { "true" } else { "false" });
                }
            }
        } else if name == "redstone_wire" {
            for (dir, link) in SIDES.iter().zip(wire_links(world, palette, p)) {
                put(dir, link);
            }
        } else if s.props.contains_key("snowy") {
            let snow = ["snow", "snow_block", "powder_snow"].contains(&palette.states[above as usize].name.as_str());
            s.props.insert("snowy".into(), snow.to_string());
        } else if s.prop("half") == "lower" {
            if above <= AIR {
                s.props.insert("half".into(), "upper".into());
                let upper = palette.state_id(s)?;
                world.set(shift(p, [0, 1, 0]), upper);
            }
            continue;
        } else {
            continue;
        }
        let new = palette.state_id(s)?;
        if new != id {
            world.set(p, new);
        }
    }
    debug_assert_eq!(UNSET, 0);
    Ok(())
}

fn stair_shape(world: &World, palette: &Palette, p: Pos, id: u16) -> &'static str {
    let me = &palette.states[id as usize];
    let facing = side(me.prop("facing"));
    let stair = |dir: usize| -> Option<usize> {
        let s = &palette.states[world.get(shift(p, STEP[dir])) as usize];
        (s.name.ends_with("_stairs") && s.prop("half") == me.prop("half")).then(|| side(s.prop("facing")))
    };
    let left = (facing + 3) % 4;
    if let Some(f) = stair(facing)
        && f % 2 != facing % 2
        && stair((f + 2) % 4) != Some(facing)
    {
        return if f == left { "outer_left" } else { "outer_right" };
    }
    if let Some(f) = stair((facing + 2) % 4)
        && f % 2 != facing % 2
        && stair(f) != Some(facing)
    {
        return if f == left { "inner_left" } else { "inner_right" };
    }
    "straight"
}

/// How dust at `p` connects north, east, south and west. This decides what it powers.
fn wire_links(world: &World, palette: &Palette, p: Pos) -> [&'static str; 4] {
    let at = |p: Pos| world.get(p) as usize;
    let wire = |p: Pos| palette.states[at(p)].name == "redstone_wire";
    let solid = |p: Pos| palette.infos[at(p)].opaque;
    let covered = solid(shift(p, [0, 1, 0]));
    let mut links = std::array::from_fn(|dir| {
        let next = shift(p, STEP[dir]);
        if !covered && wire(shift(next, [0, 1, 0])) && palette.infos[at(next)].full {
            "up"
        } else if wire_joins(&palette.states[at(next)], dir) || !solid(next) && wire(shift(next, [0, -1, 0])) {
            "side"
        } else {
            "none"
        }
    });
    // Dust with one link runs straight through, and dust with none points everywhere.
    let across = |a: &str, b: &str| a == "none" && b == "none";
    let (no_ns, no_ew) = (across(links[0], links[2]), across(links[1], links[3]));
    for (dir, link) in links.iter_mut().enumerate() {
        if *link == "none" && if dir % 2 == 0 { no_ew } else { no_ns } {
            *link = "side";
        }
    }
    links
}

fn wire_joins(s: &crate::assets::BlockState, dir: usize) -> bool {
    match s.name.as_str() {
        "repeater" => side(s.prop("facing")) % 2 == dir % 2,
        "observer" => s.prop("facing") == SIDES[dir],
        "redstone_wire"
        | "comparator"
        | "lever"
        | "redstone_torch"
        | "redstone_wall_torch"
        | "redstone_block"
        | "target"
        | "daylight_detector"
        | "tripwire_hook"
        | "detector_rail"
        | "lectern"
        | "trapped_chest"
        | "jukebox"
        | "sculk_sensor"
        | "calibrated_sculk_sensor" => true,
        n => n.ends_with("_button") || n.ends_with("_pressure_plate") || n.ends_with("lightning_rod"),
    }
}
