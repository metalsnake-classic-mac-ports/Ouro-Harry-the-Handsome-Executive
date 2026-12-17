//! The data pack: a zip file of ordinary files, made by
//! `ouro-harry-extract` from the original and read by the game. It holds
//! no original resource data, only what the game uses, converted:
//!
//! - `pack.txt`: [`FORMAT`] on the first line
//! - `faces.txt`: per face `id top left bottom right` and the second rect;
//!   `faces/ID.png` its picture (RGBA, colours of the screen palette `clut`
//!   8, transparent pixels with alpha 0)
//! - `tiles.txt`: per tile set `foreground background` (PICT ids);
//!   `tiles/fg_ID.png` (256 × 256, transparent where the original's
//!   picture is white) and `tiles/bg_ID.png` (256 × 384)
//! - `pictures/ID.png`: pictures (RGBA, opaque)
//! - `icons/ID.png`: colour icons (RGBA, transparent outside the mask)
//! - `world/ID.png`: the world's pictures (RGBA, opaque);
//!   `world.txt`: the world's fields (`WorldInfo`), `name value` per line
//! - `masks/cicn_ID.png`, `masks/walls.png`: collision masks (grey, white
//!   = set)
//! - `levels/NN.txt`: the world's levels from 01 on (`level`)
//! - `words/ID.txt`: the word lists of the memo and phone sentences
//!   (`STR#` 6900–6905, 6800–6801), one string per line (UTF-8)
//! - `sounds/ID.wav`, `world_sounds/ID.wav`: the sounds (8-bit mono WAV)
//! - `messages.txt`: the application's balloon texts, as `texts.txt`
//! - `music/tunes/ID.txt`, `music/instruments/KEY.txt`,
//!   `music/samples/KEY.wav` (8-bit mono): the music (`music`); optional
//!   `music/recordings/ID.wav` / `.flac`, played instead of tune ID
//! - `texts.txt`: the world's texts, `n text` per line (UTF-8; a line
//!   break inside a text is `\r` or `\n`, a backslash `\\`)
//!
//! A **world pack** (`write_world`, a custom world converted) is an Ouro
//! pack (`ouro-packs/FORMAT.md`) of kind `levels`: `pack.toml`,
//! `preview.png` and the world's files of the list above (`world.txt`,
//! `levels/`, `tiles.txt`, `tiles/` - only those not the base's -,
//! `world/`, `texts.txt`, `world_sounds/`) and its own tunes in
//! `music/tunes/` (their instruments are the data pack's).
//!
//! A **graphics mod** (`write_mod`) is an Ouro pack of kind `mod`:
//! `pack.toml`, `preview.png` and the pictures it changes under the data
//! pack's paths (`faces/`, `tiles/`, `pictures/`, `icons/`; `faces.txt`
//! whole when a face's rects change). `read_with_mods` lays mods over the
//! data pack file by file, the last one first. A mod never changes the
//! game: the collision masks and face rects the game routines use are the
//! data pack's (the frontend takes them from it alone).

use std::collections::{BTreeMap, HashMap};
use std::io::{Cursor, Read, Write};

use harry_core::mask::Mask;
use zip::write::SimpleFileOptions;

use crate::music;
use crate::{Face, GameData, Graphics, Image, MaskImages, Result, Sound, TileSet, World, WorldInfo, clut8, corrupt, level};

/// The first line of `pack.txt`.
pub const FORMAT: &str = "Harry the Handsome Executive data pack 8";

fn encode_png(width: usize, height: usize, color: png::ColorType, data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut e = png::Encoder::new(&mut out, width as u32, height as u32);
        e.set_color(color);
        e.set_depth(png::BitDepth::Eight);
        let mut w = e.write_header().expect("PNG header");
        w.write_image_data(data).expect("PNG data");
    }
    out
}

/// (width, height, RGBA)
fn decode_png(data: &[u8]) -> Result<(usize, usize, Vec<u8>)> {
    let mut d = png::Decoder::new(Cursor::new(data));
    d.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut r = d.read_info().map_err(|e| corrupt(format!("PNG: {e}")))?;
    let mut buf = vec![0; r.output_buffer_size()];
    let info = r.next_frame(&mut buf).map_err(|e| corrupt(format!("PNG: {e}")))?;
    let n = info.color_type.samples();
    let mut rgba = Vec::with_capacity(info.width as usize * info.height as usize * 4);
    for px in buf[..info.buffer_size()].chunks_exact(n) {
        rgba.extend(match n {
            1 => [px[0], px[0], px[0], 255],
            2 => [px[0], px[0], px[0], px[1]],
            3 => [px[0], px[1], px[2], 255],
            _ => [px[0], px[1], px[2], px[3]],
        });
    }
    Ok((info.width as usize, info.height as usize, rgba))
}

fn image_png(img: &Image) -> Vec<u8> {
    let pal = clut8();
    let rgba: Vec<u8> = img
        .pixels
        .iter()
        .flat_map(|p| match p {
            Some(i) => {
                let c = pal[*i as usize];
                [c[0], c[1], c[2], 255]
            }
            None => [0, 0, 0, 0],
        })
        .collect();
    encode_png(img.width, img.height, png::ColorType::Rgba, &rgba)
}

fn png_image(data: &[u8], colours: &HashMap<[u8; 3], u8>) -> Result<Image> {
    let (width, height, rgba) = decode_png(data)?;
    let pixels = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| {
            if p[3] < 128 {
                return Ok(None);
            }
            colours.get(&[p[0], p[1], p[2]]).map(|&i| Some(i)).ok_or_else(|| corrupt(format!("colour {:?} is not in the palette", &p[..3])))
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(Image { width, height, pixels })
}

fn mask_png(m: &Mask) -> Vec<u8> {
    let data: Vec<u8> = (0..m.height).flat_map(|y| (0..m.width).map(move |x| (x, y))).map(|(x, y)| if m.get(x, y) { 255 } else { 0 }).collect();
    encode_png(m.width as usize, m.height as usize, png::ColorType::Grayscale, &data)
}

fn png_mask(data: &[u8]) -> Result<Mask> {
    let (w, h, rgba) = decode_png(data)?;
    Ok(Mask::new(w as i32, h as i32, rgba.as_chunks::<4>().0.iter().map(|p| p[0] >= 128).collect()))
}

/// The pack of `data` (the bytes of the zip file).
pub fn write(data: &GameData) -> Result<Vec<u8>> {
    if !data.world_tunes.is_empty() {
        return Err(corrupt("the data pack holds Episode 1, which has no tunes of its own"));
    }
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let mut put = |name: &str, bytes: &[u8]| -> Result<()> {
        zip.start_file(name, SimpleFileOptions::default()).map_err(|e| corrupt(e.to_string()))?;
        zip.write_all(bytes).map_err(|e| corrupt(e.to_string()))
    };
    put("pack.txt", format!("{FORMAT}\n").as_bytes())?;
    let mut faces = String::new();
    for (id, f) in &data.faces {
        let (b, r) = (f.bounds, f.rect2);
        faces.push_str(&format!("{id} {} {} {} {} {} {} {} {}\n", b[0], b[1], b[2], b[3], r[0], r[1], r[2], r[3]));
        put(&format!("faces/{id}.png"), &image_png(&f.image))?;
    }
    put("faces.txt", faces.as_bytes())?;
    for (id, p) in &data.pictures {
        put(&format!("pictures/{id}.png"), &image_png(p))?;
    }
    for (id, p) in &data.icons {
        put(&format!("icons/{id}.png"), &image_png(p))?;
    }
    for (id, m) in &data.masks.cicns {
        put(&format!("masks/cicn_{id}.png"), &mask_png(m))?;
    }
    // the 32 wall shapes as one sheet, 8 per row
    let mut sheet = vec![false; 256 * 128];
    for (k, m) in data.masks.walls.iter().enumerate() {
        for y in 0..32 {
            for x in 0..32 {
                sheet[(k / 8 * 32 + y) * 256 + k % 8 * 32 + x] = m.get(x as i32, y as i32);
            }
        }
    }
    put("masks/walls.png", &mask_png(&Mask::new(256, 128, sheet)))?;
    put("messages.txt", texts_file(&data.messages).as_bytes())?;
    for (id, list) in word_lists(&data.words) {
        let lines: Vec<String> = list.iter().map(|w| harry_core::text::mac_roman(w)).collect();
        put(&format!("words/{id}.txt"), format!("{}\n", lines.join("\n")).as_bytes())?;
    }
    for (id, snd) in &data.sounds {
        put(&format!("sounds/{id}.wav"), &wav(snd))?;
    }
    write_world_files(&data.world_part(), &mut put)?;
    let m = &data.music;
    for (id, t) in &m.tunes {
        put(&format!("music/tunes/{id}.txt"), music::tune_text(t).as_bytes())?;
    }
    for (key, i) in &m.instruments {
        put(&format!("music/instruments/{key}.txt"), music::instrument_text(i).as_bytes())?;
    }
    for (key, snd) in &m.samples {
        put(&format!("music/samples/{key}.wav"), &wav(snd))?;
    }
    for (id, r) in &m.recordings {
        put(&format!("music/recordings/{id}.wav"), &wav16(r))?;
    }
    let cursor = zip.finish().map_err(|e| corrupt(e.to_string()))?;
    Ok(cursor.into_inner())
}

/// The files of a world, in both the data pack (Episode 1) and a world
/// pack: `world.txt`, `levels/`, `tiles.txt`, `world/`, `texts.txt`,
/// `world_sounds/`. `tile_files` says which tile pictures to write: all of
/// them in the data pack, a world pack's own in a world pack.
fn write_world_files_with(
    world: &World,
    tile_files: impl Fn(char, i16, &Image) -> bool,
    put: &mut impl FnMut(&str, &[u8]) -> Result<()>,
) -> Result<()> {
    let w = &world.info;
    let info = format!(
        "scroll_music {}\nwin_scroll {}\nwin_show {}\nwin_seconds {}\nwin_music {}\nfirst_level {}\n",
        w.scroll_music, w.win_scroll, w.win_show, w.win_seconds, w.win_music, w.first_level
    );
    put("world.txt", info.as_bytes())?;
    for (i, l) in world.levels.iter().enumerate() {
        put(&format!("levels/{:02}.txt", i + 1), level::write(l).as_bytes())?;
    }
    let mut tiles = String::new();
    // a picture in several sets is written once
    let mut written = std::collections::BTreeSet::new();
    for ((fg, bg), t) in &world.tile_sets {
        tiles.push_str(&format!("{fg} {bg}\n"));
        for (kind, id, image) in [('f', *fg, &t.foreground), ('b', *bg, &t.background)] {
            if tile_files(kind, id, image) && written.insert((kind, id)) {
                put(&format!("tiles/{kind}g_{id}.png"), &image_png(image))?;
            }
        }
    }
    put("tiles.txt", tiles.as_bytes())?;
    for (id, p) in &world.pictures {
        put(&format!("world/{id}.png"), &image_png(p))?;
    }
    put("texts.txt", texts_file(&world.texts).as_bytes())?;
    for (id, snd) in &world.sounds {
        put(&format!("world_sounds/{id}.wav"), &wav(snd))?;
    }
    // a world pack's tunes are all the world's (the data pack's are
    // `Harry Music`'s, Episode 1 has none of its own)
    for (id, t) in &world.tunes {
        put(&format!("music/tunes/{id}.txt"), music::tune_text(t).as_bytes())?;
    }
    Ok(())
}

fn write_world_files(world: &World, put: &mut impl FnMut(&str, &[u8]) -> Result<()>) -> Result<()> {
    write_world_files_with(world, |_, _, _| true, put)
}

/// The foreground and background tile pictures of `data` by their `PICT` id.
fn tile_pictures(data: &GameData) -> (BTreeMap<i16, &Image>, BTreeMap<i16, &Image>) {
    let foregrounds = data.tile_sets.iter().map(|((fg, _), t)| (*fg, &t.foreground)).collect();
    let backgrounds = data.tile_sets.iter().map(|((_, bg), t)| (*bg, &t.background)).collect();
    (foregrounds, backgrounds)
}

/// The data pack's files a graphics mod changes (path, bytes): each
/// picture of `graphics` that differs from `base`'s of the same id, and
/// `faces.txt` (all faces) when a face's rects differ. Pictures the data
/// pack does not have are left out (the game would not load them).
pub fn mod_files(graphics: &Graphics, base: &GameData) -> Vec<(String, Vec<u8>)> {
    let mut files = Vec::new();
    let mut rects_changed = false;
    for (id, face) in &graphics.faces {
        let Some(old) = base.faces.get(id) else { continue };
        if old.image != face.image {
            files.push((format!("faces/{id}.png"), image_png(&face.image)));
        }
        rects_changed |= (old.bounds, old.rect2) != (face.bounds, face.rect2);
    }
    if rects_changed {
        let mut text = String::new();
        for (id, old) in &base.faces {
            let f = graphics.faces.get(id).unwrap_or(old);
            let (b, r) = (f.bounds, f.rect2);
            text.push_str(&format!("{id} {} {} {} {} {} {} {} {}\n", b[0], b[1], b[2], b[3], r[0], r[1], r[2], r[3]));
        }
        files.push(("faces.txt".to_string(), text.into_bytes()));
    }
    let (base_fg, base_bg) = tile_pictures(base);
    for (kind, mine, theirs) in [("fg", &graphics.foreground, &base_fg), ("bg", &graphics.background, &base_bg)] {
        for (id, image) in mine {
            if theirs.get(id).is_some_and(|old| *old != image) {
                files.push((format!("tiles/{kind}_{id}.png"), image_png(image)));
            }
        }
    }
    for (dir, mine, theirs) in [("pictures", &graphics.pictures, &base.pictures), ("icons", &graphics.icons, &base.icons)] {
        for (id, image) in mine {
            if theirs.get(id).is_some_and(|old| old != image) {
                files.push((format!("{dir}/{id}.png"), image_png(image)));
            }
        }
    }
    files
}

/// A graphics mod (the bytes of the zip): an Ouro pack of kind `mod` with
/// `mod_files` and `preview.png` (`preview`: RGB, 640 × 480). An error when
/// it would change nothing.
pub fn write_mod(graphics: &Graphics, base: &GameData, manifest: &Manifest, preview: &[u8]) -> Result<Vec<u8>> {
    if preview.len() != 640 * 480 * 3 {
        return Err(corrupt("the preview is not 640 × 480 RGB"));
    }
    if manifest.kind != ouro_pack::Kind::Mod {
        return Err(corrupt("a mod's manifest has kind mod"));
    }
    let files = mod_files(graphics, base);
    if files.is_empty() {
        return Err(corrupt("it changes none of the game's pictures"));
    }
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let mut put = |name: &str, bytes: &[u8]| -> Result<()> {
        zip.start_file(name, SimpleFileOptions::default()).map_err(|e| corrupt(e.to_string()))?;
        zip.write_all(bytes).map_err(|e| corrupt(e.to_string()))
    };
    put("pack.toml", manifest.toml().as_bytes())?;
    put("preview.png", &encode_png(640, 480, png::ColorType::Rgb, preview))?;
    for (name, bytes) in &files {
        put(name, bytes)?;
    }
    let cursor = zip.finish().map_err(|e| corrupt(e.to_string()))?;
    Ok(cursor.into_inner())
}

/// What a world pack's or a mod's `pack.toml` says: the Ouro pack
/// manifest (`ouro-packs/FORMAT.md`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Manifest {
    /// `levels` (a world) or `mod` (graphics)
    pub kind: ouro_pack::Kind,
    /// a-z, 0-9 and '-', 3 to 40 characters (see [`pack_id`])
    pub id: String,
    pub name: String,
    pub version: String,
    pub authors: Vec<String>,
    /// An SPDX licence expression
    pub licence: String,
    pub description: String,
    /// The port versions it works with (a SemVer range)
    pub port: String,
}

impl Manifest {
    /// The manifest of a world converted from a world file of the original
    /// era: its name from the file's, author and licence not known.
    pub fn converted(name: &str, port_version: &str) -> Manifest {
        Manifest {
            kind: ouro_pack::Kind::Levels,
            id: pack_id(name),
            name: name.chars().take(60).collect::<String>().trim().to_string(),
            version: "1.0.0".into(),
            authors: vec!["unknown".into()],
            // a custom world of the 1990s says nothing about its licence
            licence: "LicenseRef-unknown".into(),
            description: format!("The custom world \"{name}\", converted from its world file."),
            port: format!(">={port_version}"),
        }
    }

    /// The manifest of a graphics mod converted from a graphics file of
    /// the original era (a `Harry Graphics` replaced). Its id ends in
    /// `-graphics`: a fan game's world and graphics share their name.
    pub fn converted_mod(name: &str, port_version: &str) -> Manifest {
        Manifest {
            kind: ouro_pack::Kind::Mod,
            id: format!("{}-graphics", pack_id(name)),
            description: format!("The graphics \"{name}\", converted from its graphics file."),
            ..Manifest::converted(name, port_version)
        }
    }

    /// The `pack.toml` text.
    pub fn toml(&self) -> String {
        let kind = match self.kind {
            ouro_pack::Kind::Levels => "levels",
            ouro_pack::Kind::Mod => "mod",
        };
        let authors: Vec<String> = self.authors.iter().map(|a| toml_string(a)).collect();
        format!(
            "format = 1\nid = {}\nname = {}\nversion = {}\nkind = \"{kind}\"\nauthors = [{}]\nlicence = {}\ndescription = {}\n\n[game]\nid = \"harry\"\nport = {}\n",
            toml_string(&self.id),
            toml_string(&self.name),
            toml_string(&self.version),
            authors.join(", "),
            toml_string(&self.licence),
            toml_string(&self.description),
            toml_string(&self.port),
        )
    }
}

/// A TOML basic string: quoted, with `"`, `\` and control characters
/// escaped.
fn toml_string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\u{:04X}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A pack id made from a name: lower-case letters and digits, every other
/// run of characters one '-', 3 to 40 characters ("world" when too little
/// is left, padded with "-world" when too short).
pub fn pack_id(name: &str) -> String {
    let mut id = String::new();
    for c in name.chars() {
        // anything but ASCII letters and digits (accented letters too)
        // becomes a separator
        let c = c.to_ascii_lowercase();
        if c.is_ascii_alphanumeric() {
            id.push(c);
        } else if !id.ends_with('-') {
            id.push('-');
        }
    }
    let mut id: String = id.trim_matches('-').chars().take(40).collect();
    id = id.trim_end_matches('-').to_string();
    if id.is_empty() {
        id = "world".into();
    }
    if id.len() < 3 {
        id.push_str("-world");
    }
    id
}

/// A world pack (the bytes of the zip file): an Ouro pack of kind
/// `levels` with the world's files under the data pack's paths, and
/// `preview.png` (`preview`: RGB, 640 × 480, the start of its first level).
/// Tile pictures the same as `base`'s of the same id are left out: the
/// pack holds only what the world brings, and `read_world` takes the rest
/// from the base files, as the original's Resource Manager does.
pub fn write_world(world: &World, base: &GameData, manifest: &Manifest, preview: &[u8]) -> Result<Vec<u8>> {
    if preview.len() != 640 * 480 * 3 {
        return Err(corrupt("the preview is not 640 × 480 RGB"));
    }
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let mut put = |name: &str, bytes: &[u8]| -> Result<()> {
        zip.start_file(name, SimpleFileOptions::default()).map_err(|e| corrupt(e.to_string()))?;
        zip.write_all(bytes).map_err(|e| corrupt(e.to_string()))
    };
    put("pack.toml", manifest.toml().as_bytes())?;
    put("preview.png", &encode_png(640, 480, png::ColorType::Rgb, preview))?;
    let (base_fg, base_bg) = tile_pictures(base);
    let own = |kind: char, id: i16, image: &Image| {
        let base = if kind == 'f' { base_fg.get(&id) } else { base_bg.get(&id) };
        base != Some(&image)
    };
    write_world_files_with(world, own, &mut put)?;
    let cursor = zip.finish().map_err(|e| corrupt(e.to_string()))?;
    Ok(cursor.into_inner())
}

/// Read a world pack (`write_world`): tile pictures it lacks come from
/// `base`; a level picture it lacks is left out (the game then shows the
/// level's name, as the original does without a title picture).
pub fn read_world(bytes: &[u8], base: &GameData) -> Result<World> {
    let mut files = Files::new(bytes)?;
    let colours = colours();
    let (base_fg, base_bg) = tile_pictures(base);
    let tile = |files: &mut Files, kind: &str, id: i16, base: &BTreeMap<i16, &Image>| -> Result<Image> {
        match files.optional(&format!("tiles/{kind}_{id}.png"))? {
            Some(png) => png_image(&png, &colours),
            None => base.get(&id).map(|image| (*image).clone()).ok_or_else(|| corrupt(format!("tiles/{kind}_{id}.png missing"))),
        }
    };
    let info = read_world_info(&files.text("world.txt")?)?;
    let levels = read_levels(&mut files)?;
    let mut tile_sets = BTreeMap::new();
    for (fg, bg) in read_tile_ids(&files.text("tiles.txt")?)? {
        let foreground = tile(&mut files, "fg", fg, &base_fg)?;
        let background = tile(&mut files, "bg", bg, &base_bg)?;
        tile_sets.insert((fg, bg), TileSet { foreground, background });
    }
    let mut pictures = BTreeMap::new();
    for id in info.picture_ids(&levels) {
        if let Some(png) = files.optional(&format!("world/{id}.png"))? {
            pictures.insert(id, png_image(&png, &colours)?);
        }
    }
    let texts = match files.optional("texts.txt")? {
        Some(d) => read_texts(&String::from_utf8_lossy(&d), "texts.txt")?,
        None => BTreeMap::new(),
    };
    let sounds = files.sounds("world_sounds")?;
    let mut tunes = BTreeMap::new();
    let tune_files: Vec<String> = files.names.iter().filter(|n| n.starts_with("music/tunes/") && n.ends_with(".txt")).cloned().collect();
    for name in tune_files {
        let bad = || corrupt(format!("{name}: cannot read it"));
        let id: i16 = name["music/tunes/".len()..name.len() - 4].parse().map_err(|_| bad())?;
        tunes.insert(id, music::parse_tune(&files.text(&name)?).ok_or_else(bad)?);
    }
    Ok(World { info, levels, tile_sets, pictures, texts, sounds, tunes })
}

/// A zip's files, read by name.
struct Files {
    zip: zip::ZipArchive<Cursor<Vec<u8>>>,
    /// Mods over it: a file is taken from the last one that has it.
    mods: Vec<zip::ZipArchive<Cursor<Vec<u8>>>>,
    names: Vec<String>,
}

impl Files {
    fn new(bytes: &[u8]) -> Result<Files> {
        let zip = zip::ZipArchive::new(Cursor::new(bytes.to_vec())).map_err(|e| corrupt(e.to_string()))?;
        let names = zip.file_names().filter_map(|n| n.ok().map(|n| n.into_owned())).collect();
        Ok(Files { zip, mods: Vec::new(), names })
    }

    /// Lay a mod over the files.
    fn add_mod(&mut self, bytes: &[u8]) -> Result<()> {
        let zip = zip::ZipArchive::new(Cursor::new(bytes.to_vec())).map_err(|e| corrupt(format!("a mod: {e}")))?;
        for name in zip.file_names().filter_map(|n| n.ok().map(|n| n.into_owned())) {
            if !self.names.contains(&name) {
                self.names.push(name);
            }
        }
        self.mods.push(zip);
        Ok(())
    }

    /// A file that may be missing.
    fn optional(&mut self, name: &str) -> Result<Option<Vec<u8>>> {
        let zip = match self.mods.iter_mut().rev().find(|m| m.index_for_name(name).is_some()) {
            Some(m) => m,
            None => &mut self.zip,
        };
        let Ok(mut f) = zip.by_name(name) else { return Ok(None) };
        let mut d = Vec::new();
        f.read_to_end(&mut d).map_err(|e| corrupt(format!("{name}: {e}")))?;
        Ok(Some(d))
    }

    fn get(&mut self, name: &str) -> Result<Vec<u8>> {
        self.optional(name)?.ok_or_else(|| corrupt(format!("{name} missing")))
    }

    fn text(&mut self, name: &str) -> Result<String> {
        Ok(String::from_utf8_lossy(&self.get(name)?).into_owned())
    }

    /// The 8-bit WAVs of a folder by their id.
    fn sounds(&mut self, dir: &str) -> Result<BTreeMap<i16, Sound>> {
        let mut set = BTreeMap::new();
        let names: Vec<String> = self.names.iter().filter(|n| n.starts_with(&format!("{dir}/")) && n.ends_with(".wav")).cloned().collect();
        for name in names {
            let id: i16 = name[dir.len() + 1..name.len() - 4].parse().map_err(|_| corrupt(format!("{name}: bad name")))?;
            let d = self.get(&name)?;
            set.insert(id, unwav(&d).ok_or_else(|| corrupt(format!("{name}: not an 8-bit mono WAV")))?);
        }
        Ok(set)
    }
}

/// The screen palette's colours to their index.
fn colours() -> HashMap<[u8; 3], u8> {
    clut8().iter().enumerate().map(|(i, c)| (*c, i as u8)).collect()
}

fn read_world_info(file: &str) -> Result<WorldInfo> {
    let mut world = WorldInfo::default();
    for line in file.lines() {
        let (k, v) = line.split_once(' ').ok_or_else(|| corrupt("world.txt"))?;
        let v: i16 = v.trim().parse().map_err(|_| corrupt("world.txt"))?;
        match k {
            "scroll_music" => world.scroll_music = v,
            "win_scroll" => world.win_scroll = v,
            "win_show" => world.win_show = v,
            "win_seconds" => world.win_seconds = v,
            "win_music" => world.win_music = v,
            "first_level" => world.first_level = v,
            _ => {}
        }
    }
    Ok(world)
}

/// `levels/01.txt` on, up to the first one missing (at least one).
fn read_levels(files: &mut Files) -> Result<Vec<harry_core::Level>> {
    let mut levels = Vec::new();
    while let Some(d) = files.optional(&format!("levels/{:02}.txt", levels.len() + 1))? {
        levels.push(level::parse(&String::from_utf8_lossy(&d))?);
    }
    if levels.is_empty() {
        return Err(corrupt("levels/01.txt missing"));
    }
    Ok(levels)
}

fn read_tile_ids(file: &str) -> Result<Vec<(i16, i16)>> {
    file.lines()
        .map(|line| {
            let v: Vec<i16> = line.split_whitespace().map(|w| w.parse().map_err(|_| corrupt("tiles.txt"))).collect::<Result<_>>()?;
            match v[..] {
                [fg, bg] => Ok((fg, bg)),
                _ => Err(corrupt("tiles.txt: 2 numbers per line")),
            }
        })
        .collect()
}

/// The catalogue fan packs are checked against (`ouro-pack`): the data
/// pack's files with their picture sizes, except that the world's pictures
/// (`world/`) have none: they are Episode 1's, and a world pack brings its
/// own at any size in their place (the same ids, other pictures).
pub fn catalogue(data_pack: &[u8], port: &str) -> Result<ouro_pack::Catalogue> {
    let port = ouro_pack::semver::Version::parse(port).map_err(|e| corrupt(format!("port version: {e}")))?;
    let mut catalogue = ouro_pack::Catalogue::from_data_pack(data_pack, "harry", port, (640, 480)).map_err(corrupt)?;
    for (path, size) in &mut catalogue.files {
        if path.starts_with("world/") {
            *size = None;
        }
    }
    Ok(catalogue)
}

/// Whether these bytes look like a zip file.
pub fn is_pack(bytes: &[u8]) -> bool {
    bytes.starts_with(b"PK\x03\x04")
}

/// Read a pack (the bytes of the zip file).
pub fn read(bytes: &[u8]) -> Result<GameData> {
    read_with_mods(bytes, &[])
}

/// The data pack with graphics mods over it (`write_mod`), file by file:
/// a file of a later mod wins.
pub fn read_with_mods(bytes: &[u8], mods: &[Vec<u8>]) -> Result<GameData> {
    let mut files = Files::new(bytes)?;
    for m in mods {
        files.add_mod(m)?;
    }
    if !files.text("pack.txt")?.starts_with(FORMAT) {
        return Err(corrupt(format!("pack.txt does not start with {FORMAT:?}")));
    }
    let colours = colours();
    let mut faces = BTreeMap::new();
    for line in files.text("faces.txt")?.lines() {
        let v: Vec<i16> = line.split_whitespace().map(|w| w.parse().map_err(|_| corrupt("faces.txt"))).collect::<Result<_>>()?;
        if v.len() != 9 {
            return Err(corrupt("faces.txt: 9 numbers per line"));
        }
        let image = png_image(&files.get(&format!("faces/{}.png", v[0]))?, &colours)?;
        faces.insert(v[0], Face { bounds: [v[1], v[2], v[3], v[4]], rect2: [v[5], v[6], v[7], v[8]], image });
    }
    let mut tile_sets = BTreeMap::new();
    for (fg, bg) in read_tile_ids(&files.text("tiles.txt")?)? {
        let foreground = png_image(&files.get(&format!("tiles/fg_{fg}.png"))?, &colours)?;
        let background = png_image(&files.get(&format!("tiles/bg_{bg}.png"))?, &colours)?;
        tile_sets.insert((fg, bg), TileSet { foreground, background });
    }
    let mut pictures = BTreeMap::new();
    for id in crate::PICTURES {
        pictures.insert(id, png_image(&files.get(&format!("pictures/{id}.png"))?, &colours)?);
    }
    // optional: packs before 0.3.0 have no start-up pictures
    for id in crate::START_PICTURES {
        if let Some(png) = files.optional(&format!("pictures/{id}.png"))? {
            pictures.insert(id, png_image(&png, &colours)?);
        }
    }
    let world = read_world_info(&files.text("world.txt")?)?;
    let mut icons = BTreeMap::new();
    for id in crate::ICONS {
        icons.insert(id, png_image(&files.get(&format!("icons/{id}.png"))?, &colours)?);
    }
    let mut cicns = BTreeMap::new();
    for id in [290, 299, 571, 572, 573, 574, 598, 599, 1299] {
        cicns.insert(id, png_mask(&files.get(&format!("masks/cicn_{id}.png"))?)?);
    }
    let sheet = png_mask(&files.get("masks/walls.png")?)?;
    let walls = (0..32)
        .map(|k| {
            let bits = (0..32).flat_map(|y| (0..32).map(move |x| (x, y))).map(|(x, y)| sheet.get(k % 8 * 32 + x, k / 8 * 32 + y)).collect();
            Mask::new(32, 32, bits)
        })
        .collect();
    let levels = read_levels(&mut files)?;
    let mut world_pictures = BTreeMap::new();
    for id in world.picture_ids(&levels) {
        world_pictures.insert(id, png_image(&files.get(&format!("world/{id}.png"))?, &colours)?);
    }
    let texts = read_texts(&files.text("texts.txt")?, "texts.txt")?;
    let messages = read_texts(&files.text("messages.txt")?, "messages.txt")?;
    let mut words = harry_core::words::Words::default();
    for (k, id) in (6900..6906).chain(6800..6802).enumerate() {
        let list: Vec<Vec<u8>> = files.text(&format!("words/{id}.txt"))?.lines().map(harry_core::text::to_mac_roman).collect();
        if k < 6 {
            words.buzz[k] = list;
        } else {
            words.phone[k - 6] = list;
        }
    }
    let sounds = files.sounds("sounds")?;
    let world_sounds = files.sounds("world_sounds")?;
    // the music: tunes, instruments, samples, recordings (WAV or FLAC)
    let mut music = music::Music::default();
    let music_files: Vec<String> = files.names.iter().filter(|n| n.starts_with("music/")).cloned().collect();
    for name in music_files {
        let d = files.get(&name)?;
        let (dir, file) = name["music/".len()..].split_once('/').unwrap_or(("", ""));
        let Some((stem, ext)) = file.rsplit_once('.') else { continue };
        let bad = || corrupt(format!("{name}: cannot read it"));
        let text = || String::from_utf8_lossy(&d).into_owned();
        match (dir, ext) {
            ("tunes", "txt") => {
                let id = stem.parse().map_err(|_| bad())?;
                music.tunes.insert(id, music::parse_tune(&text()).ok_or_else(bad)?);
            }
            ("instruments", "txt") => {
                music.instruments.insert(stem.to_string(), music::parse_instrument(&text()).ok_or_else(bad)?);
            }
            ("samples", "wav") => {
                music.samples.insert(stem.to_string(), unwav(&d).ok_or_else(bad)?);
            }
            ("recordings", "wav" | "flac") => {
                let id = stem.parse().map_err(|_| bad())?;
                let r = if ext == "wav" { unwav16(&d) } else { unflac(&d) };
                music.recordings.insert(id, r.ok_or_else(bad)?);
            }
            _ => {}
        }
    }
    Ok(GameData { faces, tile_sets, masks: MaskImages { cicns, walls }, pictures, world_pictures, world, icons, levels, texts, messages, words, sounds, world_sounds, music, world_tunes: BTreeMap::new() })
}

fn word_lists(w: &harry_core::words::Words) -> Vec<(i16, &Vec<Vec<u8>>)> {
    let mut v: Vec<(i16, &Vec<Vec<u8>>)> = w.buzz.iter().enumerate().map(|(i, l)| (6900 + i as i16, l)).collect();
    v.extend(w.phone.iter().enumerate().map(|(i, l)| (6800 + i as i16, l)));
    v
}

/// An 8-bit mono WAV file.
fn wav(s: &Sound) -> Vec<u8> {
    let n = s.samples.len() as u32;
    let mut w = Vec::with_capacity(44 + s.samples.len());
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&(36 + n).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&16u32.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes());
    w.extend_from_slice(&s.rate.to_le_bytes());
    w.extend_from_slice(&s.rate.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes());
    w.extend_from_slice(&8u16.to_le_bytes());
    w.extend_from_slice(b"data");
    w.extend_from_slice(&n.to_le_bytes());
    w.extend_from_slice(&s.samples);
    w
}

/// A recording as a 16-bit WAV file.
fn wav16(r: &music::Recording) -> Vec<u8> {
    let n = (r.samples.len() * 2) as u32;
    let mut w = Vec::with_capacity(44 + n as usize);
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&(36 + n).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&16u32.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes());
    w.extend_from_slice(&r.channels.to_le_bytes());
    w.extend_from_slice(&r.rate.to_le_bytes());
    w.extend_from_slice(&(r.rate * u32::from(r.channels) * 2).to_le_bytes());
    w.extend_from_slice(&(r.channels * 2).to_le_bytes());
    w.extend_from_slice(&16u16.to_le_bytes());
    w.extend_from_slice(b"data");
    w.extend_from_slice(&n.to_le_bytes());
    for v in &r.samples {
        w.extend_from_slice(&v.to_le_bytes());
    }
    w
}

/// Read a recording from a PCM WAV file (8 or 16 bits, any channels).
fn unwav16(d: &[u8]) -> Option<music::Recording> {
    if d.get(..4)? != b"RIFF" || d.get(8..12)? != b"WAVE" {
        return None;
    }
    let le16 = |o: usize| Some(u16::from_le_bytes(d.get(o..o + 2)?.try_into().ok()?));
    let le32 = |o: usize| Some(u32::from_le_bytes(d.get(o..o + 4)?.try_into().ok()?));
    let (mut p, mut fmt) = (12, None);
    while p + 8 <= d.len() {
        let size = le32(p + 4)? as usize;
        match d.get(p..p + 4)? {
            b"fmt " => {
                if le16(p + 8)? != 1 {
                    return None;
                }
                fmt = Some((le16(p + 10)?, le32(p + 12)?, le16(p + 22)?));
            }
            b"data" => {
                let (channels, rate, bits) = fmt?;
                let data = d.get(p + 8..(p + 8 + size).min(d.len()))?;
                let samples = match bits {
                    8 => data.iter().map(|&b| (i16::from(b) - 128) << 8).collect(),
                    16 => data.as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b)).collect(),
                    _ => return None,
                };
                return Some(music::Recording { rate, channels, samples });
            }
            _ => {}
        }
        p += 8 + size + (size & 1);
    }
    None
}

/// Read a recording from a FLAC file (to 16 bits).
fn unflac(d: &[u8]) -> Option<music::Recording> {
    let mut r = claxon::FlacReader::new(Cursor::new(d)).ok()?;
    let info = r.streaminfo();
    let shift = i32::try_from(info.bits_per_sample).ok()? - 16;
    let samples = r
        .samples()
        .map(|s| s.map(|v| if shift >= 0 { (v >> shift) as i16 } else { (v << -shift) as i16 }))
        .collect::<std::result::Result<Vec<_>, _>>()
        .ok()?;
    Some(music::Recording { rate: info.sample_rate, channels: info.channels as u16, samples })
}

/// Read an 8-bit mono WAV file.
fn unwav(d: &[u8]) -> Option<Sound> {
    if d.get(..4)? != b"RIFF" || d.get(8..12)? != b"WAVE" {
        return None;
    }
    let le16 = |o: usize| Some(u16::from_le_bytes(d.get(o..o + 2)?.try_into().ok()?));
    let le32 = |o: usize| Some(u32::from_le_bytes(d.get(o..o + 4)?.try_into().ok()?));
    let mut p = 12;
    let mut rate = None;
    while p + 8 <= d.len() {
        let size = le32(p + 4)? as usize;
        match d.get(p..p + 4)? {
            b"fmt " => {
                if le16(p + 8)? != 1 || le16(p + 10)? != 1 || le16(p + 22)? != 8 {
                    return None;
                }
                rate = le32(p + 12);
            }
            b"data" => return Some(Sound { rate: rate?, samples: d.get(p + 8..p + 8 + size)?.to_vec() }),
            _ => {}
        }
        p += 8 + size + (size & 1);
    }
    None
}

/// Texts by number, `n text` per line (UTF-8; a line break inside a text
/// is `\r` or `\n`, a backslash `\\`).
fn texts_file(texts: &BTreeMap<i16, Vec<u8>>) -> String {
    let mut out = String::new();
    for (n, t) in texts {
        let t = crate::escape(&harry_core::text::mac_roman(t));
        out.push_str(&format!("{n} {t}\n"));
    }
    out
}

fn read_texts(file: &str, name: &str) -> Result<BTreeMap<i16, Vec<u8>>> {
    let mut texts = BTreeMap::new();
    for line in file.lines() {
        let (n, t) = line.split_once(' ').ok_or_else(|| corrupt(name))?;
        let n: i16 = n.parse().map_err(|_| corrupt(name))?;
        texts.insert(n, harry_core::text::to_mac_roman(&crate::unescape(t)));
    }
    Ok(texts)
}
