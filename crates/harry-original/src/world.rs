//! A world file (`Hwld`: Episode 1 or a custom world) converted to what
//! the port reads (`harry_data::World`), see NOTES.md "Custom worlds".
//!
//! The original opens the world over its start-up files, so a `PICT` or
//! `snd ` the world lacks comes from those: here from the base data (the
//! data pack), which holds what the game takes from them. Fan worlds may
//! use colours outside the screen palette; they go through the inverse
//! table as QuickDraw draws them on the 8-bit screen.

use std::collections::{BTreeMap, HashMap};

use harry_data::{GameData, Image, Sound, TileSet, World, WorldInfo, clut8, level_count};

use crate::resfork::{MacBinary, Resources};
use crate::{hlvl, pict, qtma, snd};

/// A foreground tile set's size (8 × 8 tiles of 32 px) and a background's
/// (8 × 12).
pub(crate) const FG_SIZE: (usize, usize) = (256, 256);
pub(crate) const BG_SIZE: (usize, usize) = (256, 384);

/// The resource fork of a world file as it may come: AppleDouble (`unar
/// -forks visible`, a `._` file), MacBinary, or the bare fork.
pub fn resource_fork(file: &[u8]) -> Option<Vec<u8>> {
    if file.starts_with(&[0, 5, 0x16, 7]) {
        return apple_double_fork(file);
    }
    if let Ok(bin) = MacBinary::parse(file) {
        return Some(bin.rsrc);
    }
    Some(file.to_vec())
}

/// Entry 2 (the resource fork) of an AppleDouble file.
fn apple_double_fork(file: &[u8]) -> Option<Vec<u8>> {
    use crate::bytes::{try_be16, try_be32};
    let entries = try_be16(file, 24)? as usize;
    (0..entries).find_map(|n| {
        let e = 26 + n * 12;
        let (id, offset, len) = (try_be32(file, e)?, try_be32(file, e + 4)? as usize, try_be32(file, e + 8)? as usize);
        (id == 2).then(|| file.get(offset..offset.checked_add(len)?).map(<[u8]>::to_vec)).flatten()
    })
}

/// What went wrong with one part of a world; the conversion goes on
/// without it.
pub type Problems = Vec<String>;

/// The screen's colours: exact ones by table, others through the inverse
/// table.
pub(crate) struct Screen {
    exact: HashMap<[u8; 3], u8>,
    itable: Vec<u8>,
}

impl Screen {
    pub(crate) fn new() -> Screen {
        let clut = clut8();
        Screen { exact: clut.iter().enumerate().map(|(i, c)| (*c, i as u8)).collect(), itable: harry_core::tint::inverse_table(&clut) }
    }

    pub(crate) fn index(&self, rgb: [u8; 3]) -> u8 {
        self.exact.get(&rgb).copied().unwrap_or_else(|| harry_core::tint::color2index(&self.itable, rgb.map(|v| u16::from(v) * 0x101)))
    }

    /// A picture's pixels as screen indices (a 1-bit picture: black and
    /// white).
    fn pixels(&self, p: &pict::Picture) -> Vec<u8> {
        if let Some(rgb) = &p.rgb {
            rgb.iter().map(|&c| self.index(c)).collect()
        } else if let Some(pal) = &p.palette {
            p.pixels.iter().map(|&i| self.index(pal.get(i as usize).copied().unwrap_or([0; 3]))).collect()
        } else {
            p.pixels.iter().map(|&b| if b != 0 { 255 } else { 0 }).collect()
        }
    }

    /// Foreground tiles: white (index 0) is transparent, as `EncodeRect`
    /// skips it (the mask PICT id + 1 the editor makes is not read).
    pub(crate) fn tiles(&self, p: &pict::Picture) -> Image {
        Image { width: p.width, height: p.height, pixels: self.pixels(p).into_iter().map(|c| (c != 0).then_some(c)).collect() }
    }

    /// An opaque picture.
    pub(crate) fn image(&self, p: &pict::Picture) -> Image {
        Image { width: p.width, height: p.height, pixels: self.pixels(p).into_iter().map(Some).collect() }
    }
}

/// `image` cut or filled up to `size` (with `fill`), from its top left.
pub(crate) fn fitted(image: Image, size: (usize, usize), fill: Option<u8>) -> Image {
    if (image.width, image.height) == size {
        return image;
    }
    let pixels = (0..size.1)
        .flat_map(|y| (0..size.0).map(move |x| (x, y)))
        .map(|(x, y)| if x < image.width && y < image.height { image.get(x, y) } else { fill })
        .collect();
    Image { width: size.0, height: size.1, pixels }
}

/// Convert a world file's resources. `base` supplies the tile sets the
/// world names but lacks (the defaults 180–182 of Harry Graphics).
pub fn convert(world: &Resources, base: &GameData) -> Result<(World, Problems), String> {
    let screen = Screen::new();
    let mut problems = Problems::new();
    let hwld = world.get(b"Hwld", 0).map_err(|_| "not a Harry world: it has no Hwld 0".to_string())?;
    let info = WorldInfo::from_hwld(hwld);
    let count = level_count(hwld);
    let mut levels = Vec::new();
    for id in 1..=count {
        // a world counting more levels than it has ends after the last
        let Ok(d) = world.get(b"Hlvl", id) else {
            problems.push(format!("the world counts {count} levels but has no level {id}"));
            break;
        };
        levels.push(hlvl::read(d).map_err(|e| format!("level {id}: {e}"))?);
    }
    if levels.is_empty() {
        return Err("the world has no levels".into());
    }
    let picture = |id: i16| -> Option<pict::Picture> { world.get(b"PICT", id).ok().and_then(pict::decode_all) };
    let mut tile_sets = BTreeMap::new();
    // per tile picture ("fg"/"bg", PICT id): whether the first level using
    // it took it from the world (true) or from the base files
    let mut sources: BTreeMap<(&str, i16), bool> = BTreeMap::new();
    for l in &levels {
        let (fg, bg) = GameData::tile_set_ids(l);
        // a set id 0 is the default of Harry Graphics, without the world
        let from_world = |id: i16, set: i16| set != 0 && world.get(b"PICT", id).is_ok();
        for (side, id, set) in [("fg", fg, l.fg_set), ("bg", bg, l.bg_set)] {
            let own = from_world(id, set);
            // the pack keeps one picture per id: a world whose levels take
            // the same id from both places plays with the first one's
            if *sources.entry((side, id)).or_insert(own) != own {
                let first = if own { "Harry Graphics'" } else { "the world's" };
                problems.push(format!("level {}: tile picture {id} is the world's in one level and Harry Graphics' in another; the port shows {first}", l.number));
            }
        }
        if tile_sets.contains_key(&(fg, bg)) {
            continue;
        }
        let foreground = if from_world(fg, l.fg_set) {
            Some(screen.tiles(&picture(fg).ok_or(format!("tile set PICT {fg}: cannot read it"))?))
        } else {
            base.tile_sets.iter().find(|((f, _), _)| *f == fg).map(|(_, t)| t.foreground.clone())
        };
        let background = if from_world(bg, l.bg_set) {
            Some(screen.image(&picture(bg).ok_or(format!("tile set PICT {bg}: cannot read it"))?))
        } else {
            base.tile_sets.iter().find(|((_, b), _)| *b == bg).map(|(_, t)| t.background.clone())
        };
        let (Some(foreground), Some(background)) = (foreground, background) else {
            // the original quits there ("The requested tiles ...")
            problems.push(format!("level {}: tile set {fg} / {bg} missing", l.number));
            continue;
        };
        for (what, id, image, size) in [("foreground", fg, &foreground, FG_SIZE), ("background", bg, &background, BG_SIZE)] {
            if (image.width, image.height) != size {
                problems.push(format!("{what} tiles {id}: {} × {}, not {} × {}", image.width, image.height, size.0, size.1));
            }
        }
        tile_sets.insert((fg, bg), TileSet { foreground: fitted(foreground, FG_SIZE, None), background: fitted(background, BG_SIZE, Some(0)) });
    }
    let mut pictures = BTreeMap::new();
    for id in info.picture_ids(&levels) {
        match picture(id) {
            Some(p) => {
                pictures.insert(id, screen.image(&p));
            }
            None => problems.push(format!("picture {id} missing")),
        }
    }
    let mut texts = BTreeMap::new();
    for n in 0..(hwld.len().saturating_sub(0x3c9) / 256) {
        let o = 0x3c9 + n * 256;
        let len = hwld[o] as usize;
        if len > 0 {
            texts.insert(n as i16, hwld[o + 1..o + 1 + len].to_vec());
        }
    }
    let mut sounds = BTreeMap::new();
    for id in world.ids(b"snd ") {
        match world.get(b"snd ", id).ok().and_then(snd::decode) {
            Some(s) => {
                sounds.insert(id, Sound { rate: s.rate, samples: s.samples });
            }
            None => problems.push(format!("snd {id}: not a sampled sound, left out")),
        }
    }
    // its tunes, playing the base's instruments (`SetMusic` finds the
    // world's `Tune` first)
    let mut tunes = BTreeMap::new();
    for id in world.ids(b"Tune") {
        let Some((parts, events)) = world.get(b"Tune", id).ok().and_then(qtma::tune) else {
            problems.push(format!("Tune {id}: cannot read it"));
            continue;
        };
        let mut tune = harry_data::music::Tune { events, ..Default::default() };
        for (part, t) in parts {
            match qtma::instrument_key(&t, &base.music) {
                Some(key) => {
                    tune.parts.insert(part, key);
                }
                // the part stays silent
                None => problems.push(format!("Tune {id} part {part}: no instrument {:?} (#{}, GM {})", t.instrument, t.number, t.gm)),
            }
        }
        tunes.insert(id, tune);
    }
    Ok((World { info, levels, tile_sets, pictures, texts, sounds, tunes }, problems))
}
