//! The world converter (`harry_original::world`): Episode 1 converted
//! gives the data pack's world exactly, and every custom world of the fan
//! archive converts (unpacked into the gitignored `re/work/worlds` with
//! `unar -k visible -forks visible`; NOTES.md "Custom worlds").

mod common;

use common::{installed, root, work};
use harry_original::resfork::Resources;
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

#[test]
fn a_made_up_world() {
    let data = base();
    // level 1 names no sets (the defaults of Harry Graphics, even though
    // the world has its own 181), level 2 the world's 181 and 300
    let mut one = data.levels[0].clone();
    (one.fg_set, one.bg_set, one.info) = (0, 0, [0; 16]);
    let mut two = data.levels[1].clone();
    (two.fg_set, two.bg_set, two.info) = (181, 300, [0; 16]);
    let (one, two) = (harry_original::hlvl::write(&one), harry_original::hlvl::write(&two));
    let mut hwld = vec![0u8; 0x3c9 + 2 * 256];
    hwld[0x1c6..0x1c8].copy_from_slice(&3i16.to_be_bytes());
    hwld[0x3c9 + 256..0x3c9 + 256 + 4].copy_from_slice(b"\x03abc");
    let (fg, bg) = (black_picture(256, 256), black_picture(256, 384));
    let fork = harry_original::resfork::fork(&[(*b"Hwld", 0, &hwld), (*b"Hlvl", 1, &one), (*b"Hlvl", 2, &two), (*b"PICT", 181, &fg), (*b"PICT", 300, &bg)]);
    let res = Resources::parse(&fork).unwrap();
    let (w, problems) = world::convert(&res, &data).unwrap();
    assert_eq!(problems, ["the world counts 3 levels but has no level 3"]);
    assert_eq!(w.levels.len(), 2);
    assert!(w.tile_sets[&(181, 180)] == data.tile_sets[&(181, 180)], "level 1: the base's default set");
    let own = &w.tile_sets[&(181, 300)];
    assert!(own.foreground.pixels.iter().all(|&p| p == Some(255)), "level 2: the world's black 181");
    assert!(own.background.pixels.iter().all(|&p| p == Some(255)));
    assert_eq!(w.texts.into_iter().collect::<Vec<_>>(), [(1, b"abc".to_vec())]);
}
