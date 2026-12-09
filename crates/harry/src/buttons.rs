//! The main menu's buttons, the original's six and the port's (LEVELS,
//! TIMELINE) in the same look: green LCD letters with a red bullet, lit
//! up while pressed. The original draws its buttons released in PICT 130
//! (and as PICT 4911–4916) and pressed as PICT 4901–4906; the port's
//! labels are set from the letters of those pictures. The original has no
//! L and no V: L is its C without the top bar, V its U drawn narrower
//! towards the bottom. A pressed label of the port's gets the glow fitted
//! to the original's pressed buttons (the light blurred by 1.5 and by 5
//! pixels, added, over the letters). Everything is made from the pack's
//! pictures when the menu is first drawn; the pack keeps only the
//! original's.

use std::collections::HashMap;

use harry_data::{GameData, Image};

/// A button's size.
pub const WIDTH: usize = 111;
pub const HEIGHT: usize = 26;

/// The main menu's buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Button {
    NewGame,
    Continue,
    Levels,
    Timeline,
    Instructions,
    Options,
    Credits,
    Quit,
}

impl Button {
    /// The original's button number (its pictures 4901 + n, 4911 + n).
    pub fn original(self) -> Option<usize> {
        match self {
            Button::NewGame => Some(0),
            Button::Continue => Some(1),
            Button::Instructions => Some(2),
            Button::Options => Some(3),
            Button::Credits => Some(4),
            Button::Quit => Some(5),
            Button::Levels | Button::Timeline => None,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Button::Levels => "LEVELS",
            Button::Timeline => "TIMELINE",
            _ => "",
        }
    }
}

/// The original's labels, by button number.
const WORDS: [&str; 6] = ["NEW GAME", "CONTINUE GAME", "INSTRUCTIONS", "OPTIONS", "CREDITS", "QUIT"];

/// The labels start here (after the bullet, x 9–13).
const TEXT_LEFT: usize = 17;
/// A space between words: the original's 4 dark columns less the 1
/// between letters.
const SPACE: usize = 3;

/// A picture in colour, for setting and blurring.
#[derive(Clone)]
struct Rgb {
    width: usize,
    height: usize,
    pixels: Vec<[f32; 3]>,
}

impl Rgb {
    fn new(width: usize, height: usize) -> Rgb {
        Rgb { width, height, pixels: vec![[0.0; 3]; width * height] }
    }

    fn from_image(img: &Image, clut: &[[u8; 3]; 256]) -> Rgb {
        let pixels = img.pixels.iter().map(|p| p.map_or([0.0; 3], |i| clut[i as usize].map(f32::from))).collect();
        Rgb { width: img.width, height: img.height, pixels }
    }

    fn get(&self, x: usize, y: usize) -> [f32; 3] {
        self.pixels[y * self.width + x]
    }

    fn set(&mut self, x: usize, y: usize, c: [f32; 3]) {
        self.pixels[y * self.width + x] = c;
    }

    /// The lighter of the two in each channel (light on black adds up so).
    fn lighten(&mut self, x: usize, y: usize, c: [f32; 3]) {
        let o = self.get(x, y);
        self.set(x, y, [o[0].max(c[0]), o[1].max(c[1]), o[2].max(c[2])]);
    }

    /// Columns `from..to` as a picture of their own.
    fn columns(&self, from: usize, to: usize) -> Rgb {
        let mut out = Rgb::new(to - from, self.height);
        for y in 0..self.height {
            for x in from..to {
                out.set(x - from, y, self.get(x, y));
            }
        }
        out
    }

    /// A Gaussian blur of standard deviation `sigma` (rows, then columns).
    fn blurred(&self, sigma: f32) -> Rgb {
        let reach = (sigma * 3.0).ceil() as i32;
        let kernel: Vec<f32> = (-reach..=reach).map(|d| (-(d * d) as f32 / (2.0 * sigma * sigma)).exp()).collect();
        let total: f32 = kernel.iter().sum();
        let pass = |src: &Rgb, horizontal: bool| {
            let mut out = Rgb::new(src.width, src.height);
            for y in 0..src.height as i32 {
                for x in 0..src.width as i32 {
                    let mut sum = [0.0; 3];
                    for (k, w) in kernel.iter().enumerate() {
                        let d = k as i32 - reach;
                        let (sx, sy) = if horizontal { (x + d, y) } else { (x, y + d) };
                        if sx < 0 || sy < 0 || sx >= src.width as i32 || sy >= src.height as i32 {
                            continue;
                        }
                        let c = src.get(sx as usize, sy as usize);
                        for ch in 0..3 {
                            sum[ch] += c[ch] * w / total;
                        }
                    }
                    out.set(x as usize, y as usize, sum);
                }
            }
            out
        };
        pass(&pass(self, true), false)
    }

    /// The pressed look: the light blurred by 1.5 and by 5 pixels, added,
    /// over the letters (fitted to PICT 4901–4906 against 4911–4916).
    fn glowing(&self) -> Rgb {
        let (near, far) = (self.blurred(1.5), self.blurred(5.0));
        let mut out = self.clone();
        for ((p, n), f) in out.pixels.iter_mut().zip(&near.pixels).zip(&far.pixels) {
            for ((v, n), f) in p.iter_mut().zip(n).zip(f) {
                *v = v.max((n + f).min(255.0));
            }
        }
        out
    }

    /// In the palette (the nearest colour).
    fn to_image(&self, nearest: &mut HashMap<[u8; 3], u8>) -> Image {
        let pixels = self
            .pixels
            .iter()
            .map(|c| {
                let rgb = c.map(|v| v.round().clamp(0.0, 255.0) as u8);
                Some(*nearest.entry(rgb).or_insert_with(|| crate::theme::index(rgb)))
            })
            .collect();
        Image { width: self.width, height: self.height, pixels }
    }
}

/// A letter's bright light (its strokes; the dimmer edge is its blur).
fn bright(c: [f32; 3]) -> bool {
    c[1] > 150.0 && c[0] < 100.0
}

/// The letters of the original's released buttons, each with a column
/// of its edge on either side.
fn letters(data: &GameData, clut: &[[u8; 3]; 256]) -> HashMap<char, Rgb> {
    let mut found = HashMap::new();
    for (n, word) in WORDS.iter().enumerate() {
        let Some(p) = data.pictures.get(&(4911 + n as i16)) else { continue };
        let button = Rgb::from_image(p, clut);
        // the runs of columns with bright light, after the bullet
        let mut runs: Vec<(usize, usize)> = Vec::new();
        for x in TEXT_LEFT - 1..button.width {
            if (0..button.height).any(|y| bright(button.get(x, y))) {
                match runs.last_mut() {
                    Some(r) if r.1 + 1 == x => r.1 = x,
                    _ => runs.push((x, x)),
                }
            }
        }
        let chars: Vec<char> = word.chars().filter(|c| *c != ' ').collect();
        // a button whose letters touch (INSTRUCTIONS' T and I) is skipped:
        // the others have all its letters
        if runs.len() != chars.len() {
            continue;
        }
        for (ch, (from, to)) in chars.into_iter().zip(runs) {
            found.entry(ch).or_insert_with(|| button.columns(from - 1, (to + 2).min(button.width)));
        }
    }
    // L: C without its top bar (and its edge), the left bar up to the top
    if let Some(c) = found.get(&'C').cloned() {
        let top = (0..c.height).find(|&y| (0..c.width).any(|x| bright(c.get(x, y)))).unwrap_or(0);
        let mut l = c.clone();
        for y in 0..=top {
            for x in 0..l.width {
                l.set(x, y, [0.0; 3]);
            }
        }
        for x in 0..3.min(l.width) {
            l.set(x, top, c.get(x, top + 2));
        }
        found.insert('L', l);
    }
    // V: U with its bars a column further in for the two rows above the
    // bottom bar, which keeps only its middle
    if let Some(u) = found.get(&'U').cloned() {
        let bottom = (0..u.height).rev().find(|&y| (0..u.width).any(|x| bright(u.get(x, y)))).unwrap_or(0);
        let mid = u.width / 2;
        let mut v = Rgb::new(u.width, u.height);
        for y in 0..u.height {
            let shift = usize::from(y + 2 >= bottom && y < bottom);
            for x in 0..u.width {
                if y == bottom && !(mid - 1..=mid + 1).contains(&x) {
                    continue;
                }
                let nx = if x < mid { x + shift } else { x - shift };
                v.lighten(nx, y, u.get(x, y));
            }
        }
        found.insert('V', v);
    }
    found
}

/// The buttons' pictures: released and pressed; and what sets new ones.
pub struct Faces {
    released: HashMap<Button, Image>,
    pressed: HashMap<Button, Image>,
    letters: HashMap<char, Rgb>,
    /// NEW GAME's bullet (its columns before the letters)
    bullet: Option<Rgb>,
    nearest: std::cell::RefCell<HashMap<[u8; 3], u8>>,
}

impl Faces {
    pub fn new(data: &GameData) -> Faces {
        let clut = harry_data::clut8();
        let mut faces = Faces {
            released: HashMap::new(),
            pressed: HashMap::new(),
            letters: letters(data, &clut),
            bullet: data.pictures.get(&4911).map(|p| Rgb::from_image(p, &clut).columns(0, TEXT_LEFT - 1)),
            nearest: Default::default(),
        };
        for button in [Button::NewGame, Button::Continue, Button::Instructions, Button::Options, Button::Credits, Button::Quit] {
            let Some(n) = button.original() else { continue };
            if let Some(p) = data.pictures.get(&(4911 + n as i16)) {
                faces.released.insert(button, p.clone());
            }
            if let Some(p) = data.pictures.get(&(4901 + n as i16)) {
                faces.pressed.insert(button, p.clone());
            }
        }
        for button in [Button::Levels, Button::Timeline] {
            let (released, pressed) = faces.word(button.label(), true);
            faces.released.insert(button, released);
            faces.pressed.insert(button, pressed);
        }
        faces
    }

    /// A button of the port's (`text` in capitals, of the letters the
    /// original has and L and V), released and pressed; `bullet`: with the
    /// red bullet before it, else the letters from the bullet's place on
    /// (a heading).
    pub fn word(&self, text: &str, bullet: bool) -> (Image, Image) {
        let mut out = Rgb::new(WIDTH, HEIGHT);
        let mut x = TEXT_LEFT;
        if let (true, Some(b)) = (bullet, &self.bullet) {
            for y in 0..HEIGHT.min(b.height) {
                for bx in 0..b.width {
                    out.set(bx, y, b.get(bx, y));
                }
            }
        } else if !bullet {
            x = 1;
        }
        for ch in text.chars() {
            if ch == ' ' {
                x += SPACE;
                continue;
            }
            let Some(g) = self.letters.get(&ch) else { continue };
            // the letter's left edge column lies on the gap before it
            for gy in 0..g.height.min(HEIGHT) {
                for gx in 0..g.width {
                    let ox = x + gx - 1;
                    if ox < WIDTH {
                        out.lighten(ox, gy, g.get(gx, gy));
                    }
                }
            }
            x += g.width - 1;
        }
        let nearest = &mut self.nearest.borrow_mut();
        (out.to_image(nearest), out.glowing().to_image(nearest))
    }

    pub fn get(&self, button: Button, pressed: bool) -> Option<&Image> {
        if pressed { self.pressed.get(&button) } else { self.released.get(&button) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The original's letters set again give its released buttons; the
    /// port's labels are there in both looks.
    #[test]
    fn the_letters_set_the_originals_buttons_again() {
        let Ok(data) = harry_data::pack::read(crate::BUNDLED) else { return };
        let clut = harry_data::clut8();
        let letters = letters(&data, &clut);
        let have: String = {
            let mut v: Vec<char> = letters.keys().copied().collect();
            v.sort();
            v.into_iter().collect()
        };
        assert_eq!(have, "ACDEGILMNOPQRSTUVW");
        let faces = Faces::new(&data);
        for b in [Button::Levels, Button::Timeline] {
            let (r, p) = (faces.get(b, false).unwrap(), faces.get(b, true).unwrap());
            assert_eq!((r.width, r.height, p.width, p.height), (WIDTH, HEIGHT, WIDTH, HEIGHT));
            // pressed is brighter
            let light = |i: &Image| i.pixels.iter().map(|p| clut[p.unwrap() as usize][1] as u32).sum::<u32>();
            assert!(light(p) > light(r) * 3 / 2, "{b:?}");
        }
        if let Ok(dir) = std::env::var("HARRY_SCENE_DUMP") {
            let mut c = crate::render::Canvas::new(WIDTH * 2, HEIGHT * 2, 255);
            for (k, b) in [Button::Levels, Button::Timeline].into_iter().enumerate() {
                c.draw_picture(faces.get(b, false).unwrap(), 0, k * HEIGHT);
                c.draw_picture(faces.get(b, true).unwrap(), WIDTH, k * HEIGHT);
            }
            let mut rgb = vec![0; c.width * c.height * 3];
            c.to_rgb24(&clut, &mut rgb);
            crate::render::write_bmp(&std::path::Path::new(&dir).join("buttons.bmp"), c.width, c.height, &rgb).unwrap();
        }
    }
}
