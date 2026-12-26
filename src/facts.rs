//! Looks up drops, spawns and recipes in the game's own data, so rates can be worked out before building.

use anyhow::{Context, Result, bail};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fmt::Write;
use std::fs::File;
use std::io::Read;
use std::path::Path;

/// Looting or Fortune levels drops are listed for.
const LEVELS: [i64; 2] = [0, 3];
const MOST: usize = 40;

/// How likely each stack size is.
type Counts = BTreeMap<i64, f64>;

pub struct Data {
    loot: BTreeMap<String, Value>,
    recipes: BTreeMap<String, Value>,
    /// Natural spawns per biome and per structure, by mob category.
    spawns: BTreeMap<String, Value>,
}

impl Data {
    pub fn load(jar: &Path) -> Result<Self> {
        let mut zip = zip::ZipArchive::new(File::open(jar)?)?;
        let mut data = Self {
            loot: BTreeMap::new(),
            recipes: BTreeMap::new(),
            spawns: BTreeMap::new(),
        };
        for i in 0..zip.len() {
            let mut file = zip.by_index(i)?;
            let path = file.name()?.to_string();
            let Some(name) = path.strip_prefix("data/minecraft/").and_then(|p| p.strip_suffix(".json")) else {
                continue;
            };
            let folders = ["loot_table/", "recipe/", "worldgen/biome/", "worldgen/structure/"];
            let Some(folder) = folders.into_iter().find(|f| name.starts_with(f)) else {
                continue;
            };
            let mut text = String::new();
            file.read_to_string(&mut text)?;
            let mut json: Value = serde_json::from_str(&text).with_context(|| format!("reading {path}"))?;
            let name = name[folder.len()..].to_string();
            match folder {
                "loot_table/" => data.loot.insert(name, json),
                "recipe/" => data.recipes.insert(name, json),
                "worldgen/biome/" => data.spawns.insert(format!("biome {name}"), natural_spawns(&mut json).take()),
                _ => data.spawns.insert(
                    format!("structure {name}"),
                    json["spawn_overrides"]
                        .as_object()
                        .into_iter()
                        .flatten()
                        .map(|(k, v)| (k.clone(), v["spawns"].clone()))
                        .collect(),
                ),
            };
        }
        if data.loot.is_empty() {
            bail!("{} holds no game data", jar.display());
        }
        Ok(data)
    }

    pub fn find(&self, search: &str) -> Result<String> {
        let search = search.trim().trim_start_matches("minecraft:").replace(' ', "_");
        if search.is_empty() {
            bail!("name a mob, block, item, biome, structure or loot table");
        }
        let mut out = String::new();
        let last = |name: &str| name.rsplit('/').next() == Some(&search);
        for (name, table) in self.loot.iter().filter(|(n, _)| last(n) || **n == search) {
            writeln!(out, "{}", self.drops(name, table)?)?;
        }
        for (place, spawns) in &self.spawns {
            if place.split(' ').nth(1) == Some(&search) {
                writeln!(out, "Natural spawns in {place}:")?;
                for (category, list) in spawns.as_object().into_iter().flatten() {
                    for (mob, share, group) in shares(list) {
                        writeln!(out, "  {category}: {mob} {}, groups of {group}", percent(share))?;
                    }
                }
                writeln!(out)?;
            }
        }
        out += &self.homes(&search)?;
        out += &self.recipes(&search)?;
        if out.is_empty() {
            bail!(
                "nothing is called \"{search}\". Similar: {}",
                self.similar(&search).join(", ")
            );
        }
        Ok(out.trim_end().into())
    }

    #[cfg(test)]
    pub fn check(&self) -> Result<()> {
        for (name, table) in &self.loot {
            self.drops(name, table).with_context(|| name.clone())?;
        }
        Ok(())
    }

    fn drops(&self, name: &str, table: &Value) -> Result<String> {
        let mut rows = vec![];
        self.table(table, 1.0, &[], &mut rows, 0)?;
        let bonus = if name.starts_with("blocks/") { "Fortune" } else { "Looting" };
        let mut out = format!("Drops of {name}, average each time:\n");
        for row in &rows {
            write!(out, "  {} {}", row.item, number(row.average[0]))?;
            if (row.average[1] - row.average[0]).abs() > 1e-6 {
                write!(out, " ({bonus} III: {})", number(row.average[1]))?;
            }
            if !row.when.is_empty() {
                write!(out, ", {}", row.when.join(", "))?;
            }
            out.push('\n');
        }
        if rows.is_empty() {
            out += "  nothing\n";
        }
        Ok(out)
    }

    fn table(&self, table: &Value, scale: f64, when: &[String], rows: &mut Vec<Row>, depth: usize) -> Result<()> {
        // Tables can include each other.
        if depth > 6 {
            bail!("loot tables nest too deeply");
        }
        for pool in array(&table["pools"]) {
            let (chance, terms) = conditions(&limits(pool));
            let when = [when, &terms].concat();
            let rolls = mean(&spread(&pool["rolls"], 0)?);
            let shared: Vec<&Value> = functions(table).into_iter().chain(functions(pool)).collect();
            let weight = |e: &Value| e["weight"].as_f64().unwrap_or(1.0);
            for entry in array(&pool["entries"]) {
                // Only entries whose conditions hold take part. Assume no more of them hold than this one needs.
                let own = conditions(&limits(entry)).1;
                let all: f64 = array(&pool["entries"])
                    .filter(|e| {
                        let other = conditions(&limits(e)).1;
                        other.is_empty() || other == own
                    })
                    .map(weight)
                    .sum();
                let part = chance.map(|c| c * rolls * scale * weight(entry) / all);
                self.entry(entry, part, &when, &shared, rows, depth)?;
            }
        }
        Ok(())
    }

    fn entry(
        &self,
        entry: &Value,
        scale: [f64; 2],
        when: &[String],
        shared: &[&Value],
        rows: &mut Vec<Row>,
        depth: usize,
    ) -> Result<()> {
        let (chance, terms) = conditions(&limits(entry));
        let scale = [scale[0] * chance[0], scale[1] * chance[1]];
        let when = [when, &terms].concat();
        match short(&entry["type"]) {
            "alternatives" => {
                let mut left = scale;
                let mut before = false;
                for child in array(&entry["children"]) {
                    let mut when = when.clone();
                    if before {
                        when.push("if nothing above applies".into());
                    }
                    self.entry(child, left, &when, shared, rows, depth)?;
                    let (chance, terms) = conditions(&limits(child));
                    if terms.is_empty() {
                        left = std::array::from_fn(|i| left[i] * (1.0 - chance[i]));
                    }
                    before |= !terms.is_empty();
                }
            }
            "loot_table" => {
                let named = entry["value"].as_str().map(plain);
                let table = match named {
                    Some(name) => self.loot.get(name).with_context(|| format!("no loot table {name}"))?,
                    None => &entry["value"],
                };
                // Both levels share a table's own chances, so follow it once per level.
                let mut found = [vec![], vec![]];
                for (i, list) in found.iter_mut().enumerate() {
                    self.table(table, scale[i], &when, list, depth + 1)?;
                }
                let [plain, enchanted] = found;
                rows.extend(plain.into_iter().zip(enchanted).map(|(mut a, b)| {
                    a.average[1] = b.average[1];
                    a
                }));
            }
            "item" => {
                let functions: Vec<&Value> = functions(entry).into_iter().chain(shared.iter().copied()).collect();
                let potion = functions.iter().find_map(|f| f["id"].as_str());
                let item = match potion {
                    Some(potion) => format!("{} ({})", short(&entry["name"]), plain(potion)),
                    None => short(&entry["name"]).into(),
                };
                let average = |terms: &[String]| -> Result<[f64; 2]> {
                    let mut average = [0.0; 2];
                    for (i, &level) in LEVELS.iter().enumerate() {
                        let mut counts = Counts::from([(1, 1.0)]);
                        for function in &functions {
                            let (chance, needs) = conditions(&limits(function));
                            if needs.is_empty() || needs == terms {
                                let changed = apply(function, &counts, level)?;
                                counts = mix(&counts, &changed, chance[i]);
                            }
                        }
                        average[i] = scale[i] * counts.iter().map(|(&n, p)| n.max(0) as f64 * p).sum::<f64>();
                    }
                    Ok(average)
                };
                let usual = average(&[])?;
                // Some amounts depend on a block's state or the like. Each such case gets its own line.
                let mut cases: Vec<Vec<String>> = functions.iter().map(|f| conditions(&limits(f)).1).collect();
                cases.sort();
                cases.dedup();
                let mut special = vec![];
                for case in cases.into_iter().filter(|c| !c.is_empty()) {
                    let amount = average(&case)?;
                    if amount != usual {
                        special.push(Row {
                            item: item.clone(),
                            average: amount,
                            when: [when.as_slice(), &case].concat(),
                        });
                    }
                }
                rows.push(Row {
                    item,
                    average: usual,
                    when,
                });
                rows.extend(special);
            }
            "tag" => rows.push(Row {
                item: format!("one of #{}", short(&entry["name"])),
                average: scale,
                when,
            }),
            "empty" | "dynamic" => {}
            other => bail!("unknown loot entry {other}"),
        }
        Ok(())
    }

    /// Where a mob spawns by itself. Places with the same odds share a line.
    fn homes(&self, mob: &str) -> Result<String> {
        let mut groups: BTreeMap<(String, String, String), Vec<&str>> = BTreeMap::new();
        for (place, spawns) in &self.spawns {
            for (category, list) in spawns.as_object().into_iter().flatten() {
                for (_, share, group) in shares(list).into_iter().filter(|s| s.0 == mob) {
                    groups
                        .entry((category.clone(), percent(share), group))
                        .or_default()
                        .push(place);
                }
            }
        }
        let mut out = String::new();
        if !groups.is_empty() {
            writeln!(out, "Where {mob} spawns naturally (share of spawn attempts in its category):")?;
        }
        for ((category, share, group), places) in groups {
            writeln!(out, "  {category} {share}, groups of {group}: {}", places.join(", "))?;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        Ok(out)
    }

    fn recipes(&self, item: &str) -> Result<String> {
        let (mut makes, mut uses) = (vec![], vec![]);
        for recipe in self.recipes.values() {
            let result = &recipe["result"];
            let Some(id) = result["id"].as_str().or(result.as_str()) else {
                continue;
            };
            let count = result["count"].as_i64().unwrap_or(1);
            let mut needs: BTreeMap<String, usize> = BTreeMap::new();
            for row in array(&recipe["pattern"]).filter_map(Value::as_str) {
                for key in row.chars().filter(|&c| c != ' ') {
                    *needs.entry(ingredient(&recipe["key"][key.to_string()])).or_default() += 1;
                }
            }
            let single = ["ingredient", "input", "material", "base", "addition", "template"];
            for need in array(&recipe["ingredients"]).chain(single.iter().map(|k| &recipe[*k]).filter(|v| !v.is_null())) {
                *needs.entry(ingredient(need)).or_default() += 1;
            }
            let list: Vec<_> = needs.iter().map(|(name, n)| format!("{n} {name}")).collect();
            let kind = short(&recipe["type"]).trim_start_matches("crafting_");
            let mut line = format!("  {} -> {count} {} ({kind}", list.join(" + "), plain(id));
            if let Some(ticks) = recipe["cookingtime"].as_i64() {
                write!(line, ", {ticks} ticks, {} XP", recipe["experience"])?;
            }
            line.push(')');
            if plain(id) == item {
                makes.push(line);
            } else if needs.keys().any(|n| n.split(" or ").any(|n| n == item)) {
                uses.push(line);
            }
        }
        let mut out = String::new();
        for (title, mut lines) in [("Made by", makes), ("Used in", uses)] {
            if lines.is_empty() {
                continue;
            }
            let more = lines.len().saturating_sub(MOST);
            lines.truncate(MOST);
            writeln!(out, "{title}:\n{}", lines.join("\n"))?;
            if more > 0 {
                writeln!(out, "  ({more} more)")?;
            }
        }
        Ok(out)
    }

    fn similar(&self, search: &str) -> Vec<String> {
        let words: Vec<&str> = search.split('_').filter_map(|w| w.get(..4).or(w.get(..3))).collect();
        let tables = self.loot.keys().map(|n| n.rsplit('/').next().unwrap_or(n));
        let places = self.spawns.keys().filter_map(|n| n.split(' ').nth(1));
        let mut found: Vec<_> = tables
            .chain(places)
            .chain(self.recipes.keys().map(String::as_str))
            .filter(|n| words.iter().any(|w| n.contains(w)))
            .map(String::from)
            .collect();
        found.sort_by_key(|n| (n.len(), n.clone()));
        found.dedup();
        found.truncate(12);
        found
    }
}

/// A biome's mobs by category.
pub fn natural_spawns(biome: &mut Value) -> &mut Value {
    if biome.get("spawners").is_some() {
        return &mut biome["spawners"];
    }
    // Moved in Minecraft 26.3.
    &mut biome["attributes"]["minecraft:gameplay/natural_mob_spawns"]["argument"]["spawns_by_category"]
}

struct Row {
    item: String,
    average: [f64; 2],
    when: Vec<String>,
}

fn plain(id: &str) -> &str {
    id.trim_start_matches("minecraft:")
}

fn short(id: &Value) -> &str {
    plain(id.as_str().unwrap_or(""))
}

fn array(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

/// What a function or condition is. Minecraft 26 names both `type`, and stores common conditions by name.
fn kind<'a>(value: &'a Value, old: &str) -> &'a str {
    short(first(&[&value[old], &value["type"], value]))
}

/// Minecraft 26 leaves out the list around a single function or condition, and calls them differently.
fn several<'a>(owner: &'a Value, old: &str, new: &str) -> Vec<&'a Value> {
    match first(&[&owner[old], &owner[new]]) {
        Value::Array(list) => list.iter().collect(),
        Value::Null => vec![],
        one => vec![one],
    }
}

fn functions(owner: &Value) -> Vec<&Value> {
    several(owner, "functions", "modifier")
}

fn limits(owner: &Value) -> Vec<&Value> {
    several(owner, "conditions", "condition")
}

fn number(n: f64) -> String {
    let text = if n >= 0.1 { format!("{n:.3}") } else { format!("{n:.5}") };
    text.trim_end_matches('0').trim_end_matches('.').into()
}

fn percent(share: f64) -> String {
    format!("{:.1}%", share * 100.0)
}

fn mean(counts: &Counts) -> f64 {
    counts.iter().map(|(&n, p)| n as f64 * p).sum()
}

fn ingredient(value: &Value) -> String {
    match value {
        Value::Array(list) => list.iter().map(ingredient).collect::<Vec<_>>().join(" or "),
        Value::Object(o) => o.get("item").or(o.get("tag")).map(ingredient).unwrap_or_default(),
        other => short(other).into(),
    }
}

fn first<'a>(options: &[&'a Value]) -> &'a Value {
    options.iter().copied().find(|v| !v.is_null()).unwrap_or(&Value::Null)
}

/// Each mob's share of its category's spawns, with its group size.
fn shares(list: &Value) -> Vec<(&str, f64, String)> {
    let weight = |s: &Value| s["weight"].as_f64().unwrap_or(1.0);
    let all: f64 = array(list).map(weight).sum();
    array(list)
        .map(|s| {
            // Newer versions store a number provider instead of two fields.
            let count = &s["count"];
            let min = first(&[&s["minCount"], &count["min_inclusive"], count]);
            let max = first(&[&s["maxCount"], &count["max_inclusive"], count]);
            let group = if min == max { min.to_string() } else { format!("{min}-{max}") };
            (short(&s["type"]), weight(s) / all, group)
        })
        .collect()
}

/// A value that grows with the enchantment level.
fn levelled(value: &Value, level: i64) -> f64 {
    match value["base"].as_f64() {
        Some(base) => base + value["per_level_above_first"].as_f64().unwrap_or(0.0) * (level - 1) as f64,
        None => value.as_f64().unwrap_or(0.0),
    }
}

/// The odds of all random conditions at each enchantment level, and the others in words.
fn conditions(list: &[&Value]) -> ([f64; 2], Vec<String>) {
    let mut chance = [1.0; 2];
    let mut words = vec![];
    for &c in list {
        let odds: Option<[f64; 2]> = match kind(c, "condition") {
            "all_of" => {
                let (odds, more) = conditions(&array(&c["terms"]).collect::<Vec<_>>());
                words.extend(more);
                Some(odds)
            }
            "survives_explosion" => Some([1.0; 2]),
            "random_chance" => c["chance"].as_f64().map(|p| [p; 2]),
            "random_chance_with_enchanted_bonus" => Some(LEVELS.map(|level| {
                if level == 0 {
                    c["unenchanted_chance"].as_f64().unwrap_or(0.0)
                } else {
                    levelled(&c["enchanted_chance"], level)
                }
            })),
            "table_bonus" => {
                let chances: Vec<f64> = array(&c["chances"]).filter_map(Value::as_f64).collect();
                chances
                    .last()
                    .map(|&most| LEVELS.map(|l| chances.get(l as usize).copied().unwrap_or(most)))
            }
            _ => None,
        };
        match odds {
            Some(odds) => chance = [chance[0] * odds[0], chance[1] * odds[1]],
            None => words.push(describe(c)),
        }
    }
    (chance, words)
}

fn describe(c: &Value) -> String {
    match kind(c, "condition") {
        "tool/can_silk_touch" => "with Silk Touch".into(),
        "tool/can_shear" => "with shears".into(),
        "killed_by_player" => "only when a player gets the kill".into(),
        "block_state_property" | "match_block" if c["properties"].is_object() || c["state"].is_object() => {
            let props = first(&[&c["properties"], &c["state"]]).as_object().into_iter().flatten();
            let list: Vec<_> = props
                .map(|(k, v)| match v {
                    Value::String(s) => format!("{k}={s}"),
                    range => format!(
                        "{k}={}..{}",
                        range["min"].as_str().unwrap_or(""),
                        range["max"].as_str().unwrap_or("")
                    ),
                })
                .collect();
            format!("when {}", list.join(","))
        }
        "inverted" => format!("unless ({})", describe(&c["term"])),
        "any_of" => array(&c["terms"]).map(describe).collect::<Vec<_>>().join(" or "),
        "match_tool" if c.to_string().contains("silk_touch") => "with Silk Touch".into(),
        "match_tool" => format!("with {}", ingredient(&c["predicate"]["items"])),
        kind => {
            let mut detail = c.clone();
            if let Some(map) = detail.as_object_mut() {
                map.remove("condition");
                map.remove("type");
            }
            let detail: String = detail.to_string().chars().filter(|c| *c != '"').collect();
            format!("if {kind} {}", detail.replace("minecraft:", ""))
        }
    }
}

/// How likely each whole number a number provider gives is.
fn spread(value: &Value, fallback: i64) -> Result<Counts> {
    if let Some(n) = value.as_f64() {
        return Ok([(n.round() as i64, 1.0)].into());
    }
    let part = |key: &str| spread(&value[key], fallback).map(|c| mean(&c).round() as i64);
    Ok(match short(&value["type"]) {
        "uniform" => {
            let (min, max) = (part("min")?, part("max")?);
            (min..=max).map(|n| (n, 1.0 / (max - min + 1) as f64)).collect()
        }
        "binomial" => binomial(part("n")?, value["p"].as_f64().context("binomial without p")?),
        "constant" => [(part("value")?, 1.0)].into(),
        "" if value.is_null() => [(fallback, 1.0)].into(),
        kind => bail!("unknown number type {kind}"),
    })
}

fn binomial(tries: i64, chance: f64) -> Counts {
    let mut counts = Counts::from([(0, 1.0)]);
    for _ in 0..tries {
        counts = plus(&counts, &[(0, 1.0 - chance), (1, chance)].into());
    }
    counts
}

/// The second result with the given chance, otherwise the first.
fn mix(a: &Counts, b: &Counts, chance: f64) -> Counts {
    let mut out = Counts::new();
    for (counts, share) in [(a, 1.0 - chance), (b, chance)] {
        for (&n, p) in counts {
            *out.entry(n).or_default() += p * share;
        }
    }
    out
}

fn plus(a: &Counts, b: &Counts) -> Counts {
    combine(a, b, |x, y| x + y)
}

fn combine(a: &Counts, b: &Counts, join: impl Fn(i64, i64) -> i64) -> Counts {
    let mut out = Counts::new();
    for (&x, p) in a {
        for (&y, q) in b {
            *out.entry(join(x, y)).or_default() += p * q;
        }
    }
    out
}

/// Changes a stack's size the way a loot function does. Functions that only change the item do nothing here.
fn apply(function: &Value, counts: &Counts, level: i64) -> Result<Counts> {
    Ok(match kind(function, "function") {
        "set_count" => {
            let set = spread(&function["count"], 1)?;
            if function["add"] == true { plus(counts, &set) } else { set }
        }
        "enchanted_count_increase" => {
            let per_level = spread_continuous(&function["count"], level)?;
            // A stack of less than nothing counts as empty first.
            let more = combine(counts, &per_level, |n, extra| n.max(0) + extra);
            match function["limit"].as_i64() {
                Some(limit) if limit > 0 => more.into_iter().fold(Counts::new(), |mut all, (n, p)| {
                    *all.entry(n.min(limit)).or_default() += p;
                    all
                }),
                _ => more,
            }
        }
        "apply_bonus" => {
            let p = &function["parameters"];
            match short(&function["formula"]) {
                "ore_drops" => {
                    // One of level + 2 results; the first two leave the stack as it is.
                    let share = 1.0 / (level + 2) as f64;
                    let mut times = Counts::new();
                    for roll in 0..level + 2 {
                        *times.entry(roll.max(1)).or_default() += share;
                    }
                    if level == 0 {
                        counts.clone()
                    } else {
                        combine(counts, &times, |n, t| n * t)
                    }
                }
                "uniform_bonus_count" => {
                    let most = p["bonusMultiplier"].as_i64().context("bonus without a multiplier")? * level;
                    plus(counts, &(0..=most).map(|n| (n, 1.0 / (most + 1) as f64)).collect())
                }
                "binomial_with_bonus_count" => {
                    let extra = p["extra"].as_i64().context("bonus without extra")?;
                    let chance = p["probability"].as_f64().context("bonus without a probability")?;
                    plus(counts, &binomial(level + extra, chance))
                }
                formula => bail!("unknown bonus formula {formula}"),
            }
        }
        "limit_count" => {
            let limit = &function["limit"];
            let edge = |key: &str, fallback: f64| limit[key].as_f64().unwrap_or(fallback);
            let exact = limit.as_f64();
            let (min, max) = (
                exact.unwrap_or(edge("min", f64::MIN)) as i64,
                exact.unwrap_or(edge("max", f64::MAX)) as i64,
            );
            counts.iter().fold(Counts::new(), |mut all, (&n, p)| {
                *all.entry(n.clamp(min, max)).or_default() += p;
                all
            })
        }
        "explosion_decay" | "set_components" | "copy_components" | "copy_state" | "furnace_smelt" => counts.clone(),
        name if ["set_", "enchant_", "exploration_"].iter().any(|p| name.starts_with(p)) => counts.clone(),
        // Picks items by kind; it only matters here if it also changes how many there are.
        "filtered" if !function.to_string().contains("count") => counts.clone(),
        name => bail!("unknown loot function {name}"),
    })
}

/// Looting multiplies a random fraction by its level and rounds, so whole numbers are not equally likely.
fn spread_continuous(value: &Value, level: i64) -> Result<Counts> {
    let (Some(min), Some(max)) = (value["min"].as_f64(), value["max"].as_f64()) else {
        let fixed = mean(&spread(value, 0)?) * level as f64;
        return Ok([(fixed.round() as i64, 1.0)].into());
    };
    let (low, high) = (min * level as f64, max * level as f64);
    if high <= low {
        return Ok([(low.round() as i64, 1.0)].into());
    }
    let share = |n: i64| ((n as f64 + 0.5).min(high) - (n as f64 - 0.5).max(low)).max(0.0) / (high - low);
    Ok((low.round() as i64..=high.round() as i64).map(|n| (n, share(n))).collect())
}
