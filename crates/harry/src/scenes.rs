//! The sequences between the game's frames, as the original runs them in
//! ticks of 1/60 s while the game loop waits: gamma fades, the end of a
//! level (`EndLevelEffect`), scrolled story pictures (`ScrollPlot`), a
//! level's title card (`IntroLevel`), the end of the world (`Win`) and the
//! start-up screens (`main`: the Ambrosia logo, the loading screen).
//! They draw on a copy of the screen that stays between steps, as the
//! original draws on the window.

use std::collections::VecDeque;

use harry_data::{GameData, Image};

use crate::render::Canvas;

/// The game area (`DAT_1006748c`): (16, 16) – (464, 464).
const AREA: (i32, i32, i32, i32) = (16, 16, 448, 448);
const BLACK: u8 = 255;

/// One step of a sequence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// `GammaFadeOut(n)` / `GammaFadeIn(n)`: to black in steps of (256 / n)
    /// / 2 per tick, back in steps of 256 / n; nothing when already there.
    FadeOut(i16),
    FadeIn(i16),
    /// `EndLevelEffect`: black squares grow over the game area.
    EndLevel,
    /// `ScrollPlot(pict)`: the picture scrolls up through the game area.
    Scroll(i16),
    /// The game area black (`PaintRect` in black).
    Black,
    /// The whole screen black.
    BlackScreen,
    /// A level's title card (`IntroLevel`): its picture centred across the
    /// game area, 16 px too high (the original adds the area's offset only
    /// horizontally); without one (id 0, or not in the world) the level's
    /// name and number (`Card`).
    Title { pict: i16, name: String, number: i16 },
    /// A picture at its own frame (`FUN_1005dacc` mode 0), on the whole
    /// screen; the panel's texts are gone.
    Whole(i16),
    /// `Delay` or a wait: this many ticks.
    Wait(u32),
    /// `SetMusic(id)`: the tune from its start (silent while faded out).
    Music(i16),
    /// `FadeMusic(in, ticks)`: the music fades out (or in) in 24 steps of
    /// `ticks`, and the sequence waits for it; nothing when it is already
    /// out (in).
    FadeMusic { out: bool, ticks: u16 },
    /// A `Harry Titles` picture centred on the black screen (the SAT
    /// backdrop, `FUN_1005dacc` mode 2: the Ambrosia logo).
    Centred(i16),
    /// A `Harry Titles` picture on the whole screen at its own frame
    /// (`DrawPICTToBackScreen`: the loading screen).
    Titles(i16),
    /// The loading screen's progress bar (`Update3DProgBar`) filling over
    /// this many ticks.
    Loading(u32),
}

/// What a sequence asks of the music player.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MusicCommand {
    Play(i16),
    Fade { out: bool, ticks: u16 },
}

/// What a running step remembers.
enum Running {
    Fade { out: bool, level: i32, step: i32 },
    EndLevel(Box<[[i16; 14]; 14]>),
    Scroll { pict: i16, top: i32, n: i32, cooldown: i16, wait: u32, asked: bool },
    Wait(u32),
    Loading { tick: u32, ticks: u32 },
}

/// `IntroLevel`'s card for a level without a title picture: its name and
/// number, drawn by `card_lines` (it needs the fonts' widths).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Card {
    pub name: String,
    pub number: i16,
}

pub struct Scenes {
    /// The screen being drawn on.
    pub image: Canvas,
    /// The name card shown on `image`, until the game area is painted over.
    pub card: Option<Card>,
    /// How dark the screen is: 0 (as drawn) … 256 (black).
    pub dark: i32,
    /// The panel's texts are shown (not after a whole-screen picture).
    pub texts: bool,
    steps: VecDeque<Step>,
    running: Option<Running>,
    /// What follows on other screens, in turn (a new game's start after a
    /// death or the win, the menu after a story): each its screen, its
    /// steps and whether the panel's texts show on it.
    pub then: VecDeque<(Canvas, Vec<Step>, bool)>,
    /// The music is faded out (`DAT_10072711`); kept by the caller.
    pub music_faded: bool,
    /// Music commands for the caller to pass on.
    pub music: Vec<MusicCommand>,
    /// A key or click ends the first screen's steps (the start-up screens):
    /// see `skip`.
    pub skippable: bool,
}

impl Scenes {
    /// A sequence over `image`; `faded` if the screen is black already.
    pub fn new(image: Canvas, faded: bool, steps: Vec<Step>) -> Scenes {
        Scenes {
            image,
            card: None,
            dark: if faded { 256 } else { 0 },
            texts: true,
            steps: steps.into(),
            running: None,
            then: VecDeque::new(),
            music_faded: false,
            music: Vec::new(),
            skippable: false,
        }
    }

    /// A key or click during the start-up screens: their steps end at once
    /// (the music they start still starts), the screen black, and what
    /// follows (the menu) comes.
    pub fn skip(&mut self) {
        if !self.skippable {
            return;
        }
        self.skippable = false;
        for step in self.steps.drain(..) {
            if let Step::Music(id) = step {
                self.music.push(MusicCommand::Play(id));
            }
        }
        self.running = None;
        self.dark = 256;
    }

    pub fn done(&self) -> bool {
        self.running.is_none() && self.steps.is_empty() && self.then.is_empty()
    }

    /// One tick (1/60 s). `pressed`: a key or the mouse button was pressed
    /// since the last tick. A press during a scrolled picture ends it once
    /// 8 of its steps are shown (the original ends it on any key held down
    /// then, also one held since before; NOTES.md, "Port improvements").
    pub fn tick(&mut self, data: &GameData, pressed: bool) {
        loop {
            if self.running.is_none() {
                if self.steps.is_empty()
                    && let Some((image, steps, texts)) = self.then.pop_front()
                {
                    self.image = image;
                    self.card = None;
                    self.texts = texts;
                    self.steps = steps.into();
                    self.skippable = false;
                }
                let Some(step) = self.steps.pop_front() else { return };
                if !self.begin(step, data) {
                    continue;
                }
            }
            break;
        }
        let finished = match self.running.as_mut() {
            Some(Running::Fade { out, level, step }) => {
                // a tick per level 0, step, … up to 256; then at once the end
                *level += *step;
                let end = *level + *step > 256;
                let l = if end { 256 } else { *level };
                self.dark = if *out { l } else { 256 - l };
                end
            }
            Some(Running::EndLevel(cells)) => {
                for c in cells.iter_mut().flatten() {
                    if *c < 17 {
                        *c += 1;
                    }
                }
                for (row, line) in cells.iter().enumerate() {
                    for (col, &c) in line.iter().enumerate() {
                        if 0 < c && c < 17 {
                            let (h, v, c) = (col as i32 * 32 + 32, row as i32 * 32 + 32, i32::from(c));
                            self.image.frame_rect(h - c, v - c, h + c, v + c, BLACK);
                        }
                    }
                }
                cells.iter().flatten().all(|&c| c == 17)
            }
            Some(Running::Scroll { pict, top, n, cooldown, wait, asked }) => {
                *asked |= pressed;
                if *wait > 0 {
                    *wait -= 1;
                    false
                } else {
                    let Some(p) = data.world_pictures.get(pict) else { return };
                    *top += 1;
                    scroll_copy(&mut self.image, p, *top);
                    if *cooldown > 0 {
                        *cooldown -= 1;
                    }
                    *n += 1;
                    *wait = 3;
                    let end = *n > p.height as i32 + 448 || (*asked && *cooldown == 0);
                    if end {
                        self.image.fill(AREA.0, AREA.1, AREA.2, AREA.3, BLACK);
                    }
                    end
                }
            }
            Some(Running::Wait(t)) => {
                *t = t.saturating_sub(1);
                *t == 0
            }
            Some(Running::Loading { tick, ticks }) => {
                *tick += 1;
                let progress = (i64::from(*tick) * 0x10000 / i64::from(*ticks)) as i32;
                progress_bar(&mut self.image, progress);
                *tick >= *ticks
            }
            None => false,
        };
        if finished {
            self.running = None;
        }
    }

    /// Start a step; false if it is done at once.
    fn begin(&mut self, step: Step, data: &GameData) -> bool {
        // anything drawn over the game area covers the name card
        if matches!(step, Step::EndLevel | Step::Scroll(_) | Step::Black | Step::BlackScreen | Step::Title { .. } | Step::Whole(_)) {
            self.card = None;
        }
        self.running = match step {
            Step::FadeOut(n) | Step::FadeIn(n) => {
                let out = matches!(step, Step::FadeOut(_));
                // the fades do nothing when the screen is already there
                if out == (self.dark >= 256) {
                    return false;
                }
                let step = if out { (256 / i32::from(n)) >> 1 } else { 256 / i32::from(n) };
                Some(Running::Fade { out, level: -step, step: step.max(1) })
            }
            Step::EndLevel => {
                // the top half row by row from the top left, the bottom
                // half from the bottom right, one square a tick
                let mut cells = [[0i16; 14]; 14];
                for (row, line) in cells.iter_mut().enumerate().take(7) {
                    for (col, c) in line.iter_mut().enumerate() {
                        *c = -(row as i16 * 14) - col as i16;
                    }
                }
                let mut n = 0;
                for row in (7..14).rev() {
                    for col in (0..14).rev() {
                        cells[row][col] = n;
                        n -= 1;
                    }
                }
                Some(Running::EndLevel(Box::new(cells)))
            }
            Step::Scroll(pict) => {
                if !data.world_pictures.contains_key(&pict) {
                    return false;
                }
                Some(Running::Scroll { pict, top: -448, n: 0, cooldown: 8, wait: 0, asked: false })
            }
            Step::Black => {
                self.image.fill(AREA.0, AREA.1, AREA.2, AREA.3, BLACK);
                return false;
            }
            Step::BlackScreen => {
                let (w, h) = (self.image.width as i32, self.image.height as i32);
                self.image.fill(0, 0, w, h, BLACK);
                return false;
            }
            Step::Title { pict, name, number } => {
                // `GetPicture` gives none for id 0 or a picture the world
                // lacks (the pack holds no picture 0)
                match data.world_pictures.get(&pict) {
                    Some(p) => {
                        let x = ((448 - p.width as i32) >> 1) + 16;
                        let y = (448 - p.height as i32) >> 1;
                        self.image.draw_icon(p, x, y);
                    }
                    None => self.card = Some(Card { name, number }),
                }
                return false;
            }
            Step::Whole(pict) => {
                if let Some(p) = data.world_pictures.get(&pict) {
                    self.image.draw_icon(p, 0, 0);
                    self.texts = false;
                }
                return false;
            }
            Step::Wait(t) => {
                if t == 0 {
                    return false;
                }
                Some(Running::Wait(t))
            }
            Step::Centred(pict) => {
                let (w, h) = (self.image.width as i32, self.image.height as i32);
                self.image.fill(0, 0, w, h, BLACK);
                if let Some(p) = data.pictures.get(&pict) {
                    // centred, odd halves rounded down
                    self.image.draw_icon(p, (w - p.width as i32) >> 1, (h - p.height as i32) >> 1);
                }
                self.texts = false;
                return false;
            }
            Step::Titles(pict) => {
                if let Some(p) = data.pictures.get(&pict) {
                    self.image.draw_icon(p, 0, 0);
                }
                self.texts = false;
                return false;
            }
            Step::Loading(ticks) => {
                if ticks == 0 {
                    return false;
                }
                Some(Running::Loading { tick: 0, ticks })
            }
            Step::Music(id) => {
                self.music.push(MusicCommand::Play(id));
                return false;
            }
            Step::FadeMusic { out, ticks } => {
                if out == self.music_faded {
                    return false;
                }
                self.music_faded = out;
                self.music.push(MusicCommand::Fade { out, ticks });
                Some(Running::Wait(24 * u32::from(ticks.max(1))))
            }
        };
        true
    }
}

/// The loading screen's progress bar (`Init3DProgBar(205, 423, 228)`).
const BAR: (i32, i32, i32) = (205, 423, 228);

/// `SetColorPerc`'s colours (percent of full red, green, blue) on the
/// screen: the nearest of clut 8, as QuickDraw draws an RGB colour in 8 bits.
fn screen_colour(r: u32, g: u32, b: u32) -> u8 {
    let level = |p: u32| (p * 0xFFFF / 100) as u16;
    screen_index([level(r), level(g), level(b)])
}

/// An RGB colour (16-bit components) on the screen: the index of clut 8
/// QuickDraw draws it with in 8 bits (`RGBForeColor`).
fn screen_index(rgb: [u16; 3]) -> u8 {
    use std::sync::OnceLock;
    static ITABLE: OnceLock<Vec<u8>> = OnceLock::new();
    let itable = ITABLE.get_or_init(|| harry_core::tint::inverse_table(&harry_data::clut8()));
    harry_core::tint::color2index(itable, rgb)
}

/// `IntroLevel` without a title picture: the level's name in Helvetica 27
/// bold (`RGBForeColor` FA00 7D00 0000) centred across the game area on
/// the baseline 249, two lines (5DC0 grey) as long as the name at 221 and
/// 222, and "L  E  V  E  L" (data section 0x10067988) at (203, 215) and the
/// number at (271, 215) in Helvetica 11 (9C40 grey). The lines are drawn
/// into `image`, the texts returned (drawn at the window's resolution like
/// the port's other texts).
pub fn card_lines(card: &Card, fonts: &crate::text::Fonts, image: &mut Canvas) -> Vec<crate::text::Line> {
    use crate::text::{Face, Line};
    let rgb = |c: u16| {
        let i = screen_index([c, c, c]);
        harry_data::clut8()[i as usize]
    };
    let orange = harry_data::clut8()[screen_index([0xFA00, 0x7D00, 0]) as usize];
    // `StringWidth` is whole pixels; the original halves 448 − width
    // rounding towards 0 (a name wider than the area starts left of it)
    let width = fonts.width(Face::HelveticaBold, 27.0, &card.name).round() as i32;
    let x = (448 - width) / 2 + 16;
    // `Line(width, 0)` with a 1 × 1 pen: width + 1 pixels
    let grey = screen_index([0x5DC0; 3]);
    for y in [221, 222] {
        image.fill(x, y, width + 1, 1, grey);
    }
    let line = |x: i32, baseline: f32, size: f32, face: Face, color: [u8; 3], text: String| Line { x: x as f32, baseline, size, face, color, text };
    vec![
        line(x, 249.0, 27.0, Face::HelveticaBold, orange, card.name.clone()),
        line(203, 215.0, 11.0, Face::Helvetica, rgb(0x9C40), "L  E  V  E  L".into()),
        line(271, 215.0, 11.0, Face::Helvetica, rgb(0x9C40), card.number.to_string()),
    ]
}

/// `Update3DProgBar(progress)` (0 … 0x10000) drawn whole: the filled part
/// (`filled` = progress × width >> 16 pixels) as a blue tube - shaded
/// rows, a lit left edge, a dark right end - then a black line and two grey
/// ones of shadow; below 9 pixels only a flat blue block. The original
/// draws each step over the last; as the bar only grows, drawing the
/// latest state alone gives the same picture (checked against SheepShaver:
/// the same pixels, row for row).
pub fn progress_bar(c: &mut Canvas, progress: i32) {
    let (left, top, width) = BAR;
    let filled = (progress.min(0x10000) * width) >> 16;
    // the shades, dark to light: 0 black … 6 white
    let shade = [(0, 0, 0), (0, 0, 55), (19, 19, 61), (39, 39, 81), (61, 61, 100), (81, 81, 100), (100, 100, 100)].map(|(r, g, b)| screen_colour(r, g, b));
    let vline = |c: &mut Canvas, x: i32, from: i32, to: i32, colour: u8| (from..=to).for_each(|y| c.set(x, top + y, colour));
    if filled < 9 {
        c.fill(left, top, filled + 1, 9, screen_colour(40, 40, 80));
    } else {
        // the left edge (drawn a pixel too long into the back buffer, but
        // only the bar's 9 rows reach the screen)
        vline(c, left, 0, 8, shade[3]);
        for (row, s) in [4, 5, 6, 6, 6, 5, 4, 3, 2].into_iter().enumerate() {
            c.set(left + 1, top + row as i32, shade[s]);
        }
        for (row, s) in [3, 4, 5, 6, 5, 4, 3, 2, 1].into_iter().enumerate() {
            c.fill(left + 2, top + row as i32, filled - 4, 1, shade[s]);
        }
        // the right end
        c.set(left + filled - 2, top, shade[3]);
        vline(c, left + filled - 2, 1, 7, shade[2]);
        c.set(left + filled - 2, top + 8, shade[1]);
        vline(c, left + filled - 1, 0, 8, shade[1]);
    }
    vline(c, left + filled, 0, 8, shade[0]);
    if width - filled > 2 {
        vline(c, left + filled + 1, 0, 8, screen_colour(32, 32, 32));
    }
    if width - filled > 3 {
        vline(c, left + filled + 2, 0, 8, screen_colour(55, 55, 55));
    }
}

/// The start-up screens (`main`): the Ambrosia logo fades in on black, the
/// menu's music starts (`SetMusic(600)`, which the main menu then leaves
/// playing), the loading screen fades in and its bar fills, then all fades
/// out for the menu. The original shows each as long as its loading takes;
/// the port waits a fixed time (`LOGO_TICKS`, `LOADING_TICKS`).
pub fn start_up() -> Vec<Step> {
    vec![
        Step::Centred(131),
        Step::FadeIn(8),
        Step::Music(600),
        Step::Wait(LOGO_TICKS),
        Step::FadeOut(8),
        Step::Titles(128),
        Step::FadeIn(8),
        Step::Loading(LOADING_TICKS),
        Step::Wait(30),
        Step::FadeOut(8),
    ]
}

/// How long the logo stands (2 s) and the bar takes to fill (1.5 s).
pub const LOGO_TICKS: u32 = 120;
pub const LOADING_TICKS: u32 = 90;

/// One step of `ScrollPlot`: rows `top` … `top` + 448 of the picture (400
/// wide) to (40, 16) – (440, 464); rows outside the picture are not drawn,
/// so the screen keeps what it had there.
fn scroll_copy(c: &mut Canvas, p: &Image, top: i32) {
    let (from, to) = (top.max(0), (top + 448).min(p.height as i32));
    for row in from..to {
        let y = 16 + row - top;
        for x in 0..400.min(p.width) {
            if let Some(px) = p.get(x, row as usize) {
                c.set(40 + x as i32, y, px);
            }
        }
    }
}

/// The steps of `IntroLevel` for a level: fade out, the game area black,
/// the title card (its picture, info #8, or its name), fade in, a second's
/// wait.
pub fn intro_level(level: &harry_core::Level, fade_music: bool) -> Vec<Step> {
    let mut s = vec![Step::FadeOut(8), Step::Black];
    s.push(Step::Title { pict: level.info[8], name: level.name.clone(), number: level.number });
    s.push(Step::FadeIn(8));
    // for any level but the world's first the music fades out here
    if fade_music {
        s.push(Step::FadeMusic { out: true, ticks: 2 });
    }
    s.push(Step::Wait(60));
    s
}

/// `ScrollPlot(pict, music)`: with music (the world's scroll music, if it
/// has one) the music changes to it around the picture.
fn scroll_plot(pict: i16, music: i16) -> Vec<Step> {
    if music == 0 {
        return vec![Step::Scroll(pict)];
    }
    vec![
        Step::FadeMusic { out: true, ticks: 2 },
        Step::Music(music),
        Step::FadeMusic { out: false, ticks: 2 },
        Step::Scroll(pict),
        Step::FadeMusic { out: true, ticks: 2 },
    ]
}

/// The level's music fading in, as `GameLoop` and `UpLevel` start it.
fn level_music(level: &harry_core::Level) -> [Step; 2] {
    [Step::Music(level.music), Step::FadeMusic { out: false, ticks: 2 }]
}

/// Continue and rewind (the port's): from the game as it was left, its
/// level's music and a fade in - no title card, no story.
pub fn resume(level: &harry_core::Level) -> Vec<Step> {
    let mut s = vec![Step::FadeMusic { out: true, ticks: 2 }];
    s.extend(level_music(level));
    s.push(Step::FadeIn(8));
    s
}

/// A death (the Ouro ports' rule 1: no game over): `EndLevelEffect`,
/// then the level again from its start or the last copier, with its
/// title card but not its story.
pub fn after_death(level: &harry_core::Level, world: &harry_data::WorldInfo) -> Vec<Step> {
    let mut s = vec![Step::EndLevel];
    s.extend(game_start(level, false, world));
    s
}

/// `GameLoop`'s start: the music fades out; with `intro` and a story
/// picture before the level (info #6), it scrolls between fades; then
/// `IntroLevel` and the level's music.
pub fn game_start(level: &harry_core::Level, intro: bool, world: &harry_data::WorldInfo) -> Vec<Step> {
    let mut s = vec![Step::FadeMusic { out: true, ticks: 4 }];
    if intro && level.info[6] != 0 {
        s.push(Step::FadeIn(8));
        s.extend(scroll_plot(level.info[6], world.scroll_music));
        s.push(Step::FadeOut(8));
    }
    s.extend(intro_level(level, level.number != world.first_level));
    s.extend(level_music(level));
    s
}

/// `UpLevel` to the next level: the old level's story picture after it
/// (info #5), the game area black, the new level's `IntroLevel`, then its
/// story picture before it (info #6) - after the title card here, unlike
/// at `GameLoop`'s start - and its music.
pub fn up_level(old: &harry_core::Level, new: &harry_core::Level, world: &harry_data::WorldInfo) -> Vec<Step> {
    let mut s = vec![Step::EndLevel];
    if old.info[5] != 0 {
        s.extend(scroll_plot(old.info[5], world.scroll_music));
    }
    s.push(Step::Black);
    s.extend(intro_level(new, new.number != world.first_level));
    if new.info[6] != 0 {
        s.push(Step::Black);
        s.extend(scroll_plot(new.info[6], world.scroll_music));
    }
    s.extend(level_music(new));
    s
}

/// `UpLevel` past the last level: `EndLevelEffect`, then `Win`.
pub fn win(world: &harry_data::WorldInfo) -> Vec<Step> {
    let mut s = vec![Step::EndLevel];
    s.extend(ending(world));
    s
}

/// A story picture played on its own (the port's level selection and
/// menu): scrolled with the world's scroll music, as `ScrollPlot` plays it
/// between levels.
pub fn story(pict: i16, world: &harry_data::WorldInfo) -> Vec<Step> {
    scroll_plot(pict, world.scroll_music)
}

/// `Win`: the win music, the world's picture scrolled (without its scroll
/// music), a long fade out, its win picture on the whole screen for its
/// seconds, the music and the screen fade out.
pub fn ending(world: &harry_data::WorldInfo) -> Vec<Step> {
    let mut s = Vec::new();
    if world.win_music != 0 {
        s.extend([
            Step::FadeMusic { out: true, ticks: 6 },
            Step::Music(world.win_music),
            Step::FadeMusic { out: false, ticks: 6 },
        ]);
    }
    if world.win_scroll != 0 {
        s.push(Step::Scroll(world.win_scroll));
    }
    s.push(Step::FadeOut(75));
    if world.win_show != 0 {
        s.extend([
            Step::BlackScreen,
            Step::Whole(world.win_show),
            Step::FadeIn(75),
            Step::Wait(world.win_seconds.max(0) as u32 * 60),
            Step::FadeMusic { out: true, ticks: 6 },
            Step::FadeOut(75),
        ]);
    }
    s
}

/// The main menu after a game (`NewGame`'s end): the menu's music fades in.
pub fn menu_music() -> [Step; 2] {
    [Step::Music(600), Step::FadeMusic { out: false, ticks: 2 }]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pack() -> Option<GameData> {
        harry_data::pack::read(crate::BUNDLED).ok()
    }

    /// Run to the end; the ticks it took. With HARRY_SCENE_DUMP=<dir> a
    /// picture every `every` ticks.
    /// `press_at`: a key pressed at that tick.
    fn run(data: &GameData, sc: &mut Scenes, press_at: Option<u32>, name: &str, every: u32) -> u32 {
        let dump = std::env::var("HARRY_SCENE_DUMP").ok();
        let mut t = 0;
        while !sc.done() {
            sc.tick(data, press_at == Some(t));
            t += 1;
            if let Some(d) = &dump
                && t % every == 0
            {
                let mut rgb = vec![0; sc.image.width * sc.image.height * 3];
                sc.image.to_rgb24(&harry_data::clut8(), &mut rgb);
                let path = std::path::Path::new(d).join(format!("{name}_{t:05}.bmp"));
                crate::render::write_bmp(&path, sc.image.width, sc.image.height, &rgb).unwrap();
            }
            assert!(t < 100_000, "{name} does not end");
        }
        t
    }

    fn screen() -> Canvas {
        Canvas::new(640, 480, 0)
    }

    #[test]
    fn the_end_of_a_level_blackens_the_area_in_114_ticks() {
        let Some(data) = pack() else { return };
        let mut sc = Scenes::new(screen(), false, vec![Step::EndLevel]);
        assert_eq!(run(&data, &mut sc, None, "endlevel", 10), 114);
        for y in 16..464 {
            for x in 16..464 {
                assert_eq!(sc.image.pixels[y * 640 + x], BLACK, "({x}, {y})");
            }
        }
        assert_eq!(sc.image.pixels[15 * 640 + 15], 0);
    }

    #[test]
    fn the_story_scrolls_four_ticks_a_row_and_a_key_ends_it() {
        let Some(data) = pack() else { return };
        // level 1: the story (PICT 200, 993 rows) between fades, the title
        let steps = game_start(&data.levels[0], true, &data.world);
        assert_eq!(steps[1..3], [Step::FadeIn(8), Step::FadeMusic { out: true, ticks: 2 }]);
        assert!(steps.contains(&Step::Music(620)) && steps.contains(&Step::Scroll(200)));
        assert_eq!(steps[steps.len() - 2..], [Step::Music(601), Step::FadeMusic { out: false, ticks: 2 }]);
        let mut sc = Scenes::new(screen(), true, vec![Step::Scroll(200)]);
        assert_eq!(run(&data, &mut sc, None, "scroll", 400), (993 + 449) * 4 - 3);
        // a key pressed at once: it ends with the 8th row
        let mut sc = Scenes::new(screen(), true, vec![Step::Scroll(200)]);
        assert_eq!(run(&data, &mut sc, Some(0), "scroll_skip", 1000), 7 * 4 + 1);
        assert_eq!(sc.image.pixels[100 * 640 + 100], BLACK);
        // later: with the next row
        let mut sc = Scenes::new(screen(), true, vec![Step::Scroll(200)]);
        assert_eq!(run(&data, &mut sc, Some(101), "scroll_skip", 1000), 26 * 4 + 1);
        // a press before the picture (during the squares) does not count
        let mut sc = Scenes::new(screen(), true, vec![Step::EndLevel, Step::Scroll(200)]);
        assert_eq!(run(&data, &mut sc, Some(50), "scroll_skip", 1000), 114 + (993 + 449) * 4 - 3);
    }

    #[test]
    fn a_level_without_a_title_picture_shows_its_name() {
        let Some(data) = pack() else { return };
        // no picture (0), or one the world lacks: the name card, as long
        // as nothing paints the game area
        for pict in [0, 9999] {
            let mut level = data.levels[14].clone();
            level.info[8] = pict;
            let mut sc = Scenes::new(screen(), false, intro_level(&level, false));
            assert_eq!(run(&data, &mut sc, None, "card", 5), 17 + 9 + 60);
            assert_eq!(sc.card, Some(Card { name: "Confrontation".into(), number: 15 }), "picture {pict}");
        }
        let mut sc = Scenes::new(screen(), false, vec![Step::Title { pict: 0, name: "A".into(), number: 1 }, Step::Black]);
        run(&data, &mut sc, None, "card", 5);
        assert_eq!(sc.card, None, "painted over");

        // the lines under the texts: as long as the name, at 221 and 222
        let fonts = crate::text::Fonts::load();
        let card = Card { name: "Confrontation\r".into(), number: 15 };
        let mut image = screen();
        image.fill(0, 0, 640, 480, BLACK);
        let lines = card_lines(&card, &fonts, &mut image);
        let width = fonts.width(crate::text::Face::HelveticaBold, 27.0, "Confrontation").round() as i32;
        let x = (448 - width) / 2 + 16;
        let grey = screen_index([0x5DC0; 3]);
        assert_eq!(harry_data::clut8()[grey as usize], [0x55; 3]);
        for y in [220, 221, 222, 223] {
            let row: Vec<i32> = (0..640).filter(|&xx| image.pixels[y * 640 + xx as usize] == grey).collect();
            let want: Vec<i32> = if y == 221 || y == 222 { (x..=x + width).collect() } else { Vec::new() };
            assert_eq!(row, want, "row {y}");
        }
        let at: Vec<(f32, f32, &str, [u8; 3])> = lines.iter().map(|l| (l.x, l.baseline, l.text.as_str(), l.color)).collect();
        assert_eq!(at, [
            (x as f32, 249.0, "Confrontation\r", [0xFF, 0x66, 0x00]),
            (203.0, 215.0, "L  E  V  E  L", [0x99; 3]),
            (271.0, 215.0, "15", [0x99; 3]),
        ]);
        eprintln!("Confrontation: {width} px wide (systemless: 177)");
    }

    #[test]
    fn a_title_card_fades_in_and_waits_a_second() {
        let Some(data) = pack() else { return };
        let mut level = data.levels[0].clone();
        level.info[8] = 301;
        let mut sc = Scenes::new(screen(), false, intro_level(&level, false));
        // fade out 16 + 1 ticks, fade in 8 + 1, wait 60
        assert_eq!(run(&data, &mut sc, None, "title", 5), 17 + 9 + 60);
        assert_eq!(sc.dark, 0);
        // PICT 301 (307 × 49) at ((448 − 307) / 2 + 16, (448 − 49) / 2)
        let p = &data.world_pictures[&301];
        let (x, y) = (86, 199);
        for yy in 0..p.height {
            for xx in 0..p.width {
                assert_eq!(Some(sc.image.pixels[(y + yy) * 640 + x + xx]), p.get(xx, yy));
            }
        }
    }

    #[test]
    fn the_win_shows_its_picture_for_twelve_seconds() {
        let Some(data) = pack() else { return };
        let w = &data.world;
        assert_eq!((w.win_scroll, w.win_show, w.win_seconds), (209, 400, 12));
        let mut sc = Scenes::new(screen(), false, win(w));
        let t = run(&data, &mut sc, None, "win", 600);
        // the squares, the music's fades (24 · 6 ticks each, the first a no-op
        // while the music plays), the scroll, three screen fades of 75 (257,
        // 86, 257 ticks), 12 s
        assert_eq!(t, 114 + 144 + 144 + (530 + 449) * 4 - 3 + 257 + 86 + 720 + 144 + 257);
        assert!(!sc.texts);
        assert_eq!(sc.dark, 256);
    }
}
