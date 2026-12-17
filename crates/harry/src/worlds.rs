//! The worlds the game plays: Episode 1 (the data pack's) and the custom
//! worlds added (the original's `Hwld` files of the fan archive, decided
//! 2026-11-19 / 2026-12-16), chosen on the main menu's WORLDS page.
//!
//! A world is kept as a world pack (`harry_data::pack::write_world`, an
//! Ouro pack of kind `levels`) in the preference folder's `packs/`, as
//! `<id>-<version>.zip`. Adding a file: an Ouro world pack is checked
//! against the game's catalogue and copied; a world file of the original
//! (its resource fork as the Mac keeps it, AppleDouble or MacBinary) is
//! converted first (`harry_original::world`), with the start of its first
//! level as the pack's preview. Each world keeps its records, Continue and
//! saved game in its own folder (`worlds/<id>/`; Episode 1's stay at the
//! top of the preference folder, where they were before).

use std::path::{Path, PathBuf};

use harry_core::game::Assets;
use harry_data::GameData;
use harry_data::pack;
use harry_original::resfork::Resources;

use crate::render::Canvas;

/// A world added: its pack and what its manifest says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Installed {
    pub file: PathBuf,
    pub id: String,
    pub name: String,
    pub version: ouro_pack::semver::Version,
    /// Its levels (`levels/NN.txt` in the pack).
    pub levels: usize,
}

/// Where the worlds' packs are kept.
pub fn packs_dir(pref: &Path) -> PathBuf {
    pref.join("packs")
}

/// The folder of a world's records, Continue and saved game: Episode 1's
/// (`None`) the preference folder itself.
pub fn world_dir(pref: &Path, id: Option<&str>) -> PathBuf {
    match id {
        None => pref.to_path_buf(),
        Some(id) => pref.join("worlds").join(id),
    }
}

/// The manifest of a world pack for this game, from its file (only the
/// zip's directory and the manifest are read).
fn manifest_of(path: &Path) -> Option<ouro_pack::Manifest> {
    let m = ouro_pack::read_manifest(std::fs::File::open(path).ok()?).ok()?;
    (m.game == "harry" && m.kind == ouro_pack::Kind::Levels).then_some(m)
}

/// How many levels a world pack has (from the zip's directory).
fn level_count(path: &Path) -> usize {
    let Ok(zip) = std::fs::File::open(path).map_err(|_| ()).and_then(|f| zip::ZipArchive::new(f).map_err(|_| ())) else { return 0 };
    zip.file_names().flatten().filter(|n| n.strip_prefix("levels/").is_some_and(|n| n.ends_with(".txt") && !n.contains('/'))).count()
}

/// A world pack's first level as written (`levels/01.txt`).
fn first_level_of(w: &Installed) -> Option<String> {
    use std::io::Read;
    let mut zip = zip::ZipArchive::new(std::fs::File::open(&w.file).ok()?).ok()?;
    let mut text = String::new();
    zip.by_name("levels/01.txt").ok()?.read_to_string(&mut text).ok()?;
    Some(text)
}

/// The worlds in `dir`, by name.
pub fn installed(dir: &Path) -> Vec<Installed> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut v: Vec<Installed> = entries
        .flatten()
        .filter_map(|e| {
            let m = manifest_of(&e.path())?;
            Some(Installed { file: e.path(), id: m.id, name: m.name, version: m.version, levels: level_count(&e.path()) })
        })
        .collect();
    v.sort_by_key(|w| (w.name.to_lowercase(), w.id.clone()));
    v
}

/// The game's data with world `w` in place of Episode 1.
pub fn load(w: &Installed, base: &GameData) -> Result<GameData, String> {
    let bytes = std::fs::read(&w.file).map_err(|e| format!("{}: {e}", w.file.display()))?;
    let world = pack::read_world(&bytes, base).map_err(|e| e.to_string())?;
    Ok(base.clone().with_world(world))
}

/// A world pack's preview (`preview.png`).
pub fn preview(w: &Installed) -> Option<Canvas> {
    use std::io::Read;
    let mut zip = zip::ZipArchive::new(std::fs::File::open(&w.file).ok()?).ok()?;
    let mut png = Vec::new();
    zip.by_name("preview.png").ok()?.read_to_end(&mut png).ok()?;
    crate::theme::from_png(&png)
}

/// The resource fork of a file as the Mac keeps it: on macOS the file's
/// own fork (`..namedfork/rsrc`), else the file read as AppleDouble,
/// MacBinary or a bare fork (`harry_original::world::resource_fork`).
fn resource_fork(path: &Path, bytes: &[u8]) -> Option<Vec<u8>> {
    if cfg!(target_os = "macos")
        && let Ok(fork) = std::fs::read(path.join("..namedfork/rsrc"))
        && !fork.is_empty()
    {
        return Some(fork);
    }
    harry_original::world::resource_fork(bytes)
}

/// Whether a file is a world file of the original: a resource fork with a
/// world (`Hwld` 0).
fn is_world_file(path: &Path, bytes: &[u8]) -> bool {
    resource_fork(path, bytes).and_then(|f| Resources::parse(&f).ok()).is_some_and(|r| r.get(b"Hwld", 0).is_ok())
}

/// What a file is, for the file chooser: a world pack or a world file of
/// the original; `None`: not one. Files over 16 MB are not read (no world
/// is near that).
pub fn note(path: &Path) -> Option<String> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    if let Some(m) = manifest_of(path) {
        return Some(format!("World pack: {}", m.name));
    }
    let fork = cfg!(target_os = "macos").then(|| std::fs::metadata(path.join("..namedfork/rsrc")).map_or(0, |m| m.len())).unwrap_or(0);
    if meta.len().max(fork) > 16 << 20 {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    is_world_file(path, &bytes).then(|| "Harry world".to_string())
}

/// The start of a world's first level as `write_world` takes it (RGB, 640 ×
/// 480).
fn start_view(data: &GameData, assets: &Assets) -> Vec<u8> {
    let game = crate::app::start_game(data, assets, 0, crate::carry::new_game_at(&data.levels, 0), 1);
    let mut rgb = vec![0; 640 * 480 * 3];
    crate::render::draw(data, &game).to_rgb24(&harry_data::clut8(), &mut rgb);
    rgb
}

/// Add the file at `path` to the worlds in `dir`: a world pack checked, a
/// world file of the original converted. Err: why not.
pub fn add(path: &Path, base: &GameData, assets: &Assets, dir: &Path) -> Result<Installed, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    if pack::is_pack(&bytes) {
        return install(&bytes, dir);
    }
    let fork = resource_fork(path, &bytes).ok_or("not a world: no resource fork")?;
    let res = Resources::parse(&fork).map_err(|e| format!("not a world: {e}"))?;
    let (world, problems) = harry_original::world::convert(&res, base)?;
    for p in &problems {
        eprintln!("{}: {p}", path.display());
    }
    // the same world added before: nothing new
    // (only a world with as many levels and the same first one is read
    // whole: adding stays quick with many worlds)
    let first_level = world.levels.first().map(harry_data::level::write);
    for w in installed(dir).into_iter().filter(|w| w.levels == world.levels.len() && first_level_of(w) == first_level) {
        let same = std::fs::read(&w.file).ok().and_then(|b| pack::read_world(&b, base).ok()).is_some_and(|old| same_world(&old, &world));
        if same {
            return Err(format!("{} is here already", w.name));
        }
    }
    let name = path.file_stem().map_or("World".to_string(), |s| s.to_string_lossy().into_owned());
    let mut manifest = pack::WorldManifest::converted(&name, env!("CARGO_PKG_VERSION"));
    // another world of the same name: a number after it
    let taken: Vec<String> = installed(dir).into_iter().map(|w| w.id).collect();
    if taken.contains(&manifest.id) {
        let k = (2..).find(|k| !taken.contains(&format!("{}-{k}", manifest.id))).unwrap_or(2);
        manifest.id = format!("{}-{k}", manifest.id);
        manifest.name = format!("{} ({k})", manifest.name);
    }
    let preview = start_view(&base.clone().with_world(world.clone()), assets);
    let zip = pack::write_world(&world, base, &manifest, &preview).map_err(|e| e.to_string())?;
    install(&zip, dir)
}

/// Two worlds the same as a pack keeps them (a level's undecoded rest
/// aside).
fn same_world(a: &harry_data::World, b: &harry_data::World) -> bool {
    let strip = |w: &harry_data::World| {
        let mut w = w.clone();
        for l in &mut w.levels {
            l.rest = Vec::new();
        }
        w
    };
    strip(a) == strip(b)
}

/// Check a world pack and copy it into `dir` (an older version of it
/// goes).
fn install(bytes: &[u8], dir: &Path) -> Result<Installed, String> {
    let m = ouro_pack::read_manifest(std::io::Cursor::new(bytes)).map_err(|problems| problems.join("; "))?;
    if m.game != "harry" {
        return Err(format!("a pack for {}, not for Harry", m.game));
    }
    if m.kind != ouro_pack::Kind::Levels {
        return Err("a mod, not a world (mods cannot be added yet)".to_string());
    }
    let catalogue = pack::catalogue(crate::BUNDLED, env!("CARGO_PKG_VERSION")).map_err(|e| e.to_string())?;
    let report = ouro_pack::check(bytes, &catalogue);
    if let Some(first) = report.problems.first() {
        for p in &report.problems {
            eprintln!("{}: {p}", m.name);
        }
        return Err(first.clone());
    }
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    for old in installed(dir).into_iter().filter(|w| w.id == m.id) {
        let _ = std::fs::remove_file(&old.file);
    }
    let file = dir.join(format!("{}-{}.zip", m.id, m.version));
    std::fs::write(&file, bytes).map_err(|e| e.to_string())?;
    let levels = level_count(&file);
    Ok(Installed { file, id: m.id, name: m.name, version: m.version, levels })
}

#[cfg(test)]
mod tests {
    use super::*;
    use harry_core::game::{Balloon, FrameEnd};
    use harry_core::keys::KeyMap;

    /// The world files of the fan archive (unpacked into the gitignored
    /// `re/work/worlds`, NOTES.md "Custom worlds"), as the file chooser
    /// finds them.
    fn world_files() -> Vec<PathBuf> {
        fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
            let Ok(entries) = std::fs::read_dir(dir) else { return };
            for e in entries.flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(&p, out);
                } else if note(&p).as_deref() == Some("Harry world") {
                    out.push(p);
                }
            }
        }
        let mut out = Vec::new();
        walk(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../re/work/worlds"), &mut out);
        out.sort();
        out
    }

    /// Every world of the fan archive is added as a player adds it, loads,
    /// and plays: each level starts, draws and runs 30 frames; the first
    /// level runs 600 frames with Harry turning, scooting and kicking; the
    /// port makes every object they place. A debug build runs
    /// 5 and 60 frames (the full run takes 6 minutes there, 25 s with
    /// `--release`).
    #[test]
    fn the_fan_archives_worlds_play() {
        let files = world_files();
        if files.is_empty() {
            eprintln!("skipped: no worlds in re/work/worlds");
            return;
        }
        let base = pack::read(crate::BUNDLED).unwrap();
        let loaded = crate::Loaded::new(&base).unwrap();
        let face_bounds = |f: i16| base.faces.get(&f).map_or([0; 4], |x| x.bounds);
        let assets = loaded.assets(&face_bounds);
        let dir = std::env::temp_dir().join(format!("harry-fan-worlds-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut problems = Vec::new();
        let mut same = 0;
        let started = std::time::Instant::now();
        for f in &files {
            match add(f, &base, &assets, &dir) {
                Ok(_) => {}
                Err(e) if e.ends_with("is here already") => same += 1,
                Err(e) => problems.push(format!("{}: not added: {e}", f.display())),
            }
        }
        let added_in = started.elapsed();
        let worlds = installed(&dir);
        eprintln!("{} world files, {} worlds added, {same} the same as another", files.len(), worlds.len());
        if std::env::var_os("HARRY_WORLD_LIST").is_some() {
            for f in &files {
                eprintln!("file {}", f.display());
            }
        }
        let (mut levels, mut frames) = (0, 0);
        let mut missing_objects: std::collections::BTreeMap<i16, Vec<String>> = Default::default();
        for w in &worlds {
            let data = match load(w, &base) {
                Ok(d) => d,
                Err(e) => {
                    problems.push(format!("{}: not loaded: {e}", w.name));
                    continue;
                }
            };
            for level in 0..data.levels.len() {
                let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let mut game = crate::new_game(&data, level, crate::carry::new_game_at(&data.levels, level), 7);
                    let (h, v) = game.level.start;
                    let missing = game.start(h - 32, v - 32, game.level.start_dir, &assets);
                    let _ = crate::render::draw(&data, &game);
                    let b = game.prefs.bindings;
                    let keys = [b.left, b.scoot, b.kick, b.right, b.inch, b.scoot];
                    let full = !cfg!(debug_assertions);
                    let count = match (level, full) {
                        (0, true) => 600,
                        (0, false) => 60,
                        (_, true) => 30,
                        (_, false) => 5,
                    };
                    let mut no_balloon = |_: &Balloon| false;
                    let mut save = || true;
                    let mut ran = 0;
                    for f in 0..count {
                        let mut held = KeyMap::default();
                        if level == 0 {
                            held.press(keys[f / 20 % keys.len()]);
                        }
                        ran += 1;
                        if game.frame(&held, &assets, &mut no_balloon, &mut save) == FrameEnd::LevelDone {
                            break;
                        }
                    }
                    let _ = crate::render::draw(&data, &game);
                    (missing, ran)
                }));
                levels += 1;
                match run {
                    Ok((missing, ran)) => {
                        frames += ran;
                        for id in missing {
                            let at = format!("{} {}", w.name, level + 1);
                            let list = missing_objects.entry(id).or_default();
                            if !list.contains(&at) {
                                list.push(at);
                            }
                        }
                    }
                    Err(e) => {
                        let why = e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()));
                        problems.push(format!("{} level {}: panicked: {}", w.name, level + 1, why.unwrap_or_default()));
                    }
                }
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
        eprintln!("{levels} levels, {frames} frames; adding {added_in:.1?}, all {:.1?}", started.elapsed());
        for (id, at) in &missing_objects {
            eprintln!("object {id} not made ({} levels): {}", at.len(), at.join(", "));
        }
        assert!(problems.is_empty(), "{}", problems.join("\n"));
        assert!(missing_objects.is_empty(), "objects the port cannot make: {:?}", missing_objects.keys().collect::<Vec<_>>());
    }
}
