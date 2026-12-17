//! Graphics mods (`harry_original::graphics`, `pack::write_mod`,
//! `pack::read_with_mods`): the original's `Harry Graphics` converted
//! changes nothing, InvertedHARRY's (unpacked into the gitignored
//! `re/work/x/inverted`) its two default tile sets, and a damaged file
//! converts without a fault.

mod common;

use common::{installed, root, work};
use harry_data::pack;
use harry_original::graphics;
use harry_original::resfork::Resources;

fn base_bytes() -> Vec<u8> {
    std::fs::read(root().join("data/ouro-harry-data.zip")).unwrap()
}

fn inverted() -> Option<Resources> {
    let bytes = std::fs::read(work("x/inverted/Inverted Harry ƒ/Harry Graphics.rsrc")).ok()?;
    Resources::parse(&harry_original::world::resource_fork(&bytes)?).ok()
}

fn catalogue() -> ouro_pack::Catalogue {
    pack::catalogue(&base_bytes(), env!("CARGO_PKG_VERSION")).unwrap()
}

/// The original's graphics file as a mod: every picture the same as the
/// data pack's (the converter reads it as the extract tool does).
#[test]
fn the_original_graphics_change_nothing() {
    let Some(gfx) = installed("Harry Graphics.bin") else { return };
    let base = pack::read(&base_bytes()).unwrap();
    let (g, problems) = graphics::convert(&gfx, &base).unwrap();
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!((g.faces.len(), g.foreground.len(), g.background.len(), g.pictures.len(), g.icons.len()), (base.faces.len(), 1, 1, 1, 4));
    let files: Vec<String> = pack::mod_files(&g, &base).into_iter().map(|f| f.0).collect();
    assert!(files.is_empty(), "{files:?}");
}

/// InvertedHARRY's graphics: its two default tile sets (direct colour,
/// the background 352 rows high, filled up to 384), a mod that passes the
/// checks and, laid over the data pack, changes those two and nothing
/// else.
#[test]
fn inverted_harry_is_a_mod_of_two_tile_sets() {
    let Some(gfx) = inverted() else {
        eprintln!("skipped: no InvertedHARRY in re/work/x/inverted");
        return;
    };
    let base = pack::read(&base_bytes()).unwrap();
    let (g, problems) = graphics::convert(&gfx, &base).unwrap();
    assert_eq!(problems, ["background tiles 180: 256 × 352, not 256 × 384"]);
    let files: Vec<String> = pack::mod_files(&g, &base).into_iter().map(|f| f.0).collect();
    assert_eq!(files, ["tiles/fg_181.png", "tiles/bg_180.png"]);
    let manifest = pack::Manifest::converted_mod("Inverted Harry", env!("CARGO_PKG_VERSION"));
    let zip = pack::write_mod(&g, &base, &manifest, &[0; 640 * 480 * 3]).unwrap();
    let report = ouro_pack::check(&zip, &catalogue());
    assert!(report.problems.is_empty(), "{:?}", report.problems);
    let modded = pack::read_with_mods(&base_bytes(), std::slice::from_ref(&zip)).unwrap();
    let set = &modded.tile_sets[&(181, 180)];
    assert_eq!((&set.foreground, &set.background), (&g.foreground[&181], &g.background[&180]));
    assert_ne!(set.foreground, base.tile_sets[&(181, 180)].foreground);
    // everything else as the data pack's
    let mut back = modded.clone();
    back.tile_sets.insert((181, 180), base.tile_sets[&(181, 180)].clone());
    let same = |a: &harry_data::GameData, b: &harry_data::GameData| pack::write(a).unwrap() == pack::write(b).unwrap();
    assert!(same(&back, &base), "a mod of two tile sets changed more");
    // a later mod wins: the original's tile sets over it bring them back
    let original = pack::write_mod(&g, &modded, &manifest, &[0; 640 * 480 * 3]);
    assert!(original.is_err(), "the same pictures again change nothing");
    // without the mod: the data pack
    assert!(same(&pack::read_with_mods(&base_bytes(), &[]).unwrap(), &base));
}

/// A damaged graphics file converts without a panic: each kind of
/// resource cut short, one at a time.
#[test]
fn a_damaged_graphics_file_converts_safely() {
    let Some(gfx) = inverted().or_else(|| installed("Harry Graphics.bin")) else { return };
    let base = pack::read(&base_bytes()).unwrap();
    let mut kinds: Vec<([u8; 4], i16)> = Vec::new();
    for k in gfx.map.keys() {
        if !kinds.iter().any(|(t, _)| *t == k.0) {
            kinds.push(*k);
        }
    }
    // the icons and tile sets the data pack takes, too
    kinds.extend([(*b"cicn", 200), (*b"PICT", 180), (*b"PICT", 181), (*b"HrSp", 1101)]);
    for key in kinds {
        let len = gfx.map[&key].data.len();
        for cut in [0, 1, 7, 16, 60, 90, len / 2, len.saturating_sub(1)] {
            let mut damaged = Resources { map: Default::default() };
            for (k, r) in &gfx.map {
                let mut data = r.data.clone();
                if *k == key {
                    data.truncate(cut);
                }
                damaged.map.insert(*k, harry_original::resfork::Resource { name: r.name.clone(), data });
            }
            let result = std::panic::catch_unwind(|| graphics::convert(&damaged, &base).map(|(_, p)| p.len()));
            assert!(result.is_ok(), "{} {} cut to {cut} of {len}: panicked", String::from_utf8_lossy(&key.0), key.1);
        }
    }
}
