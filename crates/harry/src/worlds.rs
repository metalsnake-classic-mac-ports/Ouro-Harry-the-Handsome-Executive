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
    for w in installed(dir) {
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
