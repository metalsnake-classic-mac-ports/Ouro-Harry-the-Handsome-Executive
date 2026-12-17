//! The main menu (`MainMenu`, `DrawMainMenu`): PICT 130 on the whole
//! screen, six buttons on the right (pressed: PICT 4901–4906, released:
//! 4911–4916) taken with the mouse (`TrackClickOnCommandButton`) or a
//! key: N new game, O / R continue, I instructions, P options, C
//! credits, Q quit; X a message. The port: C (and R) continue, O and P
//! options, the credits by the mouse or the arrows only. Instructions (PICT 132) replace the
//! left part of the screen; the credits (`FUN_10055f90`: DLOG 600, PICT
//! 4804 with PICT 4803 scrolling in it) are a window over the menu.
//!
//! The port's entries (the Ouro ports' rules 3 and 5) are buttons among
//! the original's, in their look (`crate::buttons`): LEVELS (the level
//! selection, also L) after CONTINUE GAME, WORLDS (Episode 1 and the
//! custom worlds added, also W; `crate::worlds`), TIMELINE (the kept game's
//! snapshots, also T) when there are any; the buttons move closer to fit
//! the panel. CONTINUE GAME plays on the kept game. Besides the mouse and
//! the letters, the arrows choose a button (drawn lit) and Return or Space
//! takes it.
//!
//! Also the boxes the port shows instead of the original's message
//! dialogs.

use harry_core::sound::{Channel, RATE, SoundEvent};
use harry_data::GameData;

use crate::buttons::{Button, Faces};
use crate::render::Canvas;
use crate::text::{Face, Fonts, Line};

const BLACK: u8 = 255;
const WHITE: u8 = 0;

/// Button sounds (`_DAT_10065b4c` / `…48`): pressed, released; `snd`
/// 199 after more than 9 presses in one drag; 206 for the X message.
const PRESS: i16 = 4803;
const RELEASE: i16 = 4804;
const FIDGET: i16 = 199;
const MESSAGE_SOUND: i16 = 206;

/// The buttons as `TrackClickOnCommandButton` draws them: x 492 – 603,
/// the original's six 31 px apart from y 44 (to 226). `MainMenu` hits a
/// click 1 px smaller to the right and bottom. More buttons move closer,
/// centred on the original's column, within the panel's black.
const LEFT: i32 = 492;
const RIGHT: i32 = 603;
const FIRST_TOP: i32 = 44;
const STEP: i32 = 31;
const CENTRE: i32 = FIRST_TOP + (5 * STEP + crate::buttons::HEIGHT as i32) / 2;
/// The panel's black that the buttons may use (above and below it the
/// panel's rounded corners reach in at the right).
const PANEL: (i32, i32) = (39, 236);

/// The X message (`ReportDialog`).
const X_MESSAGE: &str =
    "But Mr. Horrible says, \u{201c}I don't mind, the thing that bothers me is \u{2014} someone keeps moving my chair.\u{201d}";

/// What the menu asks of the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    NewGame,
    Continue,
    Options,
    Quit,
    /// The level selection (the LEVELS button, or L)
    Levels,
    /// The kept game's snapshots
    Timeline,
    /// The worlds (the WORLDS button, or W)
    Worlds,
}


/// The credits window: DLOG 600 (200 × 285, centred on the screen), PICT
/// 4804 at its top left, PICT 4803 (136 wide) moving up through (34, 120)
/// – (170, 270) a row every 3 ticks, from below and over again.
struct Credits {
    step: i32,
    wait: u32,
}

const CREDITS_SIZE: (i32, i32) = (200, 285);
const CREDITS_AT: (i32, i32) = ((640 - CREDITS_SIZE.0) / 2, (480 - CREDITS_SIZE.1) / 2);
const CREDITS_CLIP: (i32, i32, i32, i32) = (34, 120, 170, 270);

pub struct Menu {
    /// The instructions are shown on the left.
    pub instructions: bool,
    /// The button drawn pressed (an index into `buttons()`).
    pressed: Option<usize>,
    /// The button the arrows chose (drawn lit); none for the mouse.
    chosen: Option<usize>,
    /// A key took this button: the action after 10 ticks.
    key_press: Option<(usize, u32)>,
    /// The mouse went down on this button; how often it went in.
    tracking: Option<(usize, u32)>,
    credits: Option<Credits>,
    /// A message box over the menu.
    pub message: Option<String>,
    /// Ticks before X shows its message again.
    x_wait: u32,
    /// Sounds to play.
    pub sounds: Vec<SoundEvent>,
    /// A game is kept (Continue), with snapshots (Timeline).
    pub kept: bool,
    pub snapshots: bool,
    /// The buttons' pictures, made when first drawn.
    faces: std::cell::OnceCell<Box<Faces>>,
}

fn play(id: i16) -> SoundEvent {
    SoundEvent::Play { id, left: 0x55, right: 0x55, rate: RATE, channel: Channel::Effect, handle: 0 }
}


impl Default for Menu {
    fn default() -> Self {
        Menu::new()
    }
}

impl Menu {
    pub fn new() -> Menu {
        Menu {
            instructions: false,
            pressed: None,
            chosen: None,
            key_press: None,
            tracking: None,
            credits: None,
            message: None,
            x_wait: 0,
            sounds: Vec::new(),
            kept: false,
            snapshots: false,
            faces: std::cell::OnceCell::new(),
        }
    }

    /// The buttons from the top: the original's six with the port's.
    pub fn buttons(&self) -> Vec<Button> {
        let mut v = vec![Button::NewGame, Button::Continue, Button::Levels, Button::Worlds];
        if self.kept && self.snapshots {
            v.push(Button::Timeline);
        }
        v.extend([Button::Instructions, Button::Options, Button::Credits, Button::Quit]);
        v
    }

    /// The buttons' tops: 31 px apart as in the original while they fit,
    /// else closer, around the original's middle.
    pub fn tops(&self) -> Vec<i32> {
        let n = self.buttons().len() as i32;
        let height = crate::buttons::HEIGHT as i32;
        let step = STEP.min((PANEL.1 - PANEL.0 - height) / (n - 1).max(1));
        let first = (CENTRE - ((n - 1) * step + height) / 2).max(PANEL.0);
        (0..n).map(|k| first + k * step).collect()
    }

    fn button_at(&self, x: i32, y: i32, track: bool) -> Option<usize> {
        let (r, db) = if track { (RIGHT, 0) } else { (RIGHT - 1, 1) };
        let height = crate::buttons::HEIGHT as i32;
        self.tops().iter().position(|&t| (LEFT..r).contains(&x) && (t..t + height - db).contains(&y))
    }

    /// The buttons can be taken (not under the credits or a message).
    fn open(&self) -> bool {
        self.credits.is_none() && self.message.is_none() && self.key_press.is_none() && self.tracking.is_none()
    }

    /// A button taken by key: drawn pressed for 10 ticks, then its action.
    fn press_by_key(&mut self, k: usize) {
        self.pressed = Some(k);
        self.sounds.push(play(PRESS));
        self.key_press = Some((k, 10));
    }

    /// Arrows choose a button, Return or Space takes it.
    pub fn arrow(&mut self, key: ouro_ui::Key) -> Option<Action> {
        if !self.open() {
            return None;
        }
        let n = self.buttons().len();
        match key {
            ouro_ui::Key::Up => self.chosen = Some(self.chosen.map_or(n - 1, |k| (k + n - 1) % n)),
            ouro_ui::Key::Down => self.chosen = Some(self.chosen.map_or(0, |k| (k + 1) % n)),
            ouro_ui::Key::Home => self.chosen = Some(0),
            ouro_ui::Key::End => self.chosen = Some(n - 1),
            ouro_ui::Key::Accept | ouro_ui::Key::Toggle => {
                if let Some(k) = self.chosen {
                    self.press_by_key(k);
                }
            }
            _ => {}
        }
        None
    }

    pub fn credits_open(&self) -> bool {
        self.credits.is_some()
    }

    /// A key (a letter of the current layout, lower case; Escape and
    /// Return as '\x1b' and '\r') pressed.
    pub fn key(&mut self, c: char) -> Option<Action> {
        // a box or the credits close on any key (the port; the original's
        // credits close only with a click in them)
        if self.message.take().is_some() || self.credits.take().is_some() {
            return None;
        }
        if self.key_press.is_some() || self.tracking.is_some() {
            return None;
        }
        let button = match c {
            'n' => Button::NewGame,
            // the original: O / R continue, C credits
            'c' | 'r' => Button::Continue,
            'l' => Button::Levels,
            'w' => Button::Worlds,
            't' => Button::Timeline,
            'i' => Button::Instructions,
            'o' | 'p' => Button::Options,
            'q' => Button::Quit,
            'x' if self.x_wait == 0 => {
                self.x_wait = 30;
                self.sounds.push(play(MESSAGE_SOUND));
                self.message = Some(X_MESSAGE.to_string());
                return None;
            }
            _ => return None,
        };
        // (TIMELINE only when it is there)
        if let Some(k) = self.buttons().iter().position(|&b| b == button) {
            self.press_by_key(k);
        }
        None
    }

    pub fn mouse_down(&mut self, x: i32, y: i32) -> Option<Action> {
        if self.message.take().is_some() {
            return None;
        }
        if self.credits.is_some() {
            let (l, t) = CREDITS_AT;
            if (l..l + CREDITS_SIZE.0).contains(&x) && (t..t + CREDITS_SIZE.1).contains(&y) {
                self.credits = None;
            }
            return None;
        }
        self.chosen = None;
        if self.key_press.is_none()
            && let Some(b) = self.button_at(x, y, false)
        {
            self.tracking = Some((b, 1));
            self.pressed = Some(b);
            self.sounds.push(play(PRESS));
        }
        None
    }

    pub fn mouse_move(&mut self, x: i32, y: i32) {
        let Some((b, n)) = self.tracking else { return };
        let inside = self.button_at(x, y, true) == Some(b);
        if inside && self.pressed.is_none() {
            self.pressed = Some(b);
            self.sounds.push(play(PRESS));
            self.tracking = Some((b, n + 1));
        } else if !inside && self.pressed.is_some() {
            self.pressed = None;
            self.sounds.push(play(RELEASE));
            if n > 9 {
                self.sounds.push(play(FIDGET));
                self.tracking = Some((b, 0));
            }
        }
    }

    /// The mouse button released: the button's action if it is still on it.
    pub fn mouse_up(&mut self, x: i32, y: i32) -> Option<Action> {
        let (b, _) = self.tracking.take()?;
        self.pressed = None;
        (self.button_at(x, y, true) == Some(b)).then(|| self.press(b)).flatten()
    }

    fn press(&mut self, k: usize) -> Option<Action> {
        match self.buttons()[k] {
            Button::NewGame => Some(Action::NewGame),
            Button::Continue => Some(Action::Continue),
            Button::Levels => Some(Action::Levels),
            Button::Worlds => Some(Action::Worlds),
            Button::Timeline => Some(Action::Timeline),
            Button::Instructions => {
                self.instructions = true;
                None
            }
            // the port's options screen (the original: its preferences dialog)
            Button::Options => Some(Action::Options),
            Button::Credits => {
                self.credits = Some(Credits { step: 0, wait: 0 });
                None
            }
            Button::Quit => Some(Action::Quit),
        }
    }

    /// One tick (1/60 s).
    pub fn tick(&mut self, data: &GameData) -> Option<Action> {
        self.x_wait = self.x_wait.saturating_sub(1);
        if let Some(c) = &mut self.credits {
            if c.wait > 0 {
                c.wait -= 1;
            } else {
                let height = data.pictures.get(&4803).map_or(0, |p| p.height as i32);
                c.step += 1;
                if c.step >= height + 150 {
                    c.step = 0;
                }
                c.wait = 2;
            }
        }
        if let Some((b, t)) = &mut self.key_press {
            *t -= 1;
            if *t == 0 {
                let b = *b;
                self.key_press = None;
                self.pressed = None;
                return self.press(b);
            }
        }
        None
    }

    /// The menu screen and its texts.
    pub fn draw(&self, data: &GameData, fonts: &Fonts) -> (Canvas, Vec<Line>) {
        let mut c = Canvas::new(640, 480, BLACK);
        if let Some(p) = data.pictures.get(&130) {
            c.draw_picture(p, 0, 0);
        }
        if self.instructions {
            c.fill(16, 16, 448, 448, BLACK);
            if let Some(p) = data.pictures.get(&132) {
                c.draw_picture(p, 38, 41);
            }
        }
        // the buttons laid out again over the panel's black
        let faces = self.faces.get_or_init(|| Box::new(Faces::new(data)));
        c.fill(LEFT, PANEL.0, RIGHT - LEFT, PANEL.1 - PANEL.0, BLACK);
        for (k, (button, top)) in self.buttons().into_iter().zip(self.tops()).enumerate() {
            let lit = self.pressed == Some(k) || (self.pressed.is_none() && self.chosen == Some(k));
            if let Some(p) = faces.get(button, lit) {
                c.draw_picture(p, LEFT as usize, top as usize);
            }
        }
        let mut lines = Vec::new();
        if let Some(cr) = &self.credits {
            draw_credits(&mut c, data, cr);
        }
        if let Some(m) = &self.message {
            lines.extend(message_box(&mut c, fonts, m));
        }
        (c, lines)
    }
}

/// A dialog's frame (`dBoxProc`, approximated): a black line, a white one,
/// two black ones around the content.
fn frame(c: &mut Canvas, l: i32, t: i32, w: i32, h: i32) {
    for (k, colour) in [(1, BLACK), (2, BLACK), (3, WHITE), (4, BLACK)] {
        c.frame_rect(l - k, t - k, l + w + k, t + h + k, colour);
    }
}

fn draw_credits(c: &mut Canvas, data: &GameData, cr: &Credits) {
    let (l, t) = CREDITS_AT;
    let (w, h) = CREDITS_SIZE;
    c.fill(l, t, w, h, WHITE);
    frame(c, l, t, w, h);
    if let Some(p) = data.pictures.get(&4804) {
        c.draw_icon(p, l, t);
    }
    let Some(p) = data.pictures.get(&4803) else { return };
    let (cl, ct, cr_, cb) = CREDITS_CLIP;
    let top = cb - cr.step;
    for row in 0..p.height as i32 {
        let y = top + row;
        if y < ct || y >= cb {
            continue;
        }
        for x in 0..p.width as i32 {
            if cl + x >= cr_ {
                break;
            }
            if let Some(px) = p.get(x as usize, row as usize) {
                c.set(l + cl + x, t + y, px);
            }
        }
    }
}

/// A message in a box in the middle of the screen (the port's stand-in
/// for the original's message dialogs): white, framed, Geneva 9 within
/// 300 px. Returns the text lines.
pub fn message_box(c: &mut Canvas, fonts: &Fonts, text: &str) -> Vec<Line> {
    const W: i32 = 320;
    const LINE: i32 = 12;
    let mut rows = Vec::new();
    for para in text.split('\n') {
        let mut line = String::new();
        for word in para.split_inclusive(' ') {
            let candidate = format!("{line}{word}");
            if fonts.width(Face::Geneva, 9.0, candidate.trim_end()) > (W - 20) as f32 && !line.is_empty() {
                rows.push(std::mem::take(&mut line));
                line = word.to_string();
            } else {
                line = candidate;
            }
        }
        rows.push(line);
    }
    let h = rows.len() as i32 * LINE + 20;
    let (l, t) = ((640 - W) / 2, (480 - h) / 2);
    c.fill(l, t, W, h, WHITE);
    frame(c, l, t, W, h);
    rows.into_iter()
        .enumerate()
        .map(|(i, text)| Line {
            x: (l + 10) as f32,
            baseline: (t + 10 + 9 + i as i32 * LINE) as f32,
            size: 9.0,
            face: Face::Geneva,
            color: [0, 0, 0],
            text: text.trim_end().to_string(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pack() -> Option<GameData> {
        harry_data::pack::read(crate::BUNDLED).ok()
    }

    fn dump(c: &Canvas, name: &str) {
        if let Ok(d) = std::env::var("HARRY_SCENE_DUMP") {
            let mut rgb = vec![0; c.width * c.height * 3];
            c.to_rgb24(&harry_data::clut8(), &mut rgb);
            crate::render::write_bmp(&std::path::Path::new(&d).join(format!("{name}.bmp")), c.width, c.height, &rgb).unwrap();
        }
    }

    #[test]
    fn a_key_presses_its_button_for_ten_ticks() {
        let Some(data) = pack() else { return };
        let fonts = Fonts::load();
        let mut m = Menu::new();
        assert_eq!(m.key('n'), None);
        assert_eq!(m.sounds, [play(PRESS)]);
        let (c, _) = m.draw(&data, &fonts);
        dump(&c, "menu_new_pressed");
        // the pressed button (PICT 4901) is drawn at the first button's place
        let p = &data.pictures[&4901];
        let top = m.tops()[0] as usize;
        assert_eq!(Some(c.pixels[(top + 10) * 640 + 492 + 10]), p.get(10, 10));
        for _ in 0..9 {
            assert_eq!(m.tick(&data), None);
        }
        assert_eq!(m.tick(&data), Some(Action::NewGame));
        assert!(m.pressed.is_none());
    }

    #[test]
    fn a_click_takes_a_button_only_when_released_on_it() {
        let Some(data) = pack() else { return };
        let fonts = Fonts::load();
        let mut m = Menu::new();
        // instructions: pressed, out (released sound), back in, up on it
        let y = |m: &Menu, b: Button| m.tops()[m.buttons().iter().position(|&x| x == b).unwrap()] + 10;
        let iy = y(&m, Button::Instructions);
        m.mouse_down(500, iy);
        m.mouse_move(300, iy);
        m.mouse_move(500, iy);
        assert_eq!(m.mouse_up(500, iy), None);
        assert_eq!(m.sounds, [play(PRESS), play(RELEASE), play(PRESS)]);
        assert!(m.instructions);
        dump(&m.draw(&data, &fonts).0, "menu_instructions");
        // quit, but released beside it: nothing
        let qy = y(&m, Button::Quit);
        m.mouse_down(500, qy);
        assert_eq!(m.mouse_up(480, qy), None);
        m.mouse_down(500, qy);
        assert_eq!(m.mouse_up(600, qy + 15), Some(Action::Quit));
    }

    #[test]
    fn the_credits_scroll_a_row_every_three_ticks_and_close_on_a_click() {
        let Some(data) = pack() else { return };
        let fonts = Fonts::load();
        let mut m = Menu::new();
        // C is CONTINUE GAME's now: the credits by the arrows
        m.arrow(ouro_ui::Key::End);
        m.arrow(ouro_ui::Key::Up);
        m.arrow(ouro_ui::Key::Accept);
        for _ in 0..10 {
            m.tick(&data);
        }
        assert!(m.credits_open());
        for _ in 0..3 * 200 {
            m.tick(&data);
        }
        assert_eq!(m.credits.as_ref().unwrap().step, 200);
        dump(&m.draw(&data, &fonts).0, "menu_credits");
        // a click beside the window: still open; in it: closed
        m.mouse_down(10, 10);
        assert!(m.credits_open());
        m.mouse_down(CREDITS_AT.0 + 5, CREDITS_AT.1 + 5);
        assert!(!m.credits_open());
    }

    /// Run the ticks of a key press; the action.
    fn after_press(m: &mut Menu, data: &GameData) -> Option<Action> {
        (0..10).find_map(|_| m.tick(data))
    }

    /// The port's buttons among the original's: LEVELS and WORLDS always,
    /// TIMELINE with a kept game's snapshots; closer than the original's
    /// 31 px (24, 21 with TIMELINE: the text stays apart); arrows choose,
    /// Return takes.
    #[test]
    fn the_port_buttons() {
        let Some(data) = pack() else { return };
        let fonts = Fonts::load();
        let mut m = Menu::new();
        assert_eq!(m.buttons().len(), 8);
        let tops = m.tops();
        assert_eq!(tops.windows(2).map(|w| w[1] - w[0]).collect::<Vec<_>>(), [24; 7]);
        let (c, _) = m.draw(&data, &fonts);
        dump(&c, "menu_buttons_eight");
        assert_eq!(m.key('l'), None);
        assert_eq!(after_press(&mut m, &data), Some(Action::Levels));
        // no TIMELINE: T does nothing
        m.key('t');
        assert_eq!(after_press(&mut m, &data), None);
        m.kept = true;
        m.snapshots = true;
        assert_eq!(m.buttons()[4], Button::Timeline);
        let tops = m.tops();
        assert!(tops[0] >= PANEL.0 && tops[8] + crate::buttons::HEIGHT as i32 <= PANEL.1, "{tops:?}");
        assert_eq!(tops[1] - tops[0], 21);
        let (c, _) = m.draw(&data, &fonts);
        dump(&c, "menu_buttons_timeline");
        m.key('t');
        assert_eq!(after_press(&mut m, &data), Some(Action::Timeline));
        // the arrows: Down from nothing chooses the first, Up wraps round
        m.arrow(ouro_ui::Key::Down);
        m.arrow(ouro_ui::Key::Down);
        m.arrow(ouro_ui::Key::Down);
        let (c, _) = m.draw(&data, &fonts);
        dump(&c, "menu_buttons_levels_chosen");
        m.arrow(ouro_ui::Key::Accept);
        assert_eq!(after_press(&mut m, &data), Some(Action::Levels));
        m.arrow(ouro_ui::Key::Home);
        m.arrow(ouro_ui::Key::Up);
        m.arrow(ouro_ui::Key::Accept);
        assert_eq!(after_press(&mut m, &data), Some(Action::Quit));
        // a click on LEVELS; the mouse forgets the arrows' choice
        let ly = m.tops()[2] + 10;
        m.mouse_down(520, ly);
        assert_eq!(m.chosen, None);
        assert_eq!(m.mouse_up(520, ly), Some(Action::Levels));
        let (c, _) = m.draw(&data, &fonts);
        dump(&c, "menu_buttons");
        // the panel's corners stay as the original draws them
        let p = &data.pictures[&130];
        for (x, y) in [(600, 36), (600, 237)] {
            assert_eq!(Some(c.pixels[y * 640 + x]), p.get(x, y));
        }
    }

    #[test]
    fn x_shows_its_message_and_waits_half_a_second() {
        let Some(data) = pack() else { return };
        let fonts = Fonts::load();
        let mut m = Menu::new();
        m.key('x');
        assert_eq!(m.message.as_deref(), Some(X_MESSAGE));
        let (mut c, _) = m.draw(&data, &fonts);
        let lines = message_box(&mut c, &fonts, X_MESSAGE);
        assert!(lines.len() >= 2);
        dump(&c, "menu_message");
        m.key(' ');
        assert!(m.message.is_none());
        m.key('l');
        assert_eq!(after_press(&mut m, &data), Some(Action::Levels));
        m.key('x');
        assert!(m.message.is_none(), "again only after 30 ticks");
    }
}
