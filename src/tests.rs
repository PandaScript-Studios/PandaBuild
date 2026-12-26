//! Tests that run scripts need a Minecraft client jar, which can't be shipped, so CI skips them.
//! Run everything with `cargo test --release -- --include-ignored`.

use crate::assets::Assets;
use crate::render::{Scene, View, full_fluids};
use crate::script::{self, Build};
use crate::world::{AIR, World};
use crate::{ServerArgs, bench, export, facts, nbt};
use std::rc::Rc;

fn run(source: &str) -> anyhow::Result<Build> {
    let jar = std::env::var_os("PANDABUILD_JAR").map(Into::into);
    script::run(Rc::new(Assets::load(jar)?), source, "test", None)
}

fn build(source: &str) -> Build {
    run(source).unwrap()
}

fn error(source: &str) -> String {
    run(source).err().expect("the script should fail").to_string()
}

fn state(b: &Build, p: [i32; 3]) -> String {
    b.palette.states[b.world.get(p) as usize].to_string()
}

fn prop(b: &Build, p: [i32; 3], key: &str) -> String {
    b.palette.states[b.world.get(p) as usize].prop(key).to_string()
}

#[test]
fn world_keeps_negative_positions_and_ignores_air_in_bounds() {
    let mut w = World::default();
    w.set([-17, -1, 33], 5);
    w.set([100, 0, 0], AIR);
    assert_eq!(w.get([-17, -1, 33]), 5);
    assert_eq!(w.cells(), vec![([-17, -1, 33], 5), ([100, 0, 0], AIR)]);
    assert_eq!(w.bounds(), Some(([-17, -1, 33], [-17, -1, 33])));
}

#[test]
fn views_reject_typos() {
    assert!(View::parse("yaw=90 pitch=10 cut=y<70 time=night").is_ok());
    assert!(View::parse("jaw=90").is_err());
    assert!(View::parse("from=0,0,0").is_err());
}

#[test]
#[ignore = "needs a Minecraft jar"]
fn stairs_form_corners() {
    let b = build(
        "for i = -2, 2 do
            set(i, 0, -2, 'oak_stairs[facing=south]') set(i, 0, 2, 'oak_stairs[facing=north]')
        end
        for i = -1, 1 do
            set(-2, 0, i, 'oak_stairs[facing=east]') set(2, 0, i, 'oak_stairs[facing=west]')
        end",
    );
    assert_eq!(prop(&b, [0, 0, -2], "shape"), "straight");
    assert_eq!(prop(&b, [-2, 0, -2], "shape"), "outer_left");
    assert_eq!(prop(&b, [2, 0, -2], "shape"), "outer_right");
}

#[test]
#[ignore = "needs a Minecraft jar"]
fn fences_and_walls_connect() {
    let b = build(
        "fill(0, 0, 0, 2, 0, 0, 'oak_fence') set(3, 0, 0, 'stone')
        fill(0, 0, 5, 4, 0, 5, 'cobblestone_wall') set(2, 1, 5, 'cobblestone_wall')",
    );
    assert_eq!(prop(&b, [0, 0, 0], "east"), "true");
    assert_eq!(prop(&b, [0, 0, 0], "west"), "false");
    assert_eq!(prop(&b, [2, 0, 0], "east"), "true");
    assert_eq!(prop(&b, [1, 0, 5], "up"), "false");
    assert_eq!(prop(&b, [2, 0, 5], "up"), "true");
}

#[test]
#[ignore = "needs a Minecraft jar"]
fn doors_get_their_upper_half() {
    let b = build("set(0, 0, 0, 'oak_door[facing=east]')");
    assert_eq!(prop(&b, [0, 1, 0], "half"), "upper");
    assert_eq!(prop(&b, [0, 1, 0], "facing"), "east");
}

#[test]
#[ignore = "needs a Minecraft jar"]
fn parts_turn_mirror_and_carve() {
    let b = build(
        "fill(-20, 0, -20, 20, 0, 20, 'dirt')
        local p = part(function()
            set(2, 0, 0, 'furnace[facing=east]') set(1, 0, 0, 'air') set(3, 0, 0, 'oak_log[axis=x]')
        end)
        p:paste(0, 0, 0, { turn = 1 })
        p:paste(0, 0, 0, { mirror = true })",
    );
    assert_eq!(prop(&b, [0, 0, 2], "facing"), "south");
    assert_eq!(prop(&b, [0, 0, 3], "axis"), "z");
    assert_eq!(b.world.get([0, 0, 1]), AIR);
    assert_eq!(prop(&b, [-2, 0, 0], "facing"), "west");
}

#[test]
#[ignore = "needs a Minecraft jar"]
fn mistakes_come_back_as_useful_errors() {
    assert!(error("set(0, 0, 0, 'stone_brick')").contains("stone_bricks"));
    assert!(error("set(0, 0, 0, 'oak_stairs[facing=up]')").contains("north"));
    assert!(error("local x = nil + 1").contains("test:1"));
    assert!(error("set(1e9, 0, 0, 'stone')").contains("outside"));
}

#[test]
#[ignore = "needs a Minecraft jar"]
fn scripts_cannot_reach_other_files() {
    let folder = std::env::temp_dir();
    let assets = Rc::new(Assets::load(std::env::var_os("PANDABUILD_JAR").map(Into::into)).unwrap());
    for path in ["../secret.luau", "/etc/hosts"] {
        let source = format!("include('{path}')");
        let e = script::run(assets.clone(), &source, "test", Some(folder.clone()))
            .err()
            .unwrap();
        assert!(e.to_string().contains("next to the script"));
    }
    assert!(error("io.open('x')").contains("nil"));
}

#[test]
#[ignore = "needs a Minecraft jar"]
fn leaves_are_exported_so_they_do_not_decay() {
    assert!(state(&build("set(0, 0, 0, 'oak_leaves')"), [0, 0, 0]).contains("persistent=true"));
}

#[test]
#[ignore = "needs a Minecraft jar"]
fn rays_grazing_the_edge_of_the_grid_still_hit() {
    let b = build("fill(-20, 0, -20, 20, 0, 20, 'stone') set(0, 9, 0, 'stone')");
    let fluids = full_fluids(&b).unwrap();
    let textures = b.palette.assets.textures();
    let scene = Scene::new(&b, &fluids, &textures).unwrap();
    // Enter at the top of the grid (y 14) right where a brick boundary (z 24 of 45) is crossed.
    let clip = [[0.0, 45.0], [0.0, 14.0], [0.0, 45.0]];
    let mut missed = 0;
    for i in 0..20_000 {
        let nudge = (i - 10_000) as f32 * 1e-8;
        let (o, target) = ([20.5, 214.0, 149.0], [20.5, 14.0, 24.0 + nudge]);
        let d = crate::assets::norm(crate::assets::sub(target, o));
        let mut hit = false;
        scene.march(o, d, &clip, |_, _, _, _, _| {
            hit = true;
            false
        });
        missed += !hit as u32;
    }
    assert_eq!(missed, 0);
}

#[test]
#[ignore = "needs a Minecraft jar"]
fn skipping_empty_space_does_not_change_the_picture() {
    let b = build(
        "fill(-70, 30, -63, 69, 30, 62, 'stone') set(0, 0, 0, 'stone') set(0, 112, 0, 'stone') fill(5, 31, 5, 9, 50, 9, 'oak_leaves')",
    );
    let fluids = full_fluids(&b).unwrap();
    let textures = b.palette.assets.textures();
    let mut scene = Scene::new(&b, &fluids, &textures).unwrap();
    for view in [
        "yaw=0 pitch=50 zoom=1.6 at=0,32,0 size=480x300",
        "yaw=33 pitch=20 size=320x200",
        "yaw=200 pitch=-30 size=320x200",
    ] {
        let view = View::parse(view).unwrap();
        scene.index_bricks();
        let fast = scene.render(&view);
        scene.bricks.fill(true);
        let slow = scene.render(&view);
        let differing = fast
            .pixels()
            .zip(slow.pixels())
            .filter(|(a, b)| (0..3).any(|i| a[i].abs_diff(b[i]) > 4))
            .count();
        // A ray that passes exactly through a block edge may settle on either neighbour.
        assert!(differing <= 2, "{differing} pixels differ in {view:?}");
    }
}

#[test]
#[ignore = "needs a Minecraft jar"]
fn every_block_in_the_game_loads() {
    let assets = Assets::load(std::env::var_os("PANDABUILD_JAR").map(Into::into)).unwrap();
    let mut broken = vec![];
    for name in assets.block_names() {
        if let Err(e) = assets.parse(&name).and_then(|s| assets.info(&s)) {
            broken.push(format!("{name}: {e:#}"));
        }
    }
    assert!(broken.is_empty(), "{}", broken.join("\n"));
}

#[test]
#[ignore = "needs a Minecraft jar"]
fn dust_connects_to_what_it_powers() {
    let b = build(
        "fill(-2, 0, -2, 2, 0, 2, 'stone')
        set(0, 1, 0, 'redstone_wire') set(1, 1, 0, 'redstone_wire')
        set(0, 1, -1, 'repeater[facing=north]') set(0, 1, 1, 'repeater[facing=east]')",
    );
    let sides = ["east", "west", "north", "south"].map(|side| prop(&b, [0, 1, 0], side));
    assert_eq!(sides, ["side", "none", "side", "none"]);
}

#[test]
#[ignore = "needs a Minecraft jar"]
fn farm_data_turns_with_its_part_and_is_exported() {
    let b = build(
        "local p = part(function()
            set(2, 0, 0, 'chest') contents(2, 0, 0, { 'bone_meal 64', 'bucket' }) output(2, 0, 0, 'store')
            entity('cow', 1, 0, 0)
        end)
        p:paste(10, 0, 0, { turn = 1 })",
    );
    let (at, label) = &b.world.outputs[0];
    assert_eq!(label, "store");
    assert_eq!(b.palette.states[b.world.get(*at) as usize].name, "chest");
    let file = std::env::temp_dir().join(format!("pandabuild-{}.nbt", std::process::id()));
    export::structure(&b, &file).unwrap();
    let saved = nbt::read(&file).unwrap();
    std::fs::remove_file(&file).unwrap();
    let chest = saved["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| !b["nbt"].is_null())
        .unwrap();
    assert_eq!(chest["nbt"]["Items"][0]["id"], "minecraft:bone_meal");
    assert_eq!(chest["nbt"]["Items"][0]["count"], 64);
    assert_eq!(chest["nbt"]["Items"][1]["count"], 1);
    assert_eq!(saved["entities"][0]["nbt"]["id"], "minecraft:cow");
}

#[test]
#[ignore = "needs a Minecraft jar and a server"]
fn a_real_server_measures_hoppers_and_fortress_spawns() {
    let b = build(
        "local full = {} for i = 1, 27 do full[i] = 'cobblestone 64' end
        set(0, 2, 0, 'chest') contents(0, 2, 0, full)
        set(0, 1, 0, 'hopper') set(0, 0, 0, 'barrel') output(0, 0, 0, 'sink')
        set(5, 1, 0, 'torch')",
    );
    let env = |key| std::env::var(key).ok();
    let args = ServerArgs {
        server: env("PANDABUILD_SERVER").map(Into::into),
        java: env("PANDABUILD_JAVA").unwrap_or("java".into()),
        accept_eula: env("PANDABUILD_EULA").as_deref() == Some("true"),
    };
    let mut options = args.options(&b, None).unwrap();
    options.minutes = 4.0;
    options.settings = vec!["spigot:world-settings.default.ticks-per.hopper-transfer=16".into()];
    let report = bench::test(&b, &options).unwrap();
    assert!(report.contains("sink: cobblestone 4500/h over the second half"), "{report}");
    assert!(report.contains("torch x1: (5 1 0)"), "{report}");

    let b = build(
        "biome('nether_wastes', 'fortress') player(0, 30, 0)
        fill(-9, 0, -9, 9, 0, 9, 'nether_bricks') fill(-9, 1, -9, 9, 3, 9, 'stone') fill(-8, 1, -8, 8, 3, 8, 'air')
        every(20, 'execute as @e[type=wither_skeleton] run damage @s 99 minecraft:player_attack by @p')",
    );
    options.settings = vec![];
    let report = bench::test(&b, &options).unwrap();
    assert!(report.contains("coal"), "{report}");
    assert!(report.contains("Blaze"), "{report}");
    assert!(report.contains("Experience: "), "{report}");

    options.settings = vec!["spigot:world-settings.default.ticks-per.hopper-speed=16".into()];
    let error = format!("{:#}", bench::test(&b, &options).err().unwrap());
    assert!(error.contains("hopper-transfer"), "{error}");
}

#[test]
#[ignore = "needs a Minecraft jar"]
fn an_exported_schematic_loads_back_the_same() {
    let farm = "fill(-1, 0, -1, 1, 0, 1, 'stone') set(0, 1, 0, 'barrel[facing=up]')
        contents(0, 1, 0, { 'bone_meal 64' }) entity('cow', 1, 1, 0)";
    let folder = std::env::temp_dir().join(format!("pandabuild-import-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    export::export(&build(farm), &folder.join("farm.schem")).unwrap();
    let script = folder.join("load.luau");
    std::fs::write(&script, "schematic('farm.schem'):paste(5, 0, 5)").unwrap();
    let assets = Rc::new(Assets::load(std::env::var_os("PANDABUILD_JAR").map(Into::into)).unwrap());
    let b = script::run_file(assets, &script).unwrap();
    std::fs::remove_dir_all(&folder).unwrap();
    assert_eq!(state(&b, [6, 1, 6]), "minecraft:barrel[facing=up,open=false]");
    assert_eq!(b.world.cells().len(), 10);
    assert!(b.world.data.contains_key(&[6, 1, 6]));
    assert_eq!(b.world.entities[0].at, [7.0, 1.0, 6.0]);
}

#[test]
#[ignore = "needs a Minecraft jar"]
fn facts_match_known_odds() {
    let jar = Assets::load(std::env::var_os("PANDABUILD_JAR").map(Into::into)).unwrap().jar;
    let facts = facts::Data::load(&jar).unwrap();
    let find = |name| facts.find(name).unwrap();
    assert!(find("wither_skeleton").contains("wither_skeleton_skull 0.025 (Looting III: 0.055), only when a player"));
    assert!(find("wither_skeleton").contains("coal 0.333 (Looting III: 1.833)"));
    assert!(find("slime").contains("slime_ball 1 (Looting III: 2.5)"));
    assert!(find("magma_cube").contains("magma_cream 0.25 (Looting III: 1.75)"));
    assert!(find("nether_wart").contains("nether_wart 3 (Fortune III: 4.5), when age=3"));
    assert!(find("sea_pickle").contains("sea_pickle 4, when pickles=4"));
    assert!(find("wheat").contains("wheat_seeds 2.714 (Fortune III: 4.429), when age=7"));
    assert!(find("diamond_ore").contains("diamond 1 (Fortune III: 2.2)"));
    assert!(find("fortress").contains("blaze 35.7%, groups of 2-3"));
    assert!(find("bone_meal").contains("1 bone -> 3 bone_meal"));
    let error = facts.find("wither_skelton").unwrap_err().to_string();
    assert!(error.contains("wither_skeleton"), "{error}");
}

#[test]
#[ignore = "needs a Minecraft jar"]
fn every_loot_table_can_be_read() {
    let jar = Assets::load(std::env::var_os("PANDABUILD_JAR").map(Into::into)).unwrap().jar;
    // Server jars hold the same data, which makes it easy to check a version whose client isn't installed.
    let jar = std::env::var_os("PANDABUILD_DATA_JAR").map_or(jar, Into::into);
    facts::Data::load(&jar).unwrap().check().unwrap();
}
