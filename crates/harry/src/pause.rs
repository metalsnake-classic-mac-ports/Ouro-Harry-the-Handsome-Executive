//! The port's pause menu: Escape in the game opens it, the game waits.
//! Resume (or Escape again) plays on; the level's stories (PROLOGUE before
//! it, EPILOGUE after it, ENDING after the last; those unlocked:
//! `crate::story`) play on their own and come back here; Timeline and
//! Options open over the game and come back here; Main Menu leaves the
//! game, kept for Continue; Quit keeps it and ends the program. The
//! original has no such menu: its Escape asked whether to give up the
//! game (`CheckGameLoopKeys`).
//!
//! It looks like the main menu: the metal plate with the button panel of
//! PICT 130 (its screws, its black), over the game area darkened, the
//! heading PAUSED lit and the entries as the main menu's LCD buttons
//! (`crate::buttons`; "Story" cannot be set from the original's letters,
//! hence PROLOGUE and EPILOGUE). Arrows or the mouse choose an entry
//! (drawn lit), Return, Space or a click takes it.

use harry_data::{GameData, Image};
use ouro_ui::Key;

use crate::buttons::{self, Button, Faces};
use crate::render::Canvas;
use crate::story::Story;

/// What the player chose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Resume,
    Story(Story),
    Timeline,
    Options,
    MainMenu,
    Quit,
}

/// The plate in PICT 130: the main menu's button panel with its screws.
const PLATE: (i32, i32, i32, i32) = (450, 8, 628, 280);
/// The plate's place: in the middle of the game area (16, 16) – (464, 464).
const AT: (i32, i32) = (240 - (PLATE.2 - PLATE.0) / 2, 240 - (PLATE.3 - PLATE.1) / 2);
/// The buttons' column and the panel's black they may use, as in the main
/// menu (x 492, y 39–236 of PICT 130), moved with the plate.
const LEFT: i32 = AT.0 + 492 - PLATE.0;
const BLACK_TOP: i32 = AT.1 + 39 - PLATE.1;
const BLACK_BOTTOM: i32 = AT.1 + 236 - PLATE.1;
const STEP: i32 = 31;

const BLACK: u8 = 255;

pub struct Pause {
    items: Vec<Action>,
    chosen: usize,
    /// Each entry released and lit; the heading.
    faces: Vec<(Image, Image)>,
    heading: Image,
    /// The palette darkened by half (the game behind the menu).
    dim: [u8; 256],
}

impl Pause {
    /// The menu for a level with these (unlocked) stories, Resume chosen.
    pub fn new(stories: &[Story], faces: &Faces) -> Pause {
        let mut items = vec![Action::Resume];
        items.extend(stories.iter().map(|&s| Action::Story(s)));
        items.extend([Action::Timeline, Action::Options, Action::MainMenu, Action::Quit]);
        let original = |b: Button| (faces.get(b, false).cloned(), faces.get(b, true).cloned());
        let made = |text: &str| {
            let (r, p) = faces.word(text, true);
            (Some(r), Some(p))
        };
        let blank = || Image { width: buttons::WIDTH, height: buttons::HEIGHT, pixels: vec![Some(BLACK); buttons::WIDTH * buttons::HEIGHT] };
        let faces_of: Vec<(Image, Image)> = items
            .iter()
            .map(|a| match a {
                Action::Resume => made("RESUME"),
                Action::Story(Story::Before(_)) => made("PROLOGUE"),
                Action::Story(Story::After(_)) => made("EPILOGUE"),
                Action::Story(Story::End) => made("ENDING"),
                Action::Timeline => original(Button::Timeline),
                Action::Options => original(Button::Options),
                Action::MainMenu => made("MAIN MENU"),
                Action::Quit => original(Button::Quit),
            })
            .map(|(r, p)| (r.unwrap_or_else(blank), p.unwrap_or_else(blank)))
            .collect();
        let clut = harry_data::clut8();
        let mut dim = [0; 256];
        for (k, d) in dim.iter_mut().enumerate() {
            *d = crate::theme::index(clut[k].map(|v| v / 2));
        }
        // the heading lit, its black see-through (it is wider than the panel)
        let mut heading = faces.word("PAUSED", false).1;
        for p in &mut heading.pixels {
            if *p == Some(BLACK) {
                *p = None;
            }
        }
        Pause { items, chosen: 0, faces: faces_of, heading, dim }
    }

    /// The rows' tops: the heading's, then the entries' (31 px apart as the
    /// main menu's while they fit, else closer).
    fn tops(&self) -> Vec<i32> {
        let rows = self.items.len() as i32 + 1;
        let height = buttons::HEIGHT as i32;
        let step = STEP.min((BLACK_BOTTOM - BLACK_TOP - height) / (rows - 1));
        let first = BLACK_TOP + (BLACK_BOTTOM - BLACK_TOP - ((rows - 1) * step + height)) / 2;
        (0..rows).map(|k| first + k * step).collect()
    }

    fn entry_at(&self, x: i32, y: i32) -> Option<usize> {
        let height = buttons::HEIGHT as i32;
        if !(LEFT..LEFT + buttons::WIDTH as i32).contains(&x) {
            return None;
        }
        self.tops()[1..].iter().position(|&t| (t..t + height).contains(&y))
    }

    /// Arrows choose; Return or Space takes; Escape resumes.
    pub fn key(&mut self, key: Key) -> Option<Action> {
        let n = self.items.len();
        match key {
            Key::Up => self.chosen = (self.chosen + n - 1) % n,
            Key::Down => self.chosen = (self.chosen + 1) % n,
            Key::Home => self.chosen = 0,
            Key::End => self.chosen = n - 1,
            Key::Accept | Key::Toggle => return Some(self.items[self.chosen]),
            Key::Back => return Some(Action::Resume),
            _ => {}
        }
        None
    }

    /// The mouse over an entry chooses it; a click takes it.
    pub fn mouse(&mut self, x: i32, y: i32, click: bool) -> Option<Action> {
        let k = self.entry_at(x, y)?;
        self.chosen = k;
        click.then_some(self.items[k])
    }

    /// Over the game's picture: the game area darkened, the plate, the
    /// heading and the entries.
    pub fn draw(&self, data: &GameData, c: &mut Canvas) {
        for y in 16..464 {
            for x in 16..464 {
                let at = y * c.width + x;
                c.pixels[at] = self.dim[c.pixels[at] as usize];
            }
        }
        if let Some(p) = data.pictures.get(&130) {
            for y in PLATE.1..PLATE.3 {
                for x in PLATE.0..PLATE.2 {
                    if let Some(px) = p.get(x as usize, y as usize) {
                        c.set(AT.0 + x - PLATE.0, AT.1 + y - PLATE.1, px);
                    }
                }
            }
        }
        c.fill(LEFT, BLACK_TOP, buttons::WIDTH as i32, BLACK_BOTTOM - BLACK_TOP, BLACK);
        let tops = self.tops();
        // the heading's letters centred over the buttons
        let (first, last) = self.heading_letters();
        let heading_left = LEFT + (buttons::WIDTH as i32 - (last - first)) / 2 - first;
        c.draw_picture(&self.heading, heading_left.max(0) as usize, tops[0] as usize);
        for (k, ((released, lit), top)) in self.faces.iter().zip(&tops[1..]).enumerate() {
            c.draw_picture(if k == self.chosen { lit } else { released }, LEFT as usize, *top as usize);
        }
    }

    /// Where the heading's letters start and end (its bright columns).
    fn heading_letters(&self) -> (i32, i32) {
        let clut = harry_data::clut8();
        let h = &self.heading;
        let bright = |x: usize| (0..h.height).any(|y| h.get(x, y).is_some_and(|i| clut[i as usize][1] > 150 && clut[i as usize][0] < 100));
        let first = (0..h.width).find(|&x| bright(x)).unwrap_or(0);
        let last = (0..h.width).rev().find(|&x| bright(x)).unwrap_or(0);
        (first as i32, last as i32 + 1)
    }

    /// The entry chosen now (for the tests).
    #[cfg(test)]
    pub fn chosen(&self) -> Action {
        self.items[self.chosen]
    }

    /// The entries (for the tests).
    #[cfg(test)]
    pub fn items(&self) -> &[Action] {
        &self.items
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The mouse chooses the entry under it and a click takes it; the
    /// arrows wrap round; Escape resumes.
    #[test]
    fn the_mouse_and_the_keys_choose_and_take() {
        let Ok(data) = harry_data::pack::read(crate::BUNDLED) else { return };
        let faces = Faces::new(&data);
        let mut p = Pause::new(&[Story::Before(10), Story::After(10)], &faces);
        assert_eq!(p.items().len(), 7);
        let tops = p.tops();
        assert!(tops[0] >= BLACK_TOP && tops[7] + buttons::HEIGHT as i32 <= BLACK_BOTTOM, "{tops:?}");
        // over EPILOGUE, then a click on MAIN MENU
        assert_eq!(p.mouse(LEFT + 30, tops[3] + 12, false), None);
        assert_eq!(p.chosen(), Action::Story(Story::After(10)));
        assert_eq!(p.mouse(LEFT + 30, tops[6] + 12, true), Some(Action::MainMenu));
        // beside the buttons: nothing
        assert_eq!(p.mouse(LEFT - 20, tops[6] + 12, true), None);
        p.key(Key::Home);
        p.key(Key::Up);
        assert_eq!(p.key(Key::Accept), Some(Action::Quit));
        assert_eq!(p.key(Key::Back), Some(Action::Resume));
        // drawn: the plate's screws where PICT 130 has them, moved
        let mut c = Canvas::new(640, 480, BLACK);
        p.draw(&data, &mut c);
        let pict = &data.pictures[&130];
        let (sx, sy) = (461, 23);
        assert_eq!(Some(c.pixels[(AT.1 + sy - PLATE.1) as usize * 640 + (AT.0 + sx - PLATE.0) as usize]), pict.get(sx as usize, sy as usize));
    }
}
