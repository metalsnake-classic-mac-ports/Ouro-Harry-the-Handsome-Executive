//! The world converter (`harry_original::world`): Episode 1 converted
//! gives the data pack's world exactly, and every custom world of the fan
//! archive converts (unpacked into the gitignored `re/work/worlds` with
//! `unar -k visible -forks visible`; NOTES.md "Custom worlds").

mod common;

use common::{installed, root, work};
use harry_original::resfork::Resources;
use harry_data::pack;
use harry_original::world;

fn base() -> harry_data::GameData {
    harry_data::pack::read(&std::fs::read(root().join("data/ouro-harry-data.zip")).unwrap()).unwrap()
}

#[test]
fn episode_1_converts_to_the_packs_world() {
    let Some(ep) = installed("Episode 1.bin") else { return };
    let data = base();
    let (mut w, problems) = world::convert(&ep, &data).unwrap();
    assert_eq!(problems, Vec::<String>::new());
    // the pack keeps a level's decoded fields only
    for l in &mut w.levels {
        l.rest = Vec::new();
    }
    let packed = data.world_part();
    assert_eq!(w.info, packed.info);
    assert_eq!(w.levels, packed.levels);
    assert_eq!(w.tile_sets.keys().collect::<Vec<_>>(), packed.tile_sets.keys().collect::<Vec<_>>());
    for (k, t) in &w.tile_sets {
        assert!(*t == packed.tile_sets[k], "tile set {k:?}");
    }
    assert!(w.pictures == packed.pictures);
    assert_eq!(w.texts, packed.texts);
    assert!(w.sounds == packed.sounds);
}

/// The world files under `re/work/worlds`, by their path there.
fn world_files() -> Vec<(String, Vec<u8>)> {
    fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out);
            } else {
                out.push(p);
            }
        }
    }
    let dir = work("worlds");
    let mut paths = Vec::new();
    walk(&dir, &mut paths);
    paths.sort();
    paths
        .into_iter()
        .filter_map(|p| {
            let bytes = std::fs::read(&p).ok()?;
            // AppleDouble with Finder info type `Hwld`
            let is_world = bytes.starts_with(&[0, 5, 0x16, 7]) && bytes.windows(8).take(200).any(|w| w == b"HwldHary");
            is_world.then(|| (p.strip_prefix(&dir).unwrap().display().to_string(), bytes))
        })
        .collect()
}

#[test]
fn custom_worlds_convert() {
    let worlds = world_files();
    if worlds.is_empty() {
        eprintln!("skipped: no worlds in re/work/worlds");
        return;
    }
    let data = base();
    let mut failed = Vec::new();
    for (name, bytes) in &worlds {
        let fork = world::resource_fork(bytes).unwrap();
        let res = Resources::parse(&fork).unwrap();
        match world::convert(&res, &data) {
            Ok((w, problems)) => {
                eprintln!("{name}: {} levels, {} tile sets, {} pictures, {} sounds", w.levels.len(), w.tile_sets.len(), w.pictures.len(), w.sounds.len());
                for p in problems {
                    eprintln!("    {p}");
                }
            }
            Err(e) => failed.push(format!("{name}: {e}")),
        }
    }
    eprintln!("{} worlds", worlds.len());
    assert!(failed.is_empty(), "{failed:#?}");
}

/// A damaged world converts without a panic (an error or problems): every
/// kind of resource it has cut short at several lengths, one at a time
/// (the player adds whatever file they have).
#[test]
fn a_damaged_world_converts_safely() {
    let worlds = world_files();
    // a world with tunes, sounds and pictures of its own
    let Some((name, bytes)) = worlds.iter().find(|(n, _)| n.contains("SwivelWorld")).or(worlds.first()) else {
        eprintln!("skipped: no worlds in re/work/worlds");
        return;
    };
    let data = base();
    let fork = world::resource_fork(bytes).unwrap();
    let res = Resources::parse(&fork).unwrap();
    let mut kinds: Vec<[u8; 4]> = res.map.keys().map(|k| k.0).collect();
    kinds.dedup();
    let mut cuts = 0;
    for kind in kinds {
        // the first and the largest resource of the kind
        let mut keys: Vec<_> = res.map.iter().filter(|(k, _)| k.0 == kind).map(|(k, r)| (*k, r.data.len())).collect();
        keys.sort_by_key(|&(_, len)| std::cmp::Reverse(len));
        keys.truncate(1);
        keys.extend(res.map.keys().find(|k| k.0 == kind).map(|k| (*k, 0)));
        for (key, _) in keys {
            let len = res.map[&key].data.len();
            for cut in [0, 1, 2, len / 3, len / 2, len.saturating_sub(1)] {
                let mut damaged = Resources::parse(&fork).unwrap();
                damaged.map.get_mut(&key).unwrap().data.truncate(cut);
                let result = std::panic::catch_unwind(|| world::convert(&damaged, &data).map(|(_, p)| p.len()));
                assert!(result.is_ok(), "{name}: {} {} cut to {cut} of {len} bytes: panicked", String::from_utf8_lossy(&key.0), key.1);
                cuts += 1;
            }
        }
    }
    eprintln!("{name}: {cuts} damaged copies converted");
}


/// A 1-bit picture of `w` × `h`, all of it black (`BitsRect`, unpacked).
fn black_picture(w: i16, h: i16) -> Vec<u8> {
    let words = |v: &[i16]| v.iter().flat_map(|x| x.to_be_bytes()).collect::<Vec<u8>>();
    let row_bytes = (w as usize).div_ceil(16) * 2;
    let mut p = vec![0, 0];
    p.extend(words(&[0, 0, h, w]));
    p.extend([0x00, 0x11, 0x02, 0xff, 0x0c, 0x00]);
    p.extend([0; 24]);
    p.extend([0x00, 0x90]);
    p.extend((row_bytes as u16).to_be_bytes());
    p.extend(words(&[0, 0, h, w, 0, 0, h, w, 0, 0, h, w, 0]));
    p.extend(std::iter::repeat_n(0xff, row_bytes * h as usize));
    p.extend([0x00, 0xff]);
    p
}

/// A made-up world of three levels counted, two there: level 1 names no
/// sets (the defaults of Harry Graphics, even though the world has its own
/// 181), level 2 the world's `level_2_fg` and 300. The world holds black
/// pictures 181, 301 (foreground) and 300 (background) and text 1 "abc".
fn made_up_world(data: &harry_data::GameData, level_2_fg: i16) -> (harry_data::World, world::Problems) {
    let mut one = data.levels[0].clone();
    (one.fg_set, one.bg_set, one.info) = (0, 0, [0; 16]);
    let mut two = data.levels[1].clone();
    (two.fg_set, two.bg_set, two.info) = (level_2_fg, 300, [0; 16]);
    let (one, two) = (harry_original::hlvl::write(&one), harry_original::hlvl::write(&two));
    let mut hwld = vec![0u8; 0x3c9 + 2 * 256];
    hwld[0x1c6..0x1c8].copy_from_slice(&3i16.to_be_bytes());
    hwld[0x3c9 + 256..0x3c9 + 256 + 4].copy_from_slice(b"\x03abc");
    let (fg, bg) = (black_picture(256, 256), black_picture(256, 384));
    let fork = harry_original::resfork::fork(&[
        (*b"Hwld", 0, &hwld),
        (*b"Hlvl", 1, &one),
        (*b"Hlvl", 2, &two),
        (*b"PICT", 181, &fg),
        (*b"PICT", 301, &fg),
        (*b"PICT", 300, &bg),
    ]);
    world::convert(&Resources::parse(&fork).unwrap(), data).unwrap()
}

#[test]
fn a_made_up_world() {
    let data = base();
    let (w, problems) = made_up_world(&data, 301);
    assert_eq!(problems, ["the world counts 3 levels but has no level 3"]);
    assert_eq!(w.levels.len(), 2);
    assert!(w.tile_sets[&(181, 180)] == data.tile_sets[&(181, 180)], "level 1: the base's default set");
    let own = &w.tile_sets[&(301, 300)];
    assert!(own.foreground.pixels.iter().all(|&p| p == Some(255)), "level 2: the world's black 301");
    assert!(own.background.pixels.iter().all(|&p| p == Some(255)));
    assert_eq!(w.texts.clone().into_iter().collect::<Vec<_>>(), [(1, b"abc".to_vec())]);
}

/// The pack keeps one picture per tile id: a world taking 181 from Harry
/// Graphics in one level and from itself in another is told.
#[test]
fn a_tile_picture_from_both_places() {
    let data = base();
    let (_, problems) = made_up_world(&data, 181);
    assert_eq!(problems.len(), 2, "{problems:?}");
    assert!(problems[1].starts_with("level 2: tile picture 181 is the world's in one level and Harry Graphics' in another"), "{problems:?}");
}

/// The catalogue of the data pack, as `ouro-pack` checks packs against it.
fn catalogue() -> ouro_pack::Catalogue {
    pack::catalogue(&std::fs::read(root().join("data/ouro-harry-data.zip")).unwrap(), env!("CARGO_PKG_VERSION")).unwrap()
}

/// A world written as a world pack and read back: the same world; the pack
/// holds only the world's own tile pictures and passes `ouro-pack`'s checks.
fn round_trip(w: &harry_data::World, name: &str, data: &harry_data::GameData, catalogue: &ouro_pack::Catalogue) -> Result<Vec<String>, String> {
    let manifest = pack::WorldManifest::converted(name, env!("CARGO_PKG_VERSION"));
    let zip = pack::write_world(w, data, &manifest, &[0; 640 * 480 * 3]).map_err(|e| e.to_string())?;
    let mut back = pack::read_world(&zip, data).map_err(|e| e.to_string())?;
    // the pack keeps a level's decoded fields only
    let mut want = w.clone();
    for l in want.levels.iter_mut().chain(back.levels.iter_mut()) {
        l.rest = Vec::new();
    }
    if back != want {
        let parts = [
            ("info", back.info == want.info),
            ("levels", back.levels == want.levels),
            ("tile sets", back.tile_sets == want.tile_sets),
            ("pictures", back.pictures == want.pictures),
            ("texts", back.texts == want.texts),
            ("sounds", back.sounds == want.sounds),
        ];
        let differ: Vec<&str> = parts.iter().filter(|(_, same)| !same).map(|(what, _)| *what).collect();
        for (k, (a, b)) in want.levels.iter().zip(&back.levels).enumerate() {
            if a != b {
                eprintln!("{name}: level {}: {a:?}\n  / {b:?}", k + 1);
            }
        }
        if back.texts != want.texts {
            for (n, t) in &want.texts {
                if back.texts.get(n) != Some(t) {
                    eprintln!("{name}: text {n}: {:?} / {:?}", String::from_utf8_lossy(t), back.texts.get(n).map(|b| String::from_utf8_lossy(b).into_owned()));
                }
            }
        }
        return Err(format!("read back, it is not the same world: {differ:?}"));
    }
    let report = ouro_pack::check(&zip, catalogue);
    let parsed = report.manifest.as_ref().map(|m| (m.id.clone(), m.name.clone(), m.kind));
    if report.ok() && parsed != Some((manifest.id.clone(), manifest.name.clone(), ouro_pack::Kind::Levels)) {
        return Err(format!("the manifest reads back as {parsed:?}"));
    }
    let names: Vec<String> = zip::ZipArchive::new(std::io::Cursor::new(&zip)).unwrap().file_names().filter_map(|n| n.ok().map(|n| n.into_owned())).collect();
    let mut out = report.problems;
    out.extend(names.into_iter().filter(|n| n.starts_with("tiles/")).map(|n| format!("file {n}")));
    Ok(out)
}

#[test]
fn a_made_up_world_packs() {
    let data = base();
    let (w, _) = made_up_world(&data, 301);
    let out = round_trip(&w, "Made Up: \"Ä\" World", &data, &catalogue()).unwrap();
    // the base's 181 / 180 stay out; the problems are none
    assert_eq!(out, ["file tiles/fg_301.png", "file tiles/bg_300.png"]);
}

#[test]
fn custom_worlds_pack() {
    let worlds = world_files();
    if worlds.is_empty() {
        eprintln!("skipped: no worlds in re/work/worlds");
        return;
    }
    let (data, catalogue) = (base(), catalogue());
    let mut failed = Vec::new();
    for (name, bytes) in &worlds {
        let res = Resources::parse(&world::resource_fork(bytes).unwrap()).unwrap();
        let (w, _) = world::convert(&res, &data).unwrap();
        let stem = std::path::Path::new(name).file_stem().unwrap().to_string_lossy().into_owned();
        match round_trip(&w, &stem, &data, &catalogue) {
            Ok(out) => {
                let problems: Vec<&String> = out.iter().filter(|o| !o.starts_with("file ")).collect();
                if !problems.is_empty() {
                    failed.push(format!("{name}: {problems:?}"));
                }
            }
            Err(e) => failed.push(format!("{name}: {e}")),
        }
    }
    assert!(failed.is_empty(), "{failed:#?}");
}
