//! A graphics file of the original (`Harry Graphics`, type `Hrdt`, as a
//! fan replaced it: InvertedHARRY) as a graphics mod: its faces (`HrSp`),
//! the default tile sets (PICT 180 / 181), the pictures and the colour
//! icons the data pack takes from it, converted as the extract tool does
//! (pictures that are not 8-bit through the screen's inverse table, as
//! QuickDraw draws them). `harry_data::pack::write_mod` keeps those that
//! differ from the data pack's. Its collision masks (`cicn` 290 ...) are
//! not taken: a mod changes only what is drawn.

use harry_data::{Face, GameData, Graphics, Image};

use crate::resfork::Resources;
use crate::world::{BG_SIZE, FG_SIZE, Problems, Screen, fitted};
use crate::{cicn, hrsp, pict};

/// Is it a graphics file (faces, no world)?
pub fn is_graphics(res: &Resources) -> bool {
    !res.ids(b"HrSp").is_empty() && res.get(b"Hwld", 0).is_err()
}

/// The pictures of graphics file `gfx` the data pack (`base`) has too, of
/// the same size; what differs or cannot be read is in the problems.
pub fn convert(gfx: &Resources, base: &GameData) -> Result<(Graphics, Problems), String> {
    if !is_graphics(gfx) {
        return Err("not Harry's graphics: it has no faces".to_string());
    }
    let screen = Screen::new();
    let mut problems = Problems::new();
    let mut g = Graphics::default();
    let size = |i: &Image| (i.width, i.height);
    for id in gfx.ids(b"HrSp") {
        let Some(old) = base.faces.get(&id) else { continue };
        match gfx.get(b"HrSp", id).ok().map(hrsp::decode) {
            Some(Ok(f)) => {
                let image = Image { width: f.width, height: f.height, pixels: f.pixels };
                if size(&image) != size(&old.image) {
                    problems.push(format!("face {id}: {} × {}, not {} × {}", image.width, image.height, old.image.width, old.image.height));
                    continue;
                }
                g.faces.insert(id, Face { bounds: f.bounds, rect2: f.rect2, image });
            }
            _ => problems.push(format!("face {id}: cannot read it")),
        }
    }
    let picture = |id: i16| gfx.get(b"PICT", id).ok().and_then(|d| pict::decode(d).ok());
    let tiles = |id: i16, fg: bool, out: &mut std::collections::BTreeMap<i16, Image>, problems: &mut Problems| {
        let Some(p) = picture(id) else { return };
        let (image, want) = if fg { (screen.tiles(&p), FG_SIZE) } else { (screen.image(&p), BG_SIZE) };
        if size(&image) != want {
            problems.push(format!("{} tiles {id}: {} × {}, not {} × {}", if fg { "foreground" } else { "background" }, image.width, image.height, want.0, want.1));
        }
        // as the custom worlds' tiles: cut or filled up (white)
        out.insert(id, fitted(image, want, if fg { None } else { Some(0) }));
    };
    let (fgs, bgs): (Vec<i16>, Vec<i16>) = base.tile_sets.keys().copied().unzip();
    for id in fgs {
        tiles(id, true, &mut g.foreground, &mut problems);
    }
    for id in bgs {
        tiles(id, false, &mut g.background, &mut problems);
    }
    for (&id, old) in &base.pictures {
        let Some(p) = picture(id) else { continue };
        let image = screen.image(&p);
        if size(&image) != size(old) {
            problems.push(format!("picture {id}: {} × {}, not {} × {}", image.width, image.height, old.width, old.height));
            continue;
        }
        g.pictures.insert(id, image);
    }
    for (&id, old) in &base.icons {
        let Some(c) = gfx.get(b"cicn", id).ok().and_then(cicn::try_decode) else { continue };
        let pixels = c.rgb.iter().zip(&c.mask).map(|(&rgb, &m)| m.then(|| screen.index(rgb))).collect();
        let image = Image { width: c.width, height: c.height, pixels };
        if size(&image) != size(old) {
            problems.push(format!("icon {id}: {} × {}, not {} × {}", image.width, image.height, old.width, old.height));
            continue;
        }
        g.icons.insert(id, image);
    }
    Ok((g, problems))
}
