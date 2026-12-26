//! Tests farms and redstone by running them on a private, real Minecraft server.

mod player;
mod rcon;
mod server;

use crate::script::Build;
use crate::world::{AIR, Pos};
use anyhow::{Context, Result, bail};
use rcon::Rcon;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const TICKS_PER_HOUR: f64 = 72_000.0;
const SAMPLES: u32 = 20;
/// Tests stop early after this much real time and report on what they got through.
const PATIENCE: Duration = Duration::from_secs(120);

const SETTLED: Duration = Duration::from_secs(2);

pub struct Options {
    /// Paper, Spigot-based or vanilla server jar.
    pub server: PathBuf,
    pub java: String,
    /// The user has accepted the Minecraft EULA.
    pub eula: bool,
    /// Folder of an existing server whose gameplay settings are copied.
    pub config_from: Option<PathBuf>,
    /// Overrides such as `spigot:world-settings.default.ticks-per.hopper-transfer=8`.
    pub settings: Vec<String>,
    pub minutes: f64,
    /// Ticks at the start that run one at a time, recording watched blocks.
    pub trace: u32,
    /// World height of the script's y = 0.
    pub height: i32,
}

type Counts = BTreeMap<String, u64>;

struct Bench<'a> {
    build: &'a Build,
    rcon: Rcon,
    origin: Pos,
    started_at: i64,
    /// What the server said to each timed command.
    replies: Vec<String>,
    server: &'a server::Server,
    snapshots: i64,
}

pub fn test(build: &Build, options: &Options) -> Result<String> {
    let (min, max) = build.world.bounds().context("the script placed no blocks")?;
    let containers: Vec<Pos> = build
        .world
        .cells()
        .into_iter()
        .filter(|&(_, id)| id > AIR && holds_items(&build.palette.states[id as usize].name))
        .map(|c| c.0)
        .collect();
    if let Some((p, label)) = build.world.outputs.iter().find(|(p, _)| !containers.contains(p)) {
        bail!("output \"{label}\" at {p:?} is not a container");
    }

    let server = server::start(build, options, &containers)?;
    let mut bench = Bench {
        build,
        rcon: Rcon::connect(server.rcon_port, &server.password)?,
        origin: [0, options.height, 0],
        started_at: 0,
        replies: vec![],
        server: &server,
        snapshots: 0,
    };
    let echo_first = server.packets["protocol"].as_i64() >= Some(777);
    let mut _player = player::join(server.port, server.packets.clone(), echo_first)?;
    if !bench.player_stays()? {
        _player = player::join(server.port, server.packets.clone(), !echo_first)?;
        if !bench.player_stays()? {
            bail!("{} doesn't accept the test player, so it can't be tested on", server.version);
        }
    }
    for rule in &server.gamerules {
        bench.rcon.run(&format!("gamerule {rule}"))?;
    }
    let stand = build.player.unwrap_or([
        (min[0] + max[0]) as f64 / 2.0,
        max[1] as f64 + 3.0,
        (min[2] + max[2]) as f64 / 2.0,
    ]);
    bench.rcon.run("gamemode creative @a")?;
    bench.rcon.run(&format!(
        "tp @a {} {} {}",
        stand[0] + 0.5,
        stand[1] + options.height as f64,
        stand[2] + 0.5
    ))?;
    let in_range = bench.place(min, max)?;
    bench.started_at = bench.time()?;

    for (i, (ticks, command)) in build.repeats.iter().enumerate() {
        let reply = bench.rcon.run(&format!("schedule function pandabuild:repeat{i} {ticks}t"))?;
        if !reply.contains("Scheduled") {
            bail!("every({ticks}, \"{command}\") is not a valid command");
        }
    }

    let total = (options.minutes * 1200.0).round().max(options.trace as f64) as u32;
    let trace = bench.trace(options.trace)?;
    let broken = bench.broken(options.trace.max(40))?;

    let mut stops: BTreeSet<u32> = (1..=SAMPLES)
        .map(|i| (total as u64 * i as u64 / SAMPLES as u64) as u32)
        .collect();
    stops.extend(build.actions.iter().map(|a| a.0).filter(|&t| t < total));
    let mut made: BTreeMap<String, Vec<(u32, Counts)>> = BTreeMap::new();
    let mut overflowed = BTreeSet::new();
    let clock = Instant::now();
    let mut now = bench.elapsed()?;
    for stop in stops {
        if stop > now {
            bench.sprint(stop - now)?;
            now = bench.elapsed()?;
        }
        bench.act(stop, options.trace)?;
        if !build.world.outputs.is_empty() {
            bench.function("outputs")?;
            let stored = bench.stored()?;
            let mut room = BTreeSet::new();
            for (i, (p, label)) in build.world.outputs.iter().enumerate() {
                let (counts, full) = bench.items(*p, &stored[format!("output{i}")]);
                if !full {
                    room.insert(label);
                }
                made.entry(label.clone()).or_default().push((now, counts));
            }
            // Outputs that share a label, such as both halves of a chest, are only full together.
            overflowed.extend(build.world.outputs.iter().map(|o| &o.1).filter(|l| !room.contains(l)));
        }
        if clock.elapsed() > PATIENCE {
            break;
        }
    }

    if !bench.online()? {
        bail!("the test player was disconnected or died during the test, so the results would be wrong");
    }
    let hours = now as f64 / TICKS_PER_HOUR;
    let mut out = format!(
        "Ran {:.1} minutes of game time ({now} ticks) on {} in {:.0} s, script y = 0 at Y {}.\n",
        now as f64 / 1200.0,
        server.version,
        clock.elapsed().as_secs_f64(),
        options.height
    );
    if !in_range {
        writeln!(
            out,
            "WARNING: part of the build is beyond the server's simulation distance from the player, so it stood still."
        )?;
    }
    if now < total {
        writeln!(
            out,
            "Stopped early: the farm runs too slowly to finish {} minutes.",
            options.minutes
        )?;
    }
    report_outputs(&mut out, &made, hours, now)?;
    for label in overflowed {
        writeln!(
            out,
            "WARNING: \"{label}\" filled up between counts, so the real rate is higher. Use a larger output or a shorter test."
        )?;
    }
    bench.report_containers(&mut out, &containers, &made, hours)?;
    bench.report_entities(&mut out)?;
    bench.report_experience(&mut out, hours)?;
    out += &broken;
    let late = bench.changed()?;
    if !late.is_empty() && broken.is_empty() {
        writeln!(
            out,
            "\nBlocks that were different at the end (normal for harvested or moved blocks):\n{late}"
        )?;
    }
    if !bench.replies.is_empty() {
        writeln!(
            out,
            "\nTimed commands (tick: command -> reply):\n{}",
            bench.replies.join("\n")
        )?;
    }
    out += &trace;
    Ok(out)
}

fn holds_items(name: &str) -> bool {
    const KINDS: [&str; 10] = [
        "barrel",
        "hopper",
        "dropper",
        "dispenser",
        "furnace",
        "blast_furnace",
        "smoker",
        "crafter",
        "brewing_stand",
        "campfire",
    ];
    KINDS.contains(&name) || (name.ends_with("chest") && name != "ender_chest") || name.ends_with("shulker_box")
}

fn slots(name: &str) -> usize {
    match name {
        "hopper" | "brewing_stand" => 5,
        "dropper" | "dispenser" | "crafter" => 9,
        "campfire" => 4,
        n if n.ends_with("furnace") || n == "smoker" => 3,
        _ => 27,
    }
}

/// Adds up items, looking inside shulker boxes and bundles too.
fn count(value: &Value, into: &mut Counts) {
    match value {
        Value::Array(list) => list.iter().for_each(|v| count(v, into)),
        Value::Object(map) => {
            if let (Some(id), Some(n)) = (
                map.get("id").and_then(Value::as_str),
                map.get("count").and_then(Value::as_u64),
            ) {
                *into.entry(id.trim_start_matches("minecraft:").into()).or_default() += n;
            }
            map.values().for_each(|v| count(v, into));
        }
        _ => {}
    }
}

fn list(counts: &Counts) -> String {
    let items: Vec<_> = counts.iter().map(|(id, n)| format!("{id} {n}")).collect();
    items.join(", ")
}

fn report_outputs(out: &mut String, made: &BTreeMap<String, Vec<(u32, Counts)>>, hours: f64, ticks: u32) -> Result<()> {
    if made.is_empty() {
        writeln!(
            out,
            "\nNo outputs are marked. Call output(x, y, z) on the collection chests to measure items per hour."
        )?;
        return Ok(());
    }
    writeln!(out, "\nPer hour:")?;
    let mut sum = Counts::new();
    for (label, samples) in made {
        let half = samples[..samples.len() / 2].last().map_or(0, |s| s.0);
        let mut totals = Counts::new();
        let mut late = Counts::new();
        for (tick, counts) in samples {
            for (id, n) in counts {
                *totals.entry(id.clone()).or_default() += n;
                *sum.entry(id.clone()).or_default() += n;
                if *tick > half {
                    *late.entry(id.clone()).or_default() += n;
                }
            }
        }
        if totals.is_empty() {
            writeln!(out, "  {label}: nothing arrived")?;
        }
        for (id, n) in &totals {
            let first = samples.iter().find(|s| s.1.contains_key(id)).map_or(0, |s| s.0);
            writeln!(
                out,
                "  {label}: {id} {:.0}/h over the second half, {:.0}/h over the whole run ({n} items, the first by minute {:.1})",
                late.get(id).copied().unwrap_or(0) as f64 * TICKS_PER_HOUR / (ticks - half) as f64,
                *n as f64 / hours,
                first as f64 / 1200.0
            )?;
        }
    }
    if made.len() > 1 {
        let all: Vec<_> = sum.iter().map(|(id, n)| format!("{id} {:.0}/h", *n as f64 / hours)).collect();
        writeln!(out, "  All outputs over the whole run: {}", all.join(", "))?;
    }
    Ok(())
}

impl Bench<'_> {
    fn world(&self, p: Pos) -> String {
        format!(
            "{} {} {}",
            p[0] + self.origin[0],
            p[1] + self.origin[1],
            p[2] + self.origin[2]
        )
    }

    fn online(&mut self) -> Result<bool> {
        Ok(self.rcon.run("execute if entity @a")?.contains("passed"))
    }

    /// Whether the player joins and is still there after its first teleport.
    fn player_stays(&mut self) -> Result<bool> {
        let started = Instant::now();
        while started.elapsed() < Duration::from_secs(10) {
            if self.online()? {
                std::thread::sleep(Duration::from_secs(1));
                return self.online();
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        Ok(false)
    }

    fn wait_for(&mut self, what: &str, mut ready: impl FnMut(&mut Self) -> Result<bool>) -> Result<()> {
        let started = Instant::now();
        while !ready(self)? {
            if started.elapsed() > Duration::from_secs(30) {
                bail!("timed out waiting for {what}");
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        Ok(())
    }

    /// Whether the chunks at the build's corners are running.
    fn loaded(&mut self, min: Pos, max: Pos) -> Result<bool> {
        for (x, z) in [(min[0], min[2]), (max[0], min[2]), (min[0], max[2]), (max[0], max[2])] {
            let at = self.world([x, min[1], z]);
            if !self.rcon.run(&format!("execute if loaded {at}"))?.contains("passed") {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Pastes the build. Returns false if the player is too far away to keep all of it running.
    fn place(&mut self, min: Pos, max: Pos) -> Result<bool> {
        // Joining and teleporting keep chunks running for a moment by themselves. Let that run out while
        // the player's own chunks load, and only trust the area once it has stayed loaded for a while.
        let started = Instant::now();
        let mut loaded_since = None;
        let in_range = loop {
            if self.loaded(min, max)? {
                if loaded_since.get_or_insert_with(Instant::now).elapsed() > SETTLED && started.elapsed() > 2 * SETTLED {
                    break true;
                }
            } else {
                loaded_since = None;
                if started.elapsed() > Duration::from_secs(12) {
                    break false;
                }
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        self.rcon.run("tick freeze")?;
        let mut areas = vec![];
        if !in_range {
            // Loaded only for the paste, so the parts out of range stand still as they would in game.
            for x in (min[0]..=max[0]).step_by(256) {
                for z in (min[2]..=max[2]).step_by(256) {
                    areas.push(format!("{x} {z} {} {}", (x + 255).min(max[0]), (z + 255).min(max[2])));
                }
            }
        }
        for area in &areas {
            self.rcon.run(&format!("forceload add {area}"))?;
        }
        if !in_range {
            self.wait_for("the area to load", |b| b.loaded(min, max))?;
        }
        let at = self.world(min);
        let reply = self.rcon.run(&format!("place template pandabuild:build {at}"))?;
        if !reply.contains("Loaded template") && !reply.contains("Generated") {
            bail!("the server could not place the build: {reply}");
        }
        for area in &areas {
            self.rcon.run(&format!("forceload remove {area}"))?;
        }
        Ok(in_range)
    }

    fn time(&mut self) -> Result<i64> {
        let reply = self.rcon.run("time query gametime")?;
        let digits: String = reply.chars().filter(char::is_ascii_digit).collect();
        digits.parse().with_context(|| format!("unexpected time reply: {reply}"))
    }

    fn elapsed(&mut self) -> Result<u32> {
        Ok(u32::try_from(self.time()? - self.started_at)?)
    }

    fn sprint(&mut self, ticks: u32) -> Result<()> {
        let target = self.time()? + ticks as i64;
        self.rcon.run(&format!("tick sprint {ticks}"))?;
        let started = Instant::now();
        while self.time()? < target {
            if started.elapsed() > PATIENCE {
                self.rcon.run("tick sprint stop")?;
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        Ok(())
    }

    /// Runs the actions due at `tick`, unless the trace already did.
    fn act(&mut self, tick: u32, traced: u32) -> Result<()> {
        for (_, command) in self.build.actions.iter().filter(|a| a.0 == tick && tick >= traced) {
            self.action(tick, command)?;
        }
        Ok(())
    }

    fn action(&mut self, tick: u32, command: &str) -> Result<()> {
        let [x, y, z] = self.origin;
        let command = command.trim_start_matches('/');
        let reply = self
            .rcon
            .run(&format!("execute positioned {x} {y} {z} run {command}"))
            .with_context(|| format!("running \"{command}\""))?;
        self.replies.push(format!("  {tick}: {command} -> {}", reply.trim()));
        Ok(())
    }

    fn trace(&mut self, ticks: u32) -> Result<String> {
        if ticks == 0 {
            return Ok(String::new());
        }
        let mut watched = vec![];
        for (p, label) in &self.build.world.watches {
            let state = &self.build.palette.states[self.build.world.get(*p) as usize];
            let mut props = self.build.palette.assets.properties(&state.name)?;
            if state.name == "redstone_wire" {
                props = [("power".to_string(), (0..16).map(|n| n.to_string()).collect())].into();
            }
            // Which way a block faces doesn't change; only its powered parts are interesting.
            let probes: Vec<(String, Vec<String>)> = props
                .into_iter()
                .filter(|(k, _)| !["facing", "waterlogged", "axis", "face"].contains(&k.as_str()))
                .map(|(k, v)| (k, v.into_iter().collect()))
                .collect();
            watched.push((*p, label, state.name.clone(), probes, String::new(), vec![]));
        }
        self.rcon.run("tick rate 1000")?;
        for tick in 0..=ticks {
            for w in &mut watched {
                let now = self.state(w.0, &w.2, &w.3, &w.4)?;
                if now != w.4 {
                    w.5.push(format!("{tick}: {now}"));
                    w.4 = now;
                }
            }
            if tick == ticks {
                break;
            }
            for (_, command) in self.build.actions.iter().filter(|a| a.0 == tick) {
                self.action(tick, command)?;
            }
            let target = self.time()? + 1;
            self.rcon.run("tick step 1")?;
            while self.time()? < target {}
        }
        self.rcon.run("tick rate 20")?;
        let mut out = String::new();
        if !watched.is_empty() {
            writeln!(out, "\nWatched blocks over the first {ticks} ticks (tick: new state):")?;
        }
        for (_, label, _, _, _, changes) in watched {
            let more = changes.len().saturating_sub(40);
            write!(out, "  {label}: {}", changes[..changes.len() - more].join(" | "))?;
            writeln!(
                out,
                "{}",
                if more > 0 {
                    format!(" | ({more} more changes)")
                } else {
                    String::new()
                }
            )?;
        }
        Ok(out)
    }

    /// The block's state as text, trying the previous values first because most ticks change nothing.
    fn state(&mut self, p: Pos, name: &str, probes: &[(String, Vec<String>)], last: &str) -> Result<String> {
        let at = self.world(p);
        let is = |b: &mut Self, block: &str| -> Result<bool> {
            Ok(b.rcon.run(&format!("execute if block {at} {block}"))?.contains("passed"))
        };
        if !is(self, name)? {
            return Ok(if is(self, "air")? { "air" } else { "another block" }.into());
        }
        if last.contains('=') && is(self, &format!("{name}[{last}]"))? {
            return Ok(last.into());
        }
        let mut out = vec![];
        for (key, values) in probes {
            for value in values {
                if is(self, &format!("{name}[{key}={value}]"))? {
                    out.push(format!("{key}={value}"));
                    break;
                }
            }
        }
        Ok(if out.is_empty() { "present".into() } else { out.join(",") })
    }

    /// Blocks that pop off or get washed away show up soon after pasting.
    fn broken(&mut self, by: u32) -> Result<String> {
        let now = self.elapsed()?;
        if now < by {
            if let Some((_, command)) = self.build.actions.iter().find(|a| a.0 >= now && a.0 < by) {
                bail!("\"{command}\" runs within the first {by} ticks; set trace to at least {by}");
            }
            self.sprint(by - now)?;
        }
        let changed = self.changed()?;
        Ok(if changed.is_empty() {
            String::new()
        } else {
            format!(
                "\nWARNING: blocks that changed within {by} ticks of pasting (popped off, washed away or moved by pistons):\n{changed}\n"
            )
        })
    }

    fn changed(&mut self) -> Result<String> {
        self.rcon.run("data modify storage pandabuild:test bad set value []")?;
        for i in 0..server::check_files(self.build) {
            self.function(&format!("check{i}"))?;
        }
        let bad = &self.stored()?["bad"];
        let mut groups: BTreeMap<String, Vec<Pos>> = BTreeMap::new();
        for index in bad.as_array().into_iter().flatten().filter_map(Value::as_u64) {
            let (p, id) = self.build.world.cells()[index as usize];
            groups
                .entry(self.build.palette.states[id as usize].name.clone())
                .or_default()
                .push(p);
        }
        let lines: Vec<_> = groups
            .into_iter()
            .map(|(name, at)| {
                let some: Vec<_> = at.iter().take(6).map(|p| format!("({} {} {})", p[0], p[1], p[2])).collect();
                let more = if at.len() > 6 { " ..." } else { "" };
                format!("  {name} x{}: {}{more}", at.len(), some.join(" "))
            })
            .collect();
        Ok(lines.join("\n"))
    }

    /// Runs one of the data pack's functions, whose positions are relative to the script's origin.
    fn function(&mut self, name: &str) -> Result<()> {
        let [x, y, z] = self.origin;
        self.rcon
            .run(&format!("execute positioned {x} {y} {z} run function pandabuild:{name}"))?;
        Ok(())
    }

    /// Everything in the test's command storage. It is read from the save file because servers shorten
    /// long console replies.
    fn stored(&mut self) -> Result<Value> {
        self.snapshots += 1;
        let number = self.snapshots;
        self.rcon
            .run(&format!("data modify storage pandabuild:test snapshot set value {number}"))?;
        self.rcon.run("save-all flush")?;
        let data = self.server.folder.join("world/data");
        let files = [
            data.join("command_storage_pandabuild.dat"),
            data.join("pandabuild/command_storage.dat"),
        ];
        let file = files.iter().find(|f| f.exists()).context("the server saved no results")?;
        let stored = crate::nbt::read(file)?["data"]["contents"]["test"].take();
        if stored["snapshot"] != number {
            bail!("the server didn't save its latest results");
        }
        Ok(stored)
    }

    /// Items in a container, and whether every slot is taken.
    fn items(&self, p: Pos, stored: &Value) -> (Counts, bool) {
        let mut counts = Counts::new();
        count(stored, &mut counts);
        let name = &self.build.palette.states[self.build.world.get(p) as usize].name;
        (counts, stored.as_array().is_some_and(|l| l.len() >= slots(name)))
    }

    fn report_containers(
        &mut self,
        out: &mut String,
        containers: &[Pos],
        made: &BTreeMap<String, Vec<(u32, Counts)>>,
        hours: f64,
    ) -> Result<()> {
        let mut left = Counts::new();
        let mut before = Counts::new();
        let mut clogged = vec![];
        self.function("containers")?;
        let stored = self.stored()?;
        for (i, &p) in containers.iter().enumerate() {
            if self.build.world.outputs.iter().any(|o| o.0 == p) {
                continue;
            }
            for (_, items) in self.build.world.data.get(&p).into_iter().flatten().filter(|d| d.0 == "Items") {
                count(&crate::nbt::json(items.clone()), &mut before);
            }
            let (counts, full) = self.items(p, &stored[format!("container{i}")]);
            if full {
                clogged.push(p);
            }
            for (id, n) in counts {
                *left.entry(id).or_default() += n;
            }
        }
        let delivered = |id: &String| -> u64 {
            let samples = made.values().flatten();
            samples.map(|(_, counts)| counts.get(id).copied().unwrap_or(0)).sum()
        };
        let used: Vec<_> = before
            .iter()
            .map(|(id, &n)| (id, n.saturating_sub(left.get(id).copied().unwrap_or(0) + delivered(id))))
            .filter(|&(_, n)| n > 0)
            .map(|(id, n)| format!("{id} {:.0}/h ({n} items)", n as f64 / hours))
            .collect();
        if !used.is_empty() {
            writeln!(
                out,
                "\nUsed up, net, from the containers' starting contents: {}",
                used.join(", ")
            )?;
        }
        if !left.is_empty() {
            writeln!(out, "\nStill inside other containers: {}", list(&left))?;
        }
        if !clogged.is_empty() {
            let some: Vec<_> = clogged
                .iter()
                .take(8)
                .map(|p| format!("({} {} {})", p[0], p[1], p[2]))
                .collect();
            writeln!(
                out,
                "Containers with every slot taken at the end, a sign of a bottleneck: {} of {}: {}",
                clogged.len(),
                containers.len(),
                some.join(" ")
            )?;
        }
        Ok(())
    }

    /// Experience the player picked up, and what was still lying around.
    fn report_experience(&mut self, out: &mut String, hours: f64) -> Result<()> {
        self.rcon
            .run("data modify storage pandabuild:test xp set from entity @p XpTotal")?;
        self.rcon.run("data modify storage pandabuild:test orbs set value []")?;
        self.rcon.run(
            "execute as @e[type=experience_orb,distance=0..] run data modify storage pandabuild:test orbs append from entity @s",
        )?;
        let stored = self.stored()?;
        let taken = stored["xp"].as_i64().unwrap_or(0);
        let orbs = stored["orbs"].as_array().into_iter().flatten();
        // An orb can stand for several equal ones.
        let lying: i64 = orbs
            .map(|o| o["Value"].as_i64().unwrap_or(0) * o["Count"].as_i64().unwrap_or(1))
            .sum();
        if taken + lying > 0 {
            writeln!(
                out,
                "Experience: {:.0}/h reached the player ({taken} points), {lying} points still lying around",
                taken as f64 / hours
            )?;
        }
        Ok(())
    }

    /// The blocks that hold the most of the given entity positions.
    fn busiest<'v>(&self, positions: impl Iterator<Item = &'v Value>, most: usize) -> String {
        let mut places: BTreeMap<Vec<i64>, usize> = BTreeMap::new();
        for place in positions {
            let at = place.as_array().into_iter().flatten().filter_map(Value::as_f64);
            let at = at.zip(self.origin).map(|(v, o)| v.floor() as i64 - o as i64).collect();
            *places.entry(at).or_default() += 1;
        }
        let mut places: Vec<_> = places.into_iter().collect();
        places.sort_by_key(|p| std::cmp::Reverse(p.1));
        let some: Vec<_> = places
            .iter()
            .take(most)
            .map(|(p, n)| format!("({} {} {}) x{n}", p[0], p[1], p[2]))
            .collect();
        some.join(", ")
    }

    fn report_entities(&mut self, out: &mut String) -> Result<()> {
        self.rcon.run("data modify storage pandabuild:test drops set value []")?;
        self.rcon
            .run("execute as @e[type=item,distance=0..] run data modify storage pandabuild:test drops append from entity @s")?;
        let stored = self.stored()?;
        let items = stored["drops"].as_array().into_iter().flatten();
        // Items on their way to a hopper are young; older ones are stuck.
        let (moving, stuck): (Vec<_>, Vec<_>) = items.partition(|i| i["Age"].as_i64().is_some_and(|age| age < 1200));
        for (title, found) in [("under a minute old", moving), ("older than a minute", stuck)] {
            if found.is_empty() {
                continue;
            }
            let mut drops = Counts::new();
            for item in &found {
                count(&item["Item"], &mut drops);
            }
            let places = self.busiest(found.iter().map(|i| &i["Pos"]), 6);
            writeln!(
                out,
                "Lying on the ground, {title}: {}. Most stacks at: {}",
                list(&drops),
                places
            )?;
        }
        const SAYS: &str = " has the following entity data: ";
        let reply = self
            .rcon
            .run("execute as @e[type=!item,type=!experience_orb,type=!player,distance=0..] run data get entity @s Air")?;
        let mut alive = Counts::new();
        let mut names: Vec<_> = reply.split(SAYS).collect();
        names.pop();
        for name in names {
            // Replies run together, so the previous one's number, such as 300s, comes first.
            let name = name.trim_start_matches(|c: char| c.is_ascii_digit() || c == '-' || c == 's' || c.is_whitespace());
            *alive.entry(name.into()).or_default() += 1;
        }
        if !alive.is_empty() {
            writeln!(out, "Entities at the end: {}", list(&alive))?;
            self.rcon.run("data modify storage pandabuild:test places set value []")?;
            self.rcon.run(
                "execute as @e[type=!item,type=!experience_orb,type=!player,distance=0..] run data modify storage pandabuild:test places append from entity @s Pos",
            )?;
            let stored = self.stored()?;
            let places = self.busiest(stored["places"].as_array().into_iter().flatten(), 10);
            writeln!(out, "  Most of them are at: {places}")?;
        }
        Ok(())
    }
}
