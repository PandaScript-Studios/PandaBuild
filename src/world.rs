use crate::nbt::Tag;
use rustc_hash::FxHashMap;

/// Nothing was placed here.
pub const UNSET: u16 = 0;
/// Explicit air: looks the same as `UNSET`, but carves when a part is pasted.
pub const AIR: u16 = 1;

pub type Pos = [i32; 3];

type Data = Vec<(String, Tag)>;

#[derive(Default, Clone)]
pub struct World {
    chunks: FxHashMap<Pos, Box<[u16; 4096]>>,
    /// Contents of chests, furnaces and other blocks that hold data.
    pub data: FxHashMap<Pos, Data>,
    pub entities: Vec<Entity>,
    /// Containers whose items count as what the farm produces.
    pub outputs: Vec<(Pos, String)>,
    /// Blocks whose changes are recorded tick by tick.
    pub watches: Vec<(Pos, String)>,
}

#[derive(Clone)]
pub struct Entity {
    pub id: String,
    /// In script coordinates, where whole numbers are block centres.
    pub at: [f64; 3],
    pub data: Data,
}

impl Entity {
    /// The game's own coordinates, where whole numbers are block corners.
    pub fn corner(&self) -> [f64; 3] {
        [self.at[0] + 0.5, self.at[1], self.at[2] + 0.5]
    }
}

fn split(p: Pos) -> (Pos, usize) {
    let index = ((p[1] & 15) << 8 | (p[2] & 15) << 4 | (p[0] & 15)) as usize;
    ([p[0] >> 4, p[1] >> 4, p[2] >> 4], index)
}

impl World {
    pub fn get(&self, p: Pos) -> u16 {
        let (chunk, index) = split(p);
        self.chunks.get(&chunk).map_or(UNSET, |c| c[index])
    }

    pub fn set(&mut self, p: Pos, block: u16) {
        let (chunk, index) = split(p);
        self.chunks.entry(chunk).or_insert_with(|| Box::new([UNSET; 4096]))[index] = block;
        if !self.data.is_empty() {
            self.data.remove(&p);
        }
    }

    /// Every placed cell, including explicit air, in a stable order.
    pub fn cells(&self) -> Vec<(Pos, u16)> {
        let mut keys: Vec<_> = self.chunks.keys().copied().collect();
        keys.sort_unstable();
        let mut out = Vec::new();
        for k in keys {
            for (i, &block) in self.chunks[&k].iter().enumerate() {
                if block != UNSET {
                    let i = i as i32;
                    out.push(([k[0] * 16 + (i & 15), k[1] * 16 + (i >> 8), k[2] * 16 + (i >> 4 & 15)], block));
                }
            }
        }
        out
    }

    /// Inclusive bounds of everything that isn't air.
    pub fn bounds(&self) -> Option<(Pos, Pos)> {
        let mut bounds: Option<(Pos, Pos)> = None;
        for (p, block) in self.cells() {
            if block <= AIR {
                continue;
            }
            let (min, max) = bounds.get_or_insert((p, p));
            for a in 0..3 {
                min[a] = min[a].min(p[a]);
                max[a] = max[a].max(p[a]);
            }
        }
        bounds
    }
}

/// Deterministic white noise in 0..1.
pub fn hash(p: Pos, seed: u32) -> f32 {
    let mut h = seed ^ 0x9E37_79B9;
    for v in p {
        h = (h ^ v as u32).wrapping_mul(0x85EB_CA6B);
        h ^= h >> 13;
        h = h.wrapping_mul(0xC2B2_AE35);
        h ^= h >> 16;
    }
    (h >> 8) as f32 / (1u32 << 24) as f32
}
