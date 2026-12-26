//! A small CPU ray tracer, so an agent can look at what it built.

use crate::assets::{BlockInfo, DIRS, Quad, Texture, V3, cross, dot, norm, sub};
use crate::script::Build;
use crate::world::{AIR, hash};
use anyhow::{Context, Result, bail};
use image::{Rgb, RgbImage};
use rayon::prelude::*;

pub const VIEW_HELP: &str = "A view is space separated settings:
  yaw=45     camera direction in degrees: 0 looks from the south, 90 from the east, 180 north, 270 west
  pitch=30   degrees above the horizon (90 is straight down, negative looks up from below)
  zoom=1     above 1 moves in, below 1 moves out
  at=x,y,z   point to look at (default: centre of the build)
  from=x,y,z to=x,y,z   place the camera yourself; eye height is ground + 2.6 (raised if inside a block)
  fov=45     field of view in degrees
  time=day   day, sunset or night
  cut=x<10   hide everything that fails the test; x, y or z with < or >; repeatable
  size=1280x800";

#[derive(Clone, Debug)]
pub struct View {
    yaw: f32,
    pitch: f32,
    zoom: f32,
    at: Option<V3>,
    from: Option<V3>,
    to: Option<V3>,
    fov: f32,
    time: Time,
    cuts: Vec<(usize, bool, i32)>,
    size: (u32, u32),
}

#[derive(Clone, Copy, Debug)]
enum Time {
    Day,
    Sunset,
    Night,
}

impl View {
    pub fn parse(text: &str) -> Result<Self> {
        let mut v = View {
            yaw: 35.0,
            pitch: 28.0,
            zoom: 1.0,
            at: None,
            from: None,
            to: None,
            fov: 45.0,
            time: Time::Day,
            cuts: vec![],
            size: (1280, 800),
        };
        for word in text.split_whitespace() {
            let (key, value) = word
                .split_once('=')
                .with_context(|| format!("bad view setting \"{word}\"\n{VIEW_HELP}"))?;
            let number = || {
                value
                    .parse::<f32>()
                    .with_context(|| format!("{key} needs a number, got \"{value}\""))
            };
            let point = || -> Result<Option<V3>> {
                let n: Vec<f32> = value
                    .split(',')
                    .map(str::parse)
                    .collect::<Result<_, _>>()
                    .with_context(|| format!("{key} needs x,y,z"))?;
                Ok(Some(n.try_into().ok().with_context(|| format!("{key} needs x,y,z"))?))
            };
            match key {
                "yaw" => v.yaw = number()?,
                "pitch" => v.pitch = number()?.clamp(-89.9, 89.9),
                "zoom" => v.zoom = number()?.max(0.01),
                "fov" => v.fov = number()?.clamp(2.0, 120.0),
                "at" => v.at = point()?,
                "from" => v.from = point()?,
                "to" => v.to = point()?,
                "time" => {
                    v.time = match value {
                        "day" => Time::Day,
                        "sunset" => Time::Sunset,
                        "night" => Time::Night,
                        _ => bail!("time is day, sunset or night"),
                    }
                }
                "cut" => {
                    let axis = ["x", "y", "z"]
                        .iter()
                        .position(|a| value.starts_with(a))
                        .context("cut looks like x<10")?;
                    let less = value[1..].starts_with('<');
                    let limit = value.get(2..).and_then(|n| n.parse().ok()).context("cut looks like x<10")?;
                    v.cuts.push((axis, less, limit));
                }
                "size" => {
                    let (w, h) = value.split_once('x').context("size looks like 1280x800")?;
                    v.size = (w.parse::<u32>()?.clamp(16, 3840), h.parse::<u32>()?.clamp(16, 2160));
                }
                _ => bail!("unknown view setting \"{key}\"\n{VIEW_HELP}"),
            }
        }
        if v.from.is_some() != v.to.is_some() {
            bail!("from and to go together");
        }
        Ok(v)
    }
}

pub struct Scene<'a> {
    /// World position of cell 0, 0, 0; the grid has a margin of air around the build.
    min: [i32; 3],
    dims: [usize; 3],
    grid: Vec<u16>,
    /// Which 8x8x8 bricks hold any block, so rays can jump over empty ones.
    pub(crate) bricks: Vec<bool>,
    /// Sky and block light, 0..15.
    light: Vec<[u8; 2]>,
    infos: Vec<&'a BlockInfo>,
    /// Faces between two blocks of the same group are hidden.
    groups: Vec<u16>,
    textures: &'a [Texture],
}

/// Looks for fluids that continue upwards, which render a full cell tall.
pub fn full_fluids(build: &Build) -> Result<Vec<(u16, BlockInfo)>> {
    let p = &build.palette;
    let fluids = p
        .states
        .iter()
        .enumerate()
        .filter(|(_, s)| s.name == "water" || s.name == "lava");
    fluids.map(|(i, s)| Ok((i as u16, p.assets.full_fluid(s)?))).collect()
}

const MARGIN: i32 = 2;
/// Group for leaves, which keep the faces between them.
const LEAVES: u16 = u16::MAX;

impl<'a> Scene<'a> {
    pub fn new(build: &'a Build, fluids: &'a [(u16, BlockInfo)], textures: &'a [Texture]) -> Result<Self> {
        let (lo, hi) = build.world.bounds().context("nothing to render: the build is empty")?;
        let min = lo.map(|v| v - MARGIN);
        let dims: [usize; 3] = std::array::from_fn(|i| (hi[i] - lo[i] + 1 + 2 * MARGIN) as usize);
        let mut infos: Vec<_> = build.palette.infos.iter().collect();
        let states = build.palette.states.iter().enumerate();
        let mut groups: Vec<u16> = states
            .map(|(i, s)| if s.name.ends_with("_leaves") { LEAVES } else { i as u16 })
            .collect();
        let mut fluid_names = vec![];
        for (id, info) in fluids {
            let name = &build.palette.states[*id as usize].name;
            let group = fluid_names.iter().find(|(n, _)| *n == name).map_or(*id, |(_, g)| *g);
            fluid_names.push((name, group));
            groups[*id as usize] = group;
            groups.push(group);
            infos.push(info);
        }
        let mut scene = Scene {
            min,
            dims,
            grid: vec![0; dims.iter().product()],
            bricks: vec![],
            light: vec![],
            infos,
            groups,
            textures,
        };
        for (p, id) in build.world.cells() {
            if id > AIR {
                let i = scene.index(std::array::from_fn(|a| (p[a] - min[a]) as usize));
                scene.grid[i] = id;
            }
        }
        let layer = dims[0] * dims[2];
        for i in 0..scene.grid.len() - layer {
            if let Some(f) = fluids.iter().position(|(id, _)| *id == scene.grid[i])
                && scene.groups[scene.grid[i + layer] as usize] == scene.groups[scene.grid[i] as usize]
            {
                scene.grid[i] = (build.palette.infos.len() + f) as u16;
            }
        }
        scene.index_bricks();
        scene.spread_light();
        Ok(scene)
    }

    pub(crate) fn index_bricks(&mut self) {
        let dims = self.dims;
        self.bricks = vec![false; dims.iter().map(|d| d.div_ceil(8)).product()];
        for i in (0..self.grid.len()).filter(|&i| self.grid[i] != 0) {
            let p = [i % dims[0], i / (dims[0] * dims[2]), i / dims[0] % dims[2]];
            let b = self.brick(p.map(|v| v as i32));
            self.bricks[b] = true;
        }
    }

    fn brick(&self, p: [i32; 3]) -> usize {
        let b = p.map(|v| v as usize / 8);
        (b[1] * self.dims[2].div_ceil(8) + b[2]) * self.dims[0].div_ceil(8) + b[0]
    }

    fn index(&self, p: [usize; 3]) -> usize {
        (p[1] * self.dims[2] + p[2]) * self.dims[0] + p[0]
    }

    fn cell(&self, p: [i32; 3]) -> Option<usize> {
        let inside = (0..3).all(|i| p[i] >= 0 && (p[i] as usize) < self.dims[i]);
        inside.then(|| self.index(p.map(|v| v as usize)))
    }

    fn spread_light(&mut self) {
        let layer = self.dims[0] * self.dims[2];
        let steps = [
            1isize,
            -1,
            self.dims[0] as isize,
            -(self.dims[0] as isize),
            layer as isize,
            -(layer as isize),
        ];
        let mut light = vec![[0u8; 2]; self.grid.len()];
        let opaque: Vec<bool> = self.infos.iter().map(|i| i.opaque).collect();
        let dims = self.dims;
        for channel in 0..2 {
            let mut levels: Vec<Vec<usize>> = vec![vec![]; 16];
            if channel == 0 {
                for column in 0..layer {
                    for y in (0..dims[1]).rev() {
                        let i = y * layer + column;
                        if opaque[self.grid[i] as usize] {
                            break;
                        }
                        light[i][0] = 15;
                        levels[15].push(i);
                    }
                }
            } else {
                for (i, &id) in self.grid.iter().enumerate() {
                    let level = self.infos[id as usize].light;
                    if level > 0 {
                        light[i][1] = level;
                        levels[level as usize].push(i);
                    }
                }
            }
            for level in (2..16).rev() {
                for i in std::mem::take(&mut levels[level]) {
                    if light[i][channel] as usize != level {
                        continue;
                    }
                    for step in steps {
                        // The air margin keeps every lit cell's neighbours that matter in range;
                        // wrapping at the far edges only touches margin cells.
                        let Some(j) = i.checked_add_signed(step).filter(|&j| j < light.len()) else {
                            continue;
                        };
                        if !opaque[self.grid[j] as usize] && (light[j][channel] as usize) < level - 1 {
                            light[j][channel] = level as u8 - 1;
                            levels[level - 1].push(j);
                        }
                    }
                }
            }
        }
        self.light = light;
    }

    /// Smoothed (sky, block, openness) just in front of a surface point.
    fn light_at(&self, p: V3, n: V3) -> [f32; 3] {
        let q: V3 = std::array::from_fn(|i| p[i] + n[i] * 0.5 - 0.5);
        let base = q.map(|v| v.floor());
        let f: V3 = std::array::from_fn(|i| q[i] - base[i]);
        let (mut sky, mut block, mut open) = (0.0, 0.0, 0.0);
        for corner in 0..8 {
            let bit = [corner & 1, corner >> 1 & 1, corner >> 2 & 1];
            let w: f32 = (0..3).map(|i| if bit[i] == 1 { f[i] } else { 1.0 - f[i] }).product();
            if w < 1e-4 {
                continue;
            }
            match self.cell(std::array::from_fn(|i| base[i] as i32 + bit[i])) {
                Some(i) if self.infos[self.grid[i] as usize].opaque => {}
                Some(i) => {
                    sky += w * self.light[i][0] as f32 / 15.0;
                    block += w * self.light[i][1] as f32 / 15.0;
                    open += w;
                }
                None => {
                    sky += w;
                    open += w;
                }
            }
        }
        // Only a cut plane exposes a surface with nothing but solid blocks in front.
        if open < 0.01 {
            [0.8, 0.0, 1.0]
        } else {
            [sky / open, block / open, open]
        }
    }

    fn sample(&self, q: &Quad, u: f32, v: f32) -> [f32; 4] {
        let t = &self.textures[q.texture];
        let at = |i: usize| {
            let c = q.uv[i] + u * q.uv_u[i] + v * q.uv_v[i];
            ((c * t.size as f32) as isize).clamp(0, t.size as isize - 1) as usize
        };
        let c = t.pixels[at(1) * t.size + at(0)];
        [c[0] * q.tint[0], c[1] * q.tint[1], c[2] * q.tint[2], c[3]]
    }

    /// Visits blocks along the ray until `visit` returns false.
    pub(crate) fn march(
        &self,
        o: V3,
        d: V3,
        clip: &[[f32; 2]; 3],
        mut visit: impl FnMut(&BlockInfo, u16, [i32; 3], f32, Option<usize>) -> bool,
    ) {
        let (mut near, mut far, mut entered) = (0.0f32, f32::MAX, None);
        for i in 0..3 {
            if d[i].abs() < 1e-9 {
                if o[i] < clip[i][0] || o[i] >= clip[i][1] {
                    return;
                }
                continue;
            }
            let (a, b) = ((clip[i][0] - o[i]) / d[i], (clip[i][1] - o[i]) / d[i]);
            if a.min(b) > near {
                near = a.min(b);
                entered = Some(i);
            }
            far = far.min(a.max(b));
        }
        if near >= far {
            return;
        }
        let mut p: [i32; 3] = std::array::from_fn(|i| {
            let v = (o[i] + d[i] * near).floor() as i32;
            v.clamp(clip[i][0] as i32, clip[i][1] as i32 - 1)
        });
        let step = d.map(|v| if v > 0.0 { 1 } else { -1 });
        let delta = d.map(|v| 1.0 / v.abs().max(1e-9));
        // Ray distance to where it leaves the `size`-wide box around `p`, per axis.
        let exits = |p: [i32; 3], size: i32| -> V3 {
            std::array::from_fn(|i| {
                let edge = (p[i] / size + (d[i] > 0.0) as i32) * size;
                if d[i].abs() < 1e-9 {
                    f32::MAX
                } else {
                    (edge as f32 - o[i]) / d[i]
                }
            })
        };
        let nearest = |t: V3| {
            if t[0] < t[1] && t[0] < t[2] {
                0
            } else if t[1] < t[2] {
                1
            } else {
                2
            }
        };
        let mut next = exits(p, 1);
        // The face of the block the ray came in through.
        let side = |axis: usize| [[5, 4], [1, 0], [3, 2]][axis][(step[axis] > 0) as usize];
        let mut face = entered.map(side);
        let mut t = near;
        loop {
            if !self.bricks[self.brick(p)] {
                let out = exits(p, 8);
                let axis = nearest(out);
                t = out[axis];
                if t >= far {
                    return;
                }
                let low = p.map(|v| v / 8 * 8);
                for i in 0..3 {
                    if i != axis {
                        // Rounding can land just outside the box when the ray grazes an edge.
                        let (lo, hi) = (low[i].max(clip[i][0] as i32), (low[i] + 7).min(clip[i][1] as i32 - 1));
                        p[i] = ((o[i] + d[i] * t).floor() as i32).clamp(lo, hi);
                    }
                }
                p[axis] = if step[axis] > 0 { low[axis] + 8 } else { low[axis] - 1 };
                if p[axis] < clip[axis][0] as i32 || p[axis] >= clip[axis][1] as i32 {
                    return;
                }
                next = exits(p, 1);
                face = Some(side(axis));
                continue;
            }
            let id = self.grid[self.index(p.map(|v| v as usize))];
            if id != 0 && !visit(self.infos[id as usize], id, p, t, face) {
                return;
            }
            let axis = nearest(next);
            t = next[axis];
            if t >= far {
                return;
            }
            p[axis] += step[axis];
            if p[axis] < clip[axis][0] as i32 || p[axis] >= clip[axis][1] as i32 {
                return;
            }
            next[axis] += delta[axis];
            face = Some(side(axis));
        }
    }

    fn quads<'s>(&self, info: &'s BlockInfo, p: [i32; 3]) -> &'s [Quad] {
        match info.variants.len() {
            0 => &[],
            1 => &info.variants[0],
            n => &info.variants[(hash(p, 5) * n as f32) as usize % n],
        }
    }

    /// How much sunlight gets through, per channel.
    fn sunlight(&self, o: V3, d: V3, clip: &[[f32; 2]; 3]) -> f32 {
        let mut through = 1.0f32;
        self.march(o, d, clip, |info, _, p, _, _| {
            if info.opaque {
                through = 0.0;
                return false;
            }
            for q in self.quads(info, p) {
                if let Some((t, u, v)) = hit(q, o, d, p)
                    && t > 0.0
                {
                    let a = self.sample(q, u, v)[3];
                    through *= if a > 0.95 {
                        0.0
                    } else if a > 0.05 {
                        0.75
                    } else {
                        1.0
                    };
                }
            }
            through > 0.02
        });
        through
    }

    fn color(&self, o: V3, d: V3, clip: &[[f32; 2]; 3], sky: &Sky, jitter: V3) -> V3 {
        let mut color = [0.0f32; 3];
        let left = std::cell::Cell::new(1.0f32);
        let sun = norm(std::array::from_fn(|i| sky.sun[i] + jitter[i]));
        let mut shade = |c: [f32; 4], p: V3, n: V3, info: &BlockInfo| {
            let [sky_light, block_light, open] = self.light_at(p, n);
            let facing = dot(n, sky.sun).max(0.0);
            let lit = if facing > 0.0 && sky_light > 0.0 {
                facing * self.sunlight(std::array::from_fn(|i| p[i] + n[i] * 2e-3), sun, clip)
            } else {
                0.0
            };
            let occlusion = 0.35 + 0.65 * open;
            let dome = 0.72 + 0.28 * n[1];
            let lamp = block_light.powf(1.8) * 1.5;
            let warm = [1.0, 0.72, 0.42];
            let glow = if info.light >= 7 {
                1.1 * info.light as f32 / 15.0
            } else {
                0.0
            };
            for i in 0..3 {
                let light = sky.ambient[i] * sky_light * sky_light * dome * occlusion
                    + sky.sunlight[i] * lit
                    + lamp * warm[i] * occlusion
                    + sky.ambient[i] * 0.15
                    + glow;
                color[i] += left.get() * c[3] * c[i] * light;
            }
            left.set(left.get() * (1.0 - c[3]));
        };
        self.march(o, d, clip, |info, id, cell, t, face| {
            if info.opaque
                && let Some(face) = face
            {
                let p: V3 = std::array::from_fn(|i| o[i] + d[i] * t);
                let mut top = [0.0f32; 4];
                // Overlays (such as grass block sides) sit on the same face as the base texture.
                for q in self.quads(info, cell).iter().filter(|q| q.cull == Some(face)) {
                    let (_, u, v) = plane(q, o, d, cell);
                    let c = self.sample(q, u.clamp(0.0, 1.0), v.clamp(0.0, 1.0));
                    if c[3] > 0.1 {
                        top = c;
                    }
                }
                shade(top, p, DIRS[face].map(|v| v as f32), info);
                return false;
            }
            let mut hits: Vec<(f32, [f32; 4], V3)> = vec![];
            for q in self.quads(info, cell) {
                if dot(q.normal, d) >= 0.0 {
                    continue;
                }
                if let Some((t, u, v)) = hit(q, o, d, cell)
                    && t > 0.0
                {
                    if let Some(c) = q.cull
                        && let Some(n) = self.cell(std::array::from_fn(|i| cell[i] + DIRS[c][i]))
                        && self.groups[id as usize] != LEAVES
                        && self.groups[self.grid[n] as usize] == self.groups[id as usize]
                    {
                        continue;
                    }
                    let c = self.sample(q, u, v);
                    if c[3] > 0.1 {
                        hits.push((t, c, if q.flat { [0.0, 1.0, 0.0] } else { q.normal }));
                    }
                }
            }
            hits.sort_by(|a, b| a.0.total_cmp(&b.0));
            for (t, c, n) in hits {
                shade(c, std::array::from_fn(|i| o[i] + d[i] * t), n, info);
                if left.get() < 0.03 {
                    return false;
                }
            }
            true
        });
        let back = sky.at(d);
        std::array::from_fn(|i| color[i] + left.get() * back[i])
    }

    pub fn render(&self, view: &View) -> RgbImage {
        let (w, h) = view.size;
        let sky = Sky::new(view.time);
        let mut clip: [[f32; 2]; 3] = std::array::from_fn(|i| [0.0, self.dims[i] as f32]);
        for &(axis, less, limit) in &view.cuts {
            let v = ((limit - self.min[axis]) as f32).clamp(1.0, self.dims[axis] as f32 - 1.0);
            if less {
                clip[axis][1] = clip[axis][1].min(v);
            } else {
                clip[axis][0] = clip[axis][0].max((v + 1.0).min(clip[axis][1] - 1.0));
            }
        }
        // Block centres sit on whole numbers for the user, so shift by half a block.
        let local = |p: V3| -> V3 { std::array::from_fn(|i| p[i] - self.min[i] as f32 + 0.5) };
        let tan_y = (view.fov.to_radians() / 2.0).tan();
        let tan_x = tan_y * w as f32 / h as f32;
        let (eye, forward) = match (view.from, view.to) {
            (Some(from), Some(to)) => {
                let mut eye = local(from);
                // Climb out of the ground rather than render the inside of a block.
                while self.cell(eye.map(|v| v.floor() as i32)).is_some_and(|i| self.grid[i] != 0) {
                    eye[1] += 1.0;
                }
                (eye, norm(sub(to, from)))
            }
            _ => {
                let (yaw, pitch) = (view.yaw.to_radians(), view.pitch.to_radians());
                let back = [yaw.sin() * pitch.cos(), pitch.sin(), yaw.cos() * pitch.cos()];
                let forward = back.map(|v| -v);
                let at = view
                    .at
                    .map_or_else(|| std::array::from_fn(|i| (clip[i][0] + clip[i][1]) / 2.0), local);
                let distance = self.fit(at, forward, tan_x, tan_y, &clip) / view.zoom;
                (std::array::from_fn(|i| at[i] + back[i] * distance), forward)
            }
        };
        let (right, up) = basis(forward);
        const SAMPLES: [(f32, f32); 4] = [(0.375, 0.125), (0.875, 0.375), (0.125, 0.625), (0.625, 0.875)];
        let rows: Vec<Vec<Rgb<u8>>> = (0..h)
            .into_par_iter()
            .map(|y| {
                let pixel = |x: u32| {
                    let mut sum = [0.0f32; 3];
                    for (i, (sx, sy)) in SAMPLES.iter().enumerate() {
                        let px = ((x as f32 + sx) / w as f32 * 2.0 - 1.0) * tan_x;
                        let py = (1.0 - (y as f32 + sy) / h as f32 * 2.0) * tan_y;
                        let d = norm(std::array::from_fn(|k| forward[k] + right[k] * px + up[k] * py));
                        let soften = |seed| (hash([x as i32, y as i32, i as i32], seed) - 0.5) * 0.025;
                        let c = self.color(eye, d, &clip, &sky, [soften(1), soften(2), soften(3)]);
                        (0..3).for_each(|k| sum[k] += tone(c[k]) / 4.0);
                    }
                    Rgb(sum.map(|v| (v * 255.0 + 0.5) as u8))
                };
                (0..w).map(pixel).collect()
            })
            .collect();
        RgbImage::from_fn(w, h, |x, y| rows[y as usize][x as usize])
    }

    /// Distance at which the whole visible build fits the frame.
    fn fit(&self, at: V3, forward: V3, tan_x: f32, tan_y: f32, clip: &[[f32; 2]; 3]) -> f32 {
        let (right, up) = basis(forward);
        let mut distance = 4.0f32;
        for (i, _) in self.grid.iter().enumerate().filter(|(i, id)| **id != 0 && i % 7 == 0) {
            let x = i % self.dims[0];
            let z = i / self.dims[0] % self.dims[2];
            let y = i / (self.dims[0] * self.dims[2]);
            let p = [x as f32 + 0.5, y as f32 + 0.5, z as f32 + 0.5];
            if (0..3).all(|a| p[a] > clip[a][0] && p[a] < clip[a][1]) {
                let r = sub(p, at);
                let spread = (dot(r, right).abs() / tan_x).max(dot(r, up).abs() / tan_y);
                distance = distance.max(spread * 1.04 + 1.5 - dot(r, forward));
            }
        }
        distance
    }
}

fn basis(forward: V3) -> (V3, V3) {
    let right = norm(cross(forward, [0.0, 1.0, 0.0]));
    (right, cross(right, forward))
}

/// Where the ray meets the quad's plane: distance and position along each edge.
fn plane(q: &Quad, o: V3, d: V3, cell: [i32; 3]) -> (f32, f32, f32) {
    let from: V3 = std::array::from_fn(|i| q.origin[i] + cell[i] as f32 - o[i]);
    let t = dot(from, q.normal) / dot(d, q.normal);
    let r: V3 = std::array::from_fn(|i| d[i] * t - from[i]);
    (
        t,
        dot(r, q.edge_u) / dot(q.edge_u, q.edge_u),
        dot(r, q.edge_v) / dot(q.edge_v, q.edge_v),
    )
}

fn hit(q: &Quad, o: V3, d: V3, cell: [i32; 3]) -> Option<(f32, f32, f32)> {
    if dot(d, q.normal).abs() < 1e-7 {
        return None;
    }
    let (t, u, v) = plane(q, o, d, cell);
    ((0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v)).then_some((t, u, v))
}

fn tone(c: f32) -> f32 {
    // ACES filmic curve, then sRGB.
    let c = c * 0.8;
    let c = (c * (2.51 * c + 0.03)) / (c * (2.43 * c + 0.59) + 0.14);
    c.clamp(0.0, 1.0).powf(1.0 / 2.2)
}

struct Sky {
    sun: V3,
    sunlight: V3,
    ambient: V3,
    horizon: V3,
    zenith: V3,
}

impl Sky {
    fn new(time: Time) -> Self {
        match time {
            Time::Day => Sky {
                sun: norm([0.55, 0.85, 0.35]),
                sunlight: [1.75, 1.62, 1.4],
                ambient: [0.5, 0.6, 0.76],
                horizon: [0.62, 0.78, 0.95],
                zenith: [0.2, 0.42, 0.85],
            },
            Time::Sunset => Sky {
                sun: norm([0.85, 0.3, 0.4]),
                sunlight: [2.1, 1.15, 0.55],
                ambient: [0.36, 0.36, 0.52],
                horizon: [1.0, 0.5, 0.25],
                zenith: [0.16, 0.2, 0.45],
            },
            Time::Night => Sky {
                sun: norm([0.4, 0.85, -0.3]),
                sunlight: [0.05, 0.07, 0.12],
                ambient: [0.035, 0.05, 0.1],
                horizon: [0.02, 0.035, 0.08],
                zenith: [0.004, 0.007, 0.02],
            },
        }
    }

    fn at(&self, d: V3) -> V3 {
        let t = d[1].abs().powf(0.6);
        std::array::from_fn(|i| self.horizon[i] + (self.zenith[i] - self.horizon[i]) * t)
    }
}
