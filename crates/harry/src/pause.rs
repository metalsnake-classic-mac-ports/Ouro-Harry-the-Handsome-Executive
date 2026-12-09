//! The port's pause menu (the Ouro ports' menu over the game, as
//! Quagmire's Resume page): Escape in the game opens it, the game waits.
//! Resume (or Escape again) plays on; the level's stories (before and
//! after it, those unlocked: `crate::story`) play on their own and come
//! back here; Timeline and Options open over the game and come back here;
//! Main Menu leaves the game, kept for Continue (what Escape did before);
//! Quit keeps it and ends the program. The original has no such menu: its
//! Escape asked whether to give up the game (`CheckGameLoopKeys`).

use ouro_ui::menu::{Choice, Entry};
use ouro_ui::{Key, Rect};

use crate::story::Story;
use crate::text::Line;
use crate::theme::Look;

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

const HEADING: &str = "Paused";

pub struct Pause {
    items: Vec<Action>,
    menu: ouro_ui::menu::Menu,
}

impl Pause {
    /// The menu for a level with these (unlocked) stories, Resume chosen.
    pub fn new(stories: &[Story]) -> Pause {
        let mut items = vec![Action::Resume];
        items.extend(stories.iter().map(|&s| Action::Story(s)));
        items.extend([Action::Timeline, Action::Options, Action::MainMenu, Action::Quit]);
        Pause { items, menu: Default::default() }
    }

    fn entries(&self) -> Vec<Entry> {
        self.items
            .iter()
            .map(|a| match a {
                Action::Resume => Entry::new("Resume"),
                Action::Story(s) => Entry::new(crate::story::title(*s)),
                Action::Timeline => Entry::new("Timeline"),
                Action::Options => Entry::new("Options"),
                Action::MainMenu => Entry::new("Main Menu"),
                Action::Quit => Entry::new("Quit"),
            })
            .collect()
    }

    /// The box: in the middle of the game area (16, 16) – (464, 464).
    fn area(&self) -> Rect {
        let h = ouro_ui::menu::height(self.items.len(), true);
        let top = 240 - h / 2;
        Rect::new(110, top, 370, top + h)
    }

    fn take(&self, c: Choice) -> Action {
        match c {
            Choice::Take(k) => self.items[k],
            Choice::Back => Action::Resume,
        }
    }

    /// Arrows, Return; Escape resumes.
    pub fn key(&mut self, key: Key) -> Option<Action> {
        let entries = self.entries();
        self.menu.key(key, &entries).map(|c| self.take(c))
    }

    /// The mouse over the box: the row under it chosen; a click takes it.
    pub fn mouse(&mut self, x: i32, y: i32, click: bool) -> Option<Action> {
        let (entries, area) = (self.entries(), self.area());
        self.menu.mouse(x, y, click, &entries, area, true).map(|c| self.take(c))
    }

    /// The box over the game's picture; its texts.
    pub fn draw(&self, look: &Look, c: &mut crate::render::Canvas) -> Vec<Line> {
        self.menu.draw(look, c, self.area(), Some(HEADING), &self.entries())
    }

    /// The entry chosen now (for the tests).
    #[cfg(test)]
    pub fn chosen(&self) -> Action {
        self.items[self.menu.selected]
    }

    /// The entries (for the tests).
    #[cfg(test)]
    pub fn items(&self) -> &[Action] {
        &self.items
    }
}
