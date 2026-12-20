//! The game as the window runs it: the main menu, the sequences between
//! levels, the game with its pause, map, balloons and options. `App::step`
//! takes one pass of the main loop's input (the events, the keys held, the
//! time); `App::compose` makes the picture. Nothing here touches the
//! window, so the tests drive it with made-up events and time.
//!
//! The Ouro ports' rules on top of the original (`../CLAUDE.md`):
//!
//! 1. Deaths, not game over: when comfort or favor run out the level
//!    starts again - from the last copier save in it, else from its start
//!    - after the original's `EndLevelEffect`; the panel counts the deaths.
//! 3. The level selection (the main menu's LEVELS, or L) with the records
//!    (`records.json`): a run is from the level's start to its exit,
//!    deaths included; its time counts the game's frames (30 a second).
//!    The world's stories sit between the levels (`crate::story`).
//! 4. Continue: leaving the game (the pause menu that Escape opens:
//!    `crate::pause`) or quitting keeps the game
//!    (`continue.json`, the snapshots in `continue/`); the menu's
//!    Continue plays on exactly there. The original's question before a
//!    game is given up goes: nothing is lost.
//! 5. Rewind: a snapshot every 5 seconds of play; Backspace (or TIMELINE in
//!    the main menu, Timeline in the pause menu) shows them as a tree.
//! 6. A copier save is a snapshot too, marked in the timeline.
//!
//! The WORLDS page (the main menu's WORLDS, or W): Episode 1 and the custom
//! worlds added (`crate::worlds`), "Add from a file..." (or a file dropped
//! on the window). Choosing another world asks the main loop for it
//! (`App::switch_world`); it starts the game again with that world. The
//! graphics mods added are listed after the worlds; Return switches one on
//! or off (`App::switch_mods`, the game started again likewise).

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use ouro_play::records::{Records, clock};
use ouro_play::rewind::Rewind;
use serde::{Deserialize, Serialize};

use harry_core::frame::PlayerGlobals;
use harry_core::game::{Assets, Balloon, FrameEnd, Game, UpLevel};
use harry_core::keys::KeyMap;
use harry_core::savegame::SaveGame;
use harry_data::GameData;
use sdl3::event::Event;
use sdl3::keyboard::{Keycode, Mod, Scancode};
use sdl3::sys::keycode::SDL_KMOD_NONE;

use crate::story::{Entry, Story};
use crate::{FRAME, ScoreShown, TICK, audio, balloon, key_name, mac_code, mac_seconds, menu, options, pause, picture, render, scenes, story, text, theme};

/// The game's frames a second; a snapshot every 5 seconds, an hour of them
/// kept whole.
const RATE: u32 = 30;
const SNAPSHOT_EVERY: u64 = 5 * RATE as u64;
const SNAPSHOTS: usize = 720;
/// The format of Continue's file and the snapshots (raised when [`Snap`]
/// or the core's state changes so an older file cannot be read).
const FORMAT: u32 = 1;
const SCREEN: ouro_ui::Rect = ouro_ui::Rect::new(0, 0, 640, 480);

/// What Continue and a snapshot keep: the core's game and what the port
/// counts beside it.
#[derive(Clone, Serialize, Deserialize)]
pub struct Snap {
    level: usize,
    game: Game,
    deaths: u32,
    run_frames: u32,
    run_deaths: u32,
    /// The run's time at the level's last copier save
    #[serde(default)]
    copier_frames: u32,
    /// The game's frames played (when the next snapshot is due)
    frames: u64,
}

/// What the main loop reads besides the events.
#[derive(Clone, Copy, Default)]
pub struct Input {
    /// The keys held now.
    pub held: KeyMap,
    /// Caps lock is locked.
    pub caps_lock: bool,
}

/// What shows.
pub enum Screen {
    /// A sequence between frames (fades, pictures), then what it leads to.
    Scene { scenes: scenes::Scenes, after: After },
    /// The main menu, perhaps with the options or a page over it.
    Menu { menu: menu::Menu, options: Option<options::Screen>, page: Option<MenuPage> },
    /// The game; it waits while something is over it.
    Game(Overlay),
}

/// What shows after a sequence.
pub enum After {
    /// The game, with this over it
    Game(Overlay),
    /// The main menu, perhaps with a page over it
    Menu(Box<menu::Menu>, Option<MenuPage>),
}

/// The port's pages over the main menu.
pub enum MenuPage {
    Levels(ouro_ui::levels::Levels),
    /// The worlds
    Worlds(Box<WorldsPage>),
    /// The kept game's snapshots
    Timeline(ouro_ui::timeline::Timeline),
}

/// Where the worlds are: the game's data without a custom world (Episode
/// 1's, with the mods on), the data pack alone (what files are converted
/// against), the preference folder, the world played (`None`: Episode 1),
/// the graphics mods on (in their order).
pub struct WorldsPlace<'a> {
    pub base: &'a GameData,
    pub plain: &'a GameData,
    pub pref: PathBuf,
    pub current: Option<String>,
    pub mods: Vec<String>,
}

/// The pack library's screen ("Get packs online...", ouro-ui's
/// `get_packs`) with Harry's pictures.
type GetPacks = ouro_ui::get_packs::GetPacks<(), render::Canvas>;

/// The WORLDS page: its list (Episode 1, the worlds added, "Add from a
/// file...", "Get packs online..."), the file chooser or the pack
/// library's screen when open, the line about the last file added, the
/// previews made.
pub struct WorldsPage {
    list: ouro_ui::levels::Levels,
    worlds: Vec<crate::worlds::Installed>,
    /// (in a cell: drawing it keeps its choice in view)
    browser: RefCell<Option<ouro_ui::browser::Browser>>,
    /// (in a cell: drawing it keeps its choice in view)
    online: RefCell<Option<GetPacks>>,
    message: Option<(String, ouro_ui::Ink)>,
    previews: RefCell<HashMap<String, Option<render::Canvas>>>,
    /// The row of a world asked to be removed (Delete; Return removes it,
    /// any other key keeps it).
    removing: Option<usize>,
}

impl WorldsPage {
    /// The rows: Episode 1, the worlds, "Add from a file...", "Get packs
    /// online...".
    fn rows(&self) -> usize {
        self.worlds.len() + 3
    }

    /// The row "Add from a file..." (the one after it: "Get packs
    /// online...").
    fn add_row(&self) -> usize {
        self.worlds.len() + 1
    }

    /// The file chooser or the pack library's screen is open over the list.
    fn covered(&self) -> bool {
        self.browser.borrow().is_some() || self.online.borrow().is_some()
    }
}

/// What can be over the game (one at a time; a new one replaces the one
/// before).
pub enum Overlay {
    None,
    /// The pause menu (Escape); the game waits.
    Pause(Box<pause::Pause>),
    /// The options (Command-I, or from the pause menu).
    Options(options::Screen),
    /// The snapshots (Backspace); the game waits.
    Timeline(ouro_ui::timeline::Timeline),
    /// ShowMap, open since then.
    Map(Instant),
    /// A balloon, shown since then, over the game as it was before the
    /// frame that showed it: `ShowBalloon` paints onto the window, which
    /// still shows the last pass's picture, while the balloon's place is
    /// reckoned with the view of the frame that is running (NOTES.md,
    /// "Balloons").
    Balloon(balloon::Shown, Instant, Box<Game>),
}

pub struct App<'a> {
    data: &'a GameData,
    assets: &'a Assets<'a>,
    fonts: &'a text::Fonts,
    pub settings: options::Settings,
    settings_path: Option<PathBuf>,
    /// The saved game (the record as the original keeps it in its HrSG
    /// resource); continuing needs one saved in this session.
    save_path: Option<PathBuf>,
    have_save: bool,
    pub mixer: audio::Mixer,
    pub game: Game,
    level: usize,
    score: ScoreShown,
    pub screen: Screen,
    /// The next game frame.
    next: Instant,
    /// The next tick of a sequence or the menu.
    tick: Instant,
    /// The screen is faded to black when no sequence runs.
    faded: bool,
    /// The music is faded out (FadeMusic's DAT_10072711).
    music_faded: bool,
    /// Pause (the original's `Pause`): by the pause key - caps lock as in
    /// the original, paused while it is locked; another key by turns - or
    /// when the window loses focus (until a key or a click). Only in the
    /// game.
    pause_toggled: bool,
    focus_paused: bool,
    pub paused: bool,
    /// Frames before the map key opens the map again.
    map_cooldown: u32,
    /// The window's scaling or full screen changed.
    pub display_changed: bool,
    /// Game frames run (for `HARRY_STATS`).
    pub frames_run: u32,
    /// SDL's preference folder: the records, Continue's game (none in
    /// tests).
    folder: Option<PathBuf>,
    records: Records,
    rewind: Rewind<Snap>,
    /// Deaths in this game; the run of this level: its frames and deaths;
    /// the game's frames played.
    deaths: u32,
    run_frames: u32,
    run_deaths: u32,
    /// The run's time when the copier saved: a death from there goes on
    /// with it.
    copier_frames: u32,
    frames: u64,
    /// A game is under way (kept when it is left).
    in_game: bool,
    /// The LCD buttons' pictures (the pause menu's).
    faces: std::cell::OnceCell<crate::buttons::Faces>,
    /// The pause menu under the timeline or the options opened from it
    /// (they go back to it).
    pause_under: Option<Box<pause::Pause>>,
    /// A key or mouse button pressed since the sequence's last tick (an
    /// event can come between ticks; it waits for the next).
    press_pending: bool,
    /// The level selection's previews: the levels' start views, the
    /// stories' pictures.
    previews: RefCell<HashMap<Entry, render::Canvas>>,
    /// Where the worlds are (none: no WORLDS page works, e.g. a pack given
    /// on the command line).
    pub worlds: Option<WorldsPlace<'a>>,
    /// A world chosen on the WORLDS page (`Some(None)`: Episode 1): the main
    /// loop starts the game again with it.
    pub switch_world: Option<Option<String>>,
    /// The graphics mods to have on, switched on the WORLDS page: the main
    /// loop starts the game again with them.
    pub switch_mods: Option<Vec<String>>,
}

/// Command-I (Control-I off the Mac) in the game: the options, the game
/// waits.
fn options_mod() -> Mod {
    if cfg!(target_os = "macos") { Mod::LGUIMOD | Mod::RGUIMOD } else { Mod::LCTRLMOD | Mod::RCTRLMOD }
}

/// A new game at `level` (0-based) with Harry at the level's start
/// (`HARRY_START=h,v` puts him elsewhere, for testing).
pub fn start_game(data: &GameData, assets: &Assets, level: usize, g: PlayerGlobals, seed: u32) -> Game {
    let mut game = crate::new_game(data, level, g, seed);
    let (h, v) = game.level.start;
    let (h, v) = std::env::var("HARRY_START")
        .ok()
        .and_then(|s| s.split_once(',').map(|(a, b)| (a.parse().ok(), b.parse().ok())))
        .and_then(|(a, b)| Some((a?, b?)))
        .unwrap_or((h - 32, v - 32));
    let missing = game.start(h, v, game.level.start_dir, assets);
    if !missing.is_empty() {
        eprintln!("level {}: not ported yet: {missing:?}", level + 1);
    }
    game
}

impl<'a> App<'a> {
    /// The main menu, or with `direct` the game at `level` at once.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        data: &'a GameData,
        assets: &'a Assets<'a>,
        fonts: &'a text::Fonts,
        settings: options::Settings,
        settings_path: Option<PathBuf>,
        save_path: Option<PathBuf>,
        mut mixer: audio::Mixer,
        game: Game,
        level: usize,
        direct: bool,
        now: Instant,
    ) -> App<'a> {
        mixer.set_volume(settings.volume);
        mixer.set_music_volume(settings.music_volume);
        let folder = save_path.as_ref().and_then(|p| p.parent()).map(PathBuf::from);
        let mut app = App {
            data,
            assets,
            fonts,
            settings,
            settings_path,
            save_path,
            have_save: false,
            mixer,
            game,
            level,
            score: ScoreShown::default(),
            screen: Screen::Game(Overlay::None),
            next: now,
            tick: now,
            faded: true,
            music_faded: false,
            pause_toggled: false,
            focus_paused: false,
            paused: false,
            map_cooldown: 0,
            display_changed: false,
            frames_run: 0,
            records: Records::load(folder.as_ref().map(|d| d.join("records.json")), RATE),
            folder,
            rewind: Rewind::new(SNAPSHOT_EVERY, SNAPSHOTS),
            deaths: 0,
            run_frames: 0,
            run_deaths: 0,
            copier_frames: 0,
            frames: 0,
            in_game: direct,
            pause_under: None,
            faces: std::cell::OnceCell::new(),
            press_pending: false,
            previews: RefCell::new(HashMap::new()),
            worlds: None,
            switch_world: None,
            switch_mods: None,
        };
        app.screen = if direct {
            let scenes = scenes::Scenes::new(app.start_screen(), true, scenes::game_start(&app.game.level, true, &data.world));
            Screen::Scene { scenes, after: After::Game(Overlay::None) }
        } else {
            let m = app.new_menu();
            // the start-up screens at the first start, or every time if
            // chosen (and if the pack has their pictures); a key or click
            // goes on to the menu
            let start_up = (app.settings.start_up || !app.settings.start_up_seen)
                && harry_data::START_PICTURES.iter().all(|id| data.pictures.contains_key(id));
            let mut scenes = scenes::Scenes::new(app.start_screen(), true, if start_up { scenes::start_up() } else { Vec::new() });
            scenes.skippable = start_up;
            // main: SetMusic(600) (playing since the start-up screens), the menu
            let menu_steps = if start_up { vec![scenes::Step::FadeIn(8)] } else { vec![scenes::Step::Music(600), scenes::Step::FadeIn(8)] };
            scenes.then.push_back((app.menu_screen(&m), menu_steps, false));
            if start_up && !app.settings.start_up_seen {
                app.settings.start_up_seen = true;
                if let Some(p) = &app.settings_path
                    && let Err(e) = app.settings.save(p)
                {
                    eprintln!("{}: {e}", p.display());
                }
            }
            Screen::Scene { scenes, after: After::Menu(Box::new(m), None) }
        };
        app
    }

    fn continue_file(&self) -> Option<PathBuf> {
        self.folder.as_ref().map(|d| d.join("continue.json"))
    }

    fn snapshots_folder(&self) -> Option<PathBuf> {
        self.folder.as_ref().map(|d| d.join("continue"))
    }

    /// The main menu, its box offering Continue and Timeline when a game is
    /// kept.
    fn new_menu(&self) -> menu::Menu {
        let mut m = menu::Menu::new();
        m.kept = self.continue_file().is_some_and(|p| p.exists());
        m.snapshots = self.snapshots_folder().is_some_and(|d| d.join("index.json").exists());
        m
    }

    /// The pause menu for the level played: its stories that are unlocked.
    fn pause_menu(&self) -> Box<pause::Pause> {
        let stories: Vec<Story> = story::of_level(self.data, self.level).into_iter().filter(|&s| self.story_unlocked(s)).collect();
        let faces = self.faces.get_or_init(|| crate::buttons::Faces::new(self.data));
        Box::new(pause::Pause::new(&stories, faces))
    }

    /// The timeline or the options over the game closed: the pause menu
    /// again if they were opened from it, else the game goes on.
    fn close_overlay(&mut self, now: Instant) {
        self.screen = Screen::Game(self.pause_under.take().map_or(Overlay::None, Overlay::Pause));
        self.next = now;
    }

    fn story_unlocked(&self, s: Story) -> bool {
        story::unlocked(self.data, s, |n| self.records.done(n as i32))
    }

    fn snap(&self) -> Snap {
        Snap { level: self.level, game: self.game.clone(), deaths: self.deaths, run_frames: self.run_frames, run_deaths: self.run_deaths, copier_frames: self.copier_frames, frames: self.frames }
    }

    fn apply(&mut self, s: Snap) {
        self.level = s.level;
        self.game = s.game;
        self.deaths = s.deaths;
        self.run_frames = s.run_frames;
        self.run_deaths = s.run_deaths;
        self.copier_frames = s.copier_frames;
        self.frames = s.frames;
        self.score = ScoreShown::default();
        self.in_game = true;
    }

    /// A new game (from the menu or the level selection): the counters
    /// from 0, no snapshots.
    fn begin(&mut self, level: usize) {
        self.level = level;
        self.game = start_game(self.data, self.assets, level, crate::carry::new_game_at(&self.data.levels, level), self.game.rng.seed);
        self.deaths = 0;
        self.run_frames = 0;
        self.run_deaths = 0;
        self.copier_frames = 0;
        self.frames = 0;
        self.rewind.clear();
        self.in_game = true;
    }

    /// The game under way kept for Continue (rule 4).
    fn keep(&mut self) {
        if !self.in_game {
            return;
        }
        let (Some(file), Some(dir)) = (self.continue_file(), self.snapshots_folder()) else { return };
        if let Err(e) = ouro_play::saved::save(&file, FORMAT, &self.snap()) {
            eprintln!("{}: {e}", file.display());
        }
        if let Err(e) = self.rewind.save(&dir) {
            eprintln!("{}: {e}", dir.display());
        }
    }

    /// The kept game is done with (won).
    fn forget(&mut self) {
        self.in_game = false;
        if let Some(f) = self.continue_file() {
            let _ = std::fs::remove_file(f);
        }
        if let Some(d) = self.snapshots_folder() {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    /// The kept snapshots (unless they are in memory already).
    fn load_snapshots(&mut self) {
        if !self.rewind.is_empty() {
            return;
        }
        if let Some(d) = self.snapshots_folder() {
            match Rewind::load(&d, SNAPSHOT_EVERY, SNAPSHOTS) {
                Ok(r) => self.rewind = r,
                Err(e) => eprintln!("{}: {e}", d.display()),
            }
        }
    }

    /// Continue: the kept game, if there is one that can be read.
    fn load_kept(&mut self) -> bool {
        let Some(file) = self.continue_file() else { return false };
        let Some(snap) = ouro_play::saved::load::<Snap>(&file, ouro_play::saved::only(FORMAT)) else { return false };
        self.rewind = Rewind::new(SNAPSHOT_EVERY, SNAPSHOTS);
        self.load_snapshots();
        self.apply(snap);
        true
    }

    /// From the game as it is (Continue, rewind): its music, a fade in.
    fn resume(&mut self, now: Instant) {
        let scenes = scenes::Scenes::new(render::draw(self.data, &self.game), self.faded, scenes::resume(&self.game.level));
        self.screen = Screen::Scene { scenes, after: After::Game(Overlay::None) };
        self.tick = now;
    }

    /// Play on from snapshot `k`.
    fn rewind_to(&mut self, k: usize, now: Instant) {
        self.pause_under = None;
        if let Some(s) = self.rewind.restore(k) {
            self.apply(s);
            self.resume(now);
        }
    }

    /// The timeline's line about the game now.
    fn snapshot_info(&self) -> String {
        format!(
            "Level {} {}   {}   {} {}",
            self.level + 1,
            self.game.level.name,
            clock(self.run_frames, RATE),
            self.deaths,
            if self.deaths == 1 { "death" } else { "deaths" }
        )
    }

    /// A snapshot now; `manual`: a copier save (rule 6).
    fn take_snapshot(&mut self, manual: bool) {
        let picture = theme::half_png(&render::draw(self.data, &self.game));
        let (snap, frames) = (self.snap(), self.frames);
        if manual {
            let info = format!("Copier save   {}", self.snapshot_info());
            self.rewind.save_point(frames, &snap, picture, info);
        } else {
            let info = self.snapshot_info();
            self.rewind.take(frames, &snap, picture, info);
        }
    }

    /// The level selection's preview of an entry: a level's start view, a
    /// story's picture.
    fn preview(&self, entry: Entry) -> render::Canvas {
        self.previews
            .borrow_mut()
            .entry(entry)
            .or_insert_with(|| match entry {
                Entry::Level(level) => render::draw(self.data, &start_game(self.data, self.assets, level, crate::carry::new_game_at(&self.data.levels, level), 1)),
                Entry::Story(s) => story::preview(self.data, s),
            })
            .clone()
    }

    /// The level selection, on the level being played (or the one before).
    fn level_selection(&self) -> MenuPage {
        let mut l = ouro_ui::levels::Levels::default();
        let entries = story::entries(self.data);
        let k = entries.iter().position(|&e| e == Entry::Level(self.level)).unwrap_or(0);
        l.select(k, SCREEN);
        MenuPage::Levels(l)
    }

    /// The WORLDS page, on the world played (or on `chosen`, a world's id),
    /// with a line about a file added.
    fn worlds_page(&self, chosen: Option<&str>, message: Option<(String, ouro_ui::Ink)>) -> Option<MenuPage> {
        let place = self.worlds.as_ref()?;
        let worlds = crate::worlds::installed(&crate::worlds::packs_dir(&place.pref));
        let at = chosen.or(place.current.as_deref());
        let k = at.and_then(|id| worlds.iter().position(|w| w.id == id)).map_or(0, |k| k + 1);
        let mut list = ouro_ui::levels::Levels::default();
        list.select(k, SCREEN);
        Some(MenuPage::Worlds(Box::new(WorldsPage { list, worlds, browser: RefCell::new(None), online: RefCell::new(None), message, previews: RefCell::new(HashMap::new()), removing: None })))
    }

    /// The main menu with the WORLDS page over it (fading in, the menu's
    /// music): where the game starts again after a world was chosen.
    pub fn show_worlds(&mut self, message: Option<(String, ouro_ui::Ink)>) {
        let m = self.new_menu();
        let page = self.worlds_page(None, message);
        let scenes = scenes::Scenes::new(self.menu_screen(&m), true, vec![scenes::Step::Music(600), scenes::Step::FadeIn(8)]);
        self.screen = Screen::Scene { scenes, after: After::Menu(Box::new(m), page) };
    }

    /// Add a file to the worlds (`crate::worlds::add`): the WORLDS page on
    /// it, saying how it went.
    fn add_world(&mut self, path: &std::path::Path) {
        let Some(place) = &self.worlds else { return };
        let added = crate::worlds::add(path, place.plain, self.assets, &crate::worlds::packs_dir(&place.pref));
        let (chosen, message) = match added {
            Ok(w) => (Some(w.id.clone()), (format!("Added: {}", w.name), ouro_ui::Ink::Accent)),
            Err(e) => {
                eprintln!("adding {}: {e}", path.display());
                let message = (format!("Not added: {e}"), ouro_ui::Ink::Accent);
                // the page open stays as it was (its row chosen), saying so
                if let Screen::Menu { page: Some(MenuPage::Worlds(w)), options: None, .. } = &mut self.screen {
                    *w.browser.get_mut() = None;
                    w.message = Some(message);
                    return;
                }
                (None, message)
            }
        };
        let page = self.worlds_page(chosen.as_deref(), Some(message));
        if let Screen::Menu { page: p, options, .. } = &mut self.screen {
            *options = None;
            *p = page;
        }
    }

    /// Remove the world of row `k` of the WORLDS page: its pack goes; its
    /// records and saves stay (adding it again brings them back).
    fn remove_world(&mut self, k: usize) {
        let Screen::Menu { page: Some(MenuPage::Worlds(w)), .. } = &self.screen else { return };
        let Some(world) = k.checked_sub(1).and_then(|k| w.worlds.get(k)).cloned() else { return };
        let message = match std::fs::remove_file(&world.file) {
            Ok(()) => {
                if let Some(place) = &self.worlds {
                    crate::worlds::forget(&crate::worlds::packs_dir(&place.pref), &world.id);
                }
                (format!("Removed: {}", world.name), ouro_ui::Ink::Accent)
            }
            Err(e) => {
                eprintln!("{}: {e}", world.file.display());
                (format!("Not removed: {e}"), ouro_ui::Ink::Accent)
            }
        };
        // the row above it chosen
        let above = (k >= 2).then(|| w.worlds[k - 2].id.clone());
        let page = self.worlds_page(above.as_deref(), Some(message));
        if let (Screen::Menu { page: p, .. }, Some(mut page)) = (&mut self.screen, page) {
            if let (MenuPage::Worlds(new), true) = (&mut page, above.is_none()) {
                new.list.select(0, SCREEN);
            }
            *p = Some(page);
        }
    }

    /// A row of the WORLDS page taken: another world asks the main loop for
    /// it (the game kept first), the world played closes the page, graphics
    /// are switched on or off (the main loop again), "Add from a file..."
    /// opens the file chooser, "Get packs online..." the pack library.
    fn take_world(&mut self, k: usize) {
        let Screen::Menu { page: page @ Some(MenuPage::Worlds(_)), .. } = &mut self.screen else { return };
        let Some(MenuPage::Worlds(w)) = page else { return };
        w.removing = None;
        let current = self.worlds.as_ref().and_then(|p| p.current.clone());
        // graphics: switched on (after the others) or off
        if let Some(i) = k.checked_sub(1).and_then(|k| w.worlds.get(k)).filter(|i| i.is_mod()) {
            let mut mods = self.worlds.as_ref().map(|p| p.mods.clone()).unwrap_or_default();
            if mods.contains(&i.id) {
                mods.retain(|m| *m != i.id);
            } else {
                mods.push(i.id.clone());
            }
            self.keep();
            self.switch_mods = Some(mods);
            return;
        }
        let chosen = match k {
            0 => None,
            k if k <= w.worlds.len() => Some(w.worlds[k - 1].id.clone()),
            k if k == w.add_row() => {
                let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/"));
                *w.browser.get_mut() = Some(ouro_ui::browser::Browser::new(ouro_ui::browser::places(&home), &crate::worlds::note));
                return;
            }
            _ => {
                w.message = None;
                let name = "Harry the Handsome Executive";
                *w.online.get_mut() = Some(GetPacks::open((), "harry", name, env!("CARGO_PKG_VERSION"), theme::from_png));
                return;
            }
        };
        if chosen == current {
            *page = None;
        } else {
            self.keep();
            self.switch_world = Some(chosen);
        }
    }

    /// The pack library's screen on the WORLDS page, once a pass: what it
    /// was asked for (install, close), what its threads have brought. A
    /// pack downloaded is installed as one added from a file is, and marked
    /// as the library's; a graphics pack stays off until it is switched on.
    /// Closing it shows the page again with what was installed.
    fn get_packs(&mut self, action: Option<ouro_ui::online::Action>) {
        let Some(place) = &self.worlds else { return };
        let dir = crate::worlds::packs_dir(&place.pref);
        let Screen::Menu { page: Some(MenuPage::Worlds(w)), .. } = &mut self.screen else { return };
        let Some(shop) = w.online.get_mut() else { return };
        match action {
            Some(ouro_ui::online::Action::Install(id)) => shop.download(&id),
            Some(ouro_ui::online::Action::Close) => {
                shop.close();
                // the list again, with the packs installed, on this row
                let page = self.worlds_page(None, None);
                if let (Screen::Menu { page: p, .. }, Some(mut page)) = (&mut self.screen, page) {
                    if let MenuPage::Worlds(new) = &mut page {
                        let row = new.add_row() + 1;
                        new.list.select(row, SCREEN);
                    }
                    *p = Some(page);
                }
                return;
            }
            _ => {}
        }
        if let Some(bytes) = shop.poll(|| crate::worlds::here(&dir)) {
            shop.screen.message = Some(match crate::worlds::install_downloaded(&bytes, &dir) {
                Ok(i) if i.is_mod() => format!("Installed: {} {} - switch it on on the WORLDS page", i.name, i.version),
                Ok(i) => format!("Installed: {} {}", i.name, i.version),
                Err(e) => format!("Not installed: {e}"),
            });
            shop.refresh(&crate::worlds::here(&dir));
        }
    }

    /// The WORLDS page's preview of a row: Episode 1's first level (made
    /// from the base data), a world's own; none for the last row.
    fn world_preview(&self, w: &WorldsPage) -> Option<render::Canvas> {
        let k = w.list.selected;
        let place = self.worlds.as_ref()?;
        let key = match k {
            0 => String::new(),
            k if k <= w.worlds.len() => w.worlds[k - 1].id.clone(),
            _ => return None,
        };
        w.previews
            .borrow_mut()
            .entry(key)
            .or_insert_with(|| match k {
                0 => {
                    let base = place.base;
                    Some(render::draw(base, &start_game(base, self.assets, 0, crate::carry::new_game_at(&base.levels, 0), 1)))
                }
                k => crate::worlds::preview(&w.worlds[k - 1]),
            })
            .clone()
    }

    /// The lines under the WORLDS page's preview.
    fn world_details(&self, w: &WorldsPage) -> Vec<(String, ouro_ui::Ink)> {
        use ouro_ui::Ink;
        let mut lines: Vec<(String, Ink)> = w.message.iter().cloned().collect();
        let Some(place) = &self.worlds else { return lines };
        let k = w.list.selected;
        if k == w.add_row() {
            lines.push(("Return: choose a file - a world or".to_string(), Ink::Normal));
            lines.push(("graphics of the original, or a pack".to_string(), Ink::Normal));
            lines.push(("(or drop it on the window).".to_string(), Ink::Normal));
            return lines;
        }
        if k > w.add_row() {
            lines.push(("Return: the pack library - worlds".to_string(), Ink::Normal));
            lines.push(("and graphics made by fans, checked".to_string(), Ink::Normal));
            lines.push(("and approved for this game.".to_string(), Ink::Normal));
            lines.push(("(It connects to GitHub.)".to_string(), Ink::Dim));
            return lines;
        }
        let id = (k > 0).then(|| w.worlds[k - 1].id.clone());
        let graphics = k > 0 && w.worlds[k - 1].is_mod();
        if let Some(r) = w.removing.filter(|&r| r == k) {
            lines.push((format!("Remove {}?", w.worlds[r - 1].name), Ink::Accent));
            lines.push(("Return: remove it, Esc: keep it".to_string(), Ink::Normal));
            if !graphics {
                lines.push(("(its records and saved games stay)".to_string(), Ink::Dim));
            }
            return lines;
        }
        if graphics {
            let i = &w.worlds[k - 1];
            lines.push(("Graphics over every world".to_string(), Ink::Normal));
            if place.mods.contains(&i.id) {
                lines.push(("On - Return: switch it off".to_string(), Ink::Accent));
            } else {
                lines.push(("Off - Return: switch it on".to_string(), Ink::Normal));
                lines.push(("Delete: remove it".to_string(), Ink::Dim));
            }
            lines.push((format!("Version {}", i.version), Ink::Dim));
            return lines;
        }
        // the levels: those of the world played as the game has them, else
        // the world's records file
        let dir = crate::worlds::world_dir(&place.pref, id.as_deref());
        let records = Records::load(Some(dir.join("records.json")), RATE);
        let count = match k {
            0 => place.base.levels.len(),
            k => w.worlds[k - 1].levels,
        };
        let done = (1..=count as i32).filter(|&n| records.done(n)).count();
        lines.push((format!("{count} levels, {done} done"), Ink::Normal));
        if id == place.current {
            lines.push(("Playing now".to_string(), Ink::Accent));
        } else {
            lines.push(("Return: play this world".to_string(), Ink::Normal));
            if k > 0 {
                lines.push(("Delete: remove it".to_string(), Ink::Dim));
            }
        }
        if let Some(i) = k.checked_sub(1).and_then(|k| w.worlds.get(k)) {
            lines.push((format!("Version {}", i.version), Ink::Dim));
        }
        lines
    }

    /// A story played on its own (from the level selection or the pause
    /// menu, if unlocked): the screen shown fades out, the story plays over
    /// the game's screen, then the screen shown comes back (the menu with
    /// its music, or the pause menu over the game with the level's music).
    fn play_story(&mut self, s: Story, now: Instant) {
        // a locked one: nothing (the lines under its preview say why)
        if !self.story_unlocked(s) || matches!(self.screen, Screen::Scene { .. }) {
            return;
        }
        // the picture the story fades out from and comes back to: the
        // menu's page as it shows, or the game with its panel's texts (the
        // pause menu's box goes at once)
        let in_game = matches!(self.screen, Screen::Game(_));
        let shown = if in_game { render::draw(self.data, &self.game) } else { self.compose().0 };
        let after = match std::mem::replace(&mut self.screen, Screen::Game(Overlay::None)) {
            Screen::Menu { menu, page, .. } => After::Menu(Box::new(menu), page),
            Screen::Game(o) => After::Game(o),
            Screen::Scene { .. } => unreachable!(),
        };
        let mut scenes = scenes::Scenes::new(shown.clone(), self.faded, vec![scenes::Step::FadeOut(8)]);
        scenes.texts = in_game;
        let mut backdrop = render::draw(self.data, &self.game);
        backdrop.fill(16, 16, 448, 448, 255);
        let mut steps = vec![scenes::Step::FadeIn(8)];
        steps.extend(story::steps(self.data, s));
        steps.push(scenes::Step::FadeOut(8));
        scenes.then.push_back((backdrop, steps, true));
        let back = if in_game {
            scenes::resume(&self.game.level)
        } else {
            let mut back = vec![scenes::Step::FadeIn(8)];
            back.extend(scenes::menu_music());
            back
        };
        scenes.then.push_back((shown, back, in_game));
        self.screen = Screen::Scene { scenes, after };
        self.tick = now;
    }

    /// Rule 1: after a death the level again, from the last copier save
    /// in it (the record the original continues from), else from its
    /// start (its meters, score, ammunition and items as it began).
    fn restart_after_death(&mut self, now: Instant) {
        let screen = render::draw(self.data, &self.game);
        let current = self.game.counter.current;
        let mut save = self.game.session.save.clone();
        // the run's time as the game it goes on from had it: at the level's
        // start 0, at a copier save its time then (the deaths stay
        // counted; decided 2026-12-17)
        if save.copier && save.level == current {
            self.run_frames = self.copier_frames;
        } else {
            self.run_frames = 0;
            let st = &self.game.level_start;
            save.copier = false;
            save.level = current;
            save.world = self.game.session.world_id;
            save.world_name = self.game.session.world_name.clone();
            (save.score, save.comfort, save.surface, save.favor) = (st.score, st.comfort, st.surface, st.favor);
            (save.ammo, save.inventory) = (st.ammo, st.inventory);
        }
        if let Some(missing) = self.game.continue_game(&save, &self.data.levels, self.assets)
            && !missing.is_empty()
        {
            eprintln!("level {current}: not ported yet: {missing:?}");
        }
        let scenes = scenes::Scenes::new(screen, self.faded, scenes::after_death(&self.game.level, &self.data.world));
        self.screen = Screen::Scene { scenes, after: After::Game(Overlay::None) };
        self.tick = now;
    }

    /// The game's screen with the game area white (under a level's start).
    fn start_screen(&self) -> render::Canvas {
        let mut c = render::draw(self.data, &self.game);
        c.fill(16, 16, 448, 448, 255);
        c
    }

    fn menu_screen(&self, m: &menu::Menu) -> render::Canvas {
        m.draw(self.data, self.fonts).0
    }

    /// The game's start (with the story when `intro`), then the game.
    fn show_game_start(&mut self, intro: bool, now: Instant) {
        let scenes = scenes::Scenes::new(self.start_screen(), self.faded, scenes::game_start(&self.game.level, intro, &self.data.world));
        self.screen = Screen::Scene { scenes, after: After::Game(Overlay::None) };
        self.tick = now;
    }

    /// To the main menu from the screen shown: fade out, the menu, fade in.
    fn back_to_menu(&mut self, screen: render::Canvas, steps: Vec<scenes::Step>, now: Instant) {
        let m = self.new_menu();
        let mut steps = steps;
        steps.push(scenes::Step::FadeOut(8));
        let mut scenes = scenes::Scenes::new(screen, self.faded, steps);
        let mut then = vec![scenes::Step::FadeIn(8)];
        then.extend(scenes::menu_music());
        scenes.then.push_back((self.menu_screen(&m), then, false));
        self.screen = Screen::Scene { scenes, after: After::Menu(Box::new(m), None) };
        self.tick = now;
    }

    /// The options screen, wherever it is open.
    fn options_mut(&mut self) -> Option<&mut options::Screen> {
        match &mut self.screen {
            Screen::Menu { options: Some(o), .. } | Screen::Game(Overlay::Options(o)) => Some(o),
            _ => None,
        }
    }

    fn options(&self) -> Option<&options::Screen> {
        match &self.screen {
            Screen::Menu { options: Some(o), .. } | Screen::Game(Overlay::Options(o)) => Some(o),
            _ => None,
        }
    }

    fn close_options(&mut self) {
        match &mut self.screen {
            Screen::Menu { options, .. } => *options = None,
            Screen::Game(Overlay::Options(_)) => self.screen = Screen::Game(self.pause_under.take().map_or(Overlay::None, Overlay::Pause)),
            _ => {}
        }
    }

    fn save_settings(&self) {
        if let Some(p) = &self.settings_path
            && let Err(err) = self.settings.save(p)
        {
            eprintln!("{}: {err}", p.display());
        }
    }

    /// One pass of the main loop: the events, then the sequences, the menu
    /// and the game frames due by `now`. False: quit.
    pub fn step(&mut self, events: impl IntoIterator<Item = Event>, input: &Input, now: Instant) -> bool {
        let data = self.data;
        let mut jump: Option<usize> = None;
        // a row of the level selection taken
        let mut taken: Option<usize> = None;
        // a row of the WORLDS page taken; a file chosen or dropped to add
        let mut world_taken: Option<usize> = None;
        let mut add_file: Option<PathBuf> = None;
        let mut world_removed: Option<usize> = None;
        // what the pack library's screen was asked for
        let mut shop_action: Option<ouro_ui::online::Action> = None;
        let look = theme::Look { fonts: self.fonts };
        let small_width = |text: &str| ouro_ui::Theme::width(&look, ouro_ui::Role::Small, text);
        // a key or mouse button pressed now (it can end a scrolled picture;
        // one held since before cannot)
        let mut pressed = false;
        let mut action: Option<menu::Action> = None;
        let mut opt_event: Option<options::Event> = None;
        // the game left (the pause menu's Main Menu): kept, the main menu
        let mut leave = false;
        // what the pause menu asks for
        let mut pause_action: Option<pause::Action> = None;
        // the timeline over the game closed
        let mut overlay_closed = false;
        // play on from this snapshot
        let mut rewind: Option<usize> = None;
        // the level selection's rows: the levels and the stories
        let entries = story::entries(data);
        let rows = entries.len();
        for e in events {
            let in_game = matches!(self.screen, Screen::Game(_));
            match e {
                Event::Quit { .. } => {
                    self.keep();
                    return false;
                }
                // (over a balloon or a menu the game waits already)
                Event::Window { win_event: sdl3::event::WindowEvent::FocusLost, .. } if self.pausable() => self.focus_paused = true,
                // a key or a click ends the pause of a lost focus (and does
                // nothing else)
                Event::KeyDown { .. } | Event::MouseButtonDown { .. } if self.focus_paused && in_game => self.focus_paused = false,
                Event::MouseButtonDown { x, y, .. } => {
                    pressed = true;
                    let (x, y) = (x as i32, y as i32);
                    let levels = rows;
                    let tree = self.rewind.tree();
                    if let Some(o) = self.options_mut() {
                        opt_event = opt_event.or(o.mouse(x, y, true));
                    } else {
                        match &mut self.screen {
                            Screen::Menu { page: Some(MenuPage::Levels(l)), .. } => {
                                if let Some(ouro_ui::levels::Choice::Take(k)) = l.mouse(x, y, true, levels, SCREEN) {
                                    taken = Some(k);
                                }
                            }
                            Screen::Menu { page: Some(MenuPage::Worlds(w)), .. } if w.online.borrow().is_some() => {
                                if let Some(shop) = w.online.get_mut() {
                                    shop_action = shop_action.or(shop.screen.mouse(x, y, true, SCREEN));
                                }
                            }
                            Screen::Menu { page: Some(MenuPage::Worlds(w)), .. } => {
                                let rows = w.rows();
                                let browser = w.browser.get_mut();
                                let picked = browser.as_mut().map(|b| b.mouse(x, y, true, SCREEN, &small_width, &crate::worlds::note));
                                match picked {
                                    Some(Some(ouro_ui::browser::Action::Pick(path))) => add_file = Some(path),
                                    Some(Some(ouro_ui::browser::Action::Close)) => *browser = None,
                                    Some(None) => {}
                                    None => {
                                        if let Some(ouro_ui::levels::Choice::Take(k)) = w.list.mouse(x, y, true, rows, SCREEN) {
                                            world_taken = Some(k);
                                        }
                                    }
                                }
                            }
                            Screen::Menu { page: Some(MenuPage::Timeline(t)), .. } | Screen::Game(Overlay::Timeline(t)) => {
                                if let Some(ouro_ui::timeline::Choice::Play(k)) = t.mouse(x, y, true, &tree, SCREEN) {
                                    rewind = Some(k);
                                }
                            }
                            Screen::Menu { menu, .. } => action = action.or(menu.mouse_down(x, y)),
                            Screen::Game(Overlay::Pause(p)) => pause_action = pause_action.or(p.mouse(x, y, true)),
                            _ => {}
                        }
                    }
                }
                Event::MouseMotion { x, y, .. } => {
                    let (x, y) = (x as i32, y as i32);
                    let levels = rows;
                    let tree = self.rewind.tree();
                    if let Some(o) = self.options_mut() {
                        o.mouse(x, y, false);
                    } else {
                        match &mut self.screen {
                            Screen::Menu { page: Some(MenuPage::Levels(l)), .. } => {
                                l.mouse(x, y, false, levels, SCREEN);
                            }
                            Screen::Menu { page: Some(MenuPage::Worlds(w)), .. } if w.online.borrow().is_some() => {
                                if let Some(shop) = w.online.get_mut() {
                                    shop.screen.mouse(x, y, false, SCREEN);
                                }
                            }
                            Screen::Menu { page: Some(MenuPage::Worlds(w)), .. } => {
                                let rows = w.rows();
                                match w.browser.get_mut() {
                                    Some(b) => {
                                        b.mouse(x, y, false, SCREEN, &small_width, &crate::worlds::note);
                                    }
                                    None => {
                                        w.list.mouse(x, y, false, rows, SCREEN);
                                    }
                                }
                            }
                            Screen::Menu { page: Some(MenuPage::Timeline(t)), .. } | Screen::Game(Overlay::Timeline(t)) => {
                                t.mouse(x, y, false, &tree, SCREEN);
                            }
                            Screen::Menu { menu, .. } => menu.mouse_move(x, y),
                            Screen::Game(Overlay::Pause(p)) => {
                                p.mouse(x, y, false);
                            }
                            _ => {}
                        }
                    }
                }
                Event::MouseWheel { y, .. } => match &mut self.screen {
                    Screen::Menu { page: Some(MenuPage::Levels(l)), .. } => l.wheel(y.round() as i32, rows, SCREEN),
                    Screen::Menu { page: Some(MenuPage::Worlds(w)), .. } => {
                        let rows = w.rows();
                        match (w.online.get_mut(), w.browser.get_mut()) {
                            (Some(shop), _) => shop.screen.wheel(y.round() as i32, SCREEN),
                            (None, Some(b)) => b.wheel(y.round() as i32, SCREEN),
                            (None, None) => w.list.wheel(y.round() as i32, rows, SCREEN),
                        }
                    }
                    _ => {}
                },
                // a file dropped on the window over the main menu: added to
                // the worlds
                Event::DropFile { filename, .. } if matches!(self.screen, Screen::Menu { .. }) => add_file = Some(PathBuf::from(filename)),
                Event::MouseButtonUp { x, y, .. } => {
                    if let Screen::Menu { menu, .. } = &mut self.screen {
                        action = action.or(menu.mouse_up(x as i32, y as i32));
                    }
                }
                Event::KeyDown { scancode: Some(sc), repeat: false, .. } if self.options().is_some() => {
                    if let Some(o) = self.options_mut() {
                        opt_event = opt_event.or(o.key(sc, mac_code(sc)));
                    }
                }
                // Delete on the WORLDS page: remove the world chosen (asked
                // first; not the world played, Episode 1 or the last row)
                Event::KeyDown { scancode: Some(Scancode::Delete | Scancode::Backspace), repeat: false, .. }
                    if matches!(&self.screen, Screen::Menu { page: Some(MenuPage::Worlds(w)), .. } if !w.covered()) =>
                {
                    let current = self.worlds.as_ref().and_then(|p| p.current.clone());
                    let on = self.worlds.as_ref().map(|p| p.mods.clone()).unwrap_or_default();
                    let Screen::Menu { page: Some(MenuPage::Worlds(w)), .. } = &mut self.screen else { continue };
                    let k = w.list.selected;
                    if k >= 1 && k <= w.worlds.len() {
                        let i = &w.worlds[k - 1];
                        if Some(&i.id) == current.as_ref() {
                            w.message = Some(("The world played cannot be removed".to_string(), ouro_ui::Ink::Accent));
                        } else if i.is_mod() && on.contains(&i.id) {
                            w.message = Some(("Switch it off to remove it".to_string(), ouro_ui::Ink::Accent));
                        } else {
                            w.removing = Some(k);
                            w.message = None;
                        }
                    }
                }
                // the level selection and the timeline (over the menu or the game)
                Event::KeyDown { scancode: Some(sc), .. }
                    if matches!(self.screen, Screen::Menu { page: Some(_), .. } | Screen::Game(Overlay::Timeline(_))) =>
                {
                    let levels = rows;
                    let tree = self.rewind.tree();
                    let Some(k) = theme::ui_key(sc) else { continue };
                    match &mut self.screen {
                        Screen::Menu { page: page @ Some(MenuPage::Levels(_)), .. } => {
                            let Some(MenuPage::Levels(l)) = page else { continue };
                            match l.key(k, levels, SCREEN) {
                                Some(ouro_ui::levels::Choice::Take(n)) => taken = Some(n),
                                Some(ouro_ui::levels::Choice::Back) => *page = None,
                                None => {}
                            }
                        }
                        Screen::Menu { page: page @ Some(MenuPage::Worlds(_)), .. } => {
                            let Some(MenuPage::Worlds(w)) = page else { continue };
                            let rows = w.rows();
                            if let Some(shop) = w.online.get_mut() {
                                shop_action = shop_action.or(shop.screen.key(k, SCREEN));
                                continue;
                            }
                            // a removal asked: Return removes, another key keeps
                            if let Some(r) = w.removing.take() {
                                if k == ouro_ui::Key::Accept {
                                    world_removed = Some(r);
                                }
                                continue;
                            }
                            let browser = w.browser.get_mut();
                            match browser.as_mut().map(|b| b.key(k, SCREEN, &crate::worlds::note)) {
                                Some(Some(ouro_ui::browser::Action::Pick(path))) => add_file = Some(path),
                                Some(Some(ouro_ui::browser::Action::Close)) => *browser = None,
                                Some(None) => {}
                                None => match w.list.key(k, rows, SCREEN) {
                                    Some(ouro_ui::levels::Choice::Take(n)) => world_taken = Some(n),
                                    Some(ouro_ui::levels::Choice::Back) => *page = None,
                                    None => {}
                                },
                            }
                        }
                        Screen::Menu { page: page @ Some(MenuPage::Timeline(_)), .. } => {
                            let Some(MenuPage::Timeline(t)) = page else { continue };
                            match t.key(k, &tree) {
                                Some(ouro_ui::timeline::Choice::Play(n)) => rewind = Some(n),
                                Some(ouro_ui::timeline::Choice::Back) => *page = None,
                                None => {}
                            }
                        }
                        Screen::Game(o @ Overlay::Timeline(_)) => {
                            let Overlay::Timeline(t) = o else { continue };
                            match t.key(k, &tree) {
                                Some(ouro_ui::timeline::Choice::Play(n)) => rewind = Some(n),
                                Some(ouro_ui::timeline::Choice::Back) => overlay_closed = true,
                                None => {}
                            }
                        }
                        _ => {}
                    }
                }
                // the pause menu: arrows, Return; Escape resumes
                Event::KeyDown { scancode: Some(sc), .. } if matches!(self.screen, Screen::Game(Overlay::Pause(_))) && sc != self.settings.fullscreen_key => {
                    if let Some(k) = theme::ui_key(sc)
                        && let Screen::Game(Overlay::Pause(p)) = &mut self.screen
                    {
                        pause_action = pause_action.or(p.key(k));
                    }
                }
                Event::KeyDown { scancode: Some(sc), repeat: false, .. }
                    if matches!(self.screen, Screen::Menu { .. }) && sc != self.settings.fullscreen_key =>
                {
                    let Screen::Menu { menu: m, .. } = &mut self.screen else { continue };
                    if sc == Scancode::Escape {
                        if m.message.is_none() && !m.credits_open() {
                            return false;
                        }
                        m.key('\x1b');
                    } else if let Some(c) =
                        Keycode::from_scancode(sc, SDL_KMOD_NONE, false).and_then(|k| char::from_u32(k as u32)).filter(char::is_ascii_lowercase)
                    {
                        action = action.or(m.key(c));
                    } else if let Some(k) = theme::ui_key(sc) {
                        action = action.or(m.arrow(k));
                    }
                }
                Event::KeyDown { scancode: Some(sc), keymod, repeat: false, .. } => {
                    if let Screen::Game(Overlay::Balloon(_, since, _)) = &self.screen {
                        // Return / Enter at once, any key after a second
                        if matches!(sc, Scancode::Return | Scancode::KpEnter) || now.saturating_duration_since(*since) >= Duration::from_secs(1) {
                            self.screen = Screen::Game(Overlay::None);
                            self.next = now;
                        }
                        continue;
                    }
                    let scene = matches!(self.screen, Screen::Scene { .. });
                    match sc {
                        _ if scene && sc != self.settings.fullscreen_key => pressed = true,
                        // CheckGameLoopKeys: Escape asks before the game is given
                        // up; the port opens its pause menu instead
                        Scancode::Escape if in_game => self.screen = Screen::Game(Overlay::Pause(self.pause_menu())),
                        // the timeline (rule 5); the game waits
                        Scancode::Backspace if in_game => {
                            let mut view = ouro_ui::timeline::Timeline::default();
                            view.open(&self.rewind.tree(), self.rewind.current());
                            self.screen = Screen::Game(Overlay::Timeline(view));
                        }
                        // Command-I: the options
                        Scancode::I if in_game && keymod.intersects(options_mod()) => {
                            self.screen = Screen::Game(Overlay::Options(options::Screen::new(self.settings.clone())));
                        }
                        _ if sc == self.settings.pause_key && sc != Scancode::CapsLock => self.pause_toggled = !self.pause_toggled,
                        _ if sc == self.settings.fullscreen_key => {
                            self.settings.fullscreen = !self.settings.fullscreen;
                            self.display_changed = true;
                            if let Some(p) = &self.settings_path {
                                let _ = self.settings.save(p);
                            }
                        }
                        Scancode::F8 if in_game => jump = Some((self.level + 1) % data.levels.len()),
                        Scancode::F7 if in_game => jump = Some((self.level + data.levels.len() - 1) % data.levels.len()),
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        if let Some(k) = world_removed {
            self.remove_world(k);
        }
        if let Some(path) = add_file {
            self.add_world(&path);
        }
        if let Some(k) = world_taken {
            self.take_world(k);
        }
        self.get_packs(shop_action);
        match taken.and_then(|k| entries.get(k)) {
            Some(&Entry::Level(n)) => jump = Some(n),
            // a story: played, then back to the selection as it was
            // (a locked one: nothing, the lines under its preview say why)
            Some(&Entry::Story(s)) => self.play_story(s, now),
            None => {}
        }
        if overlay_closed {
            self.close_overlay(now);
        }
        match pause_action {
            Some(pause::Action::Resume) => {
                self.screen = Screen::Game(Overlay::None);
                self.next = now;
            }
            Some(pause::Action::Story(s)) => self.play_story(s, now),
            // the timeline and the options go back to the pause menu
            Some(pause::Action::Timeline) => {
                let mut view = ouro_ui::timeline::Timeline::default();
                view.open(&self.rewind.tree(), self.rewind.current());
                if let Screen::Game(Overlay::Pause(p)) = std::mem::replace(&mut self.screen, Screen::Game(Overlay::Timeline(view))) {
                    self.pause_under = Some(p);
                }
            }
            Some(pause::Action::Options) => {
                let o = options::Screen::new(self.settings.clone());
                if let Screen::Game(Overlay::Pause(p)) = std::mem::replace(&mut self.screen, Screen::Game(Overlay::Options(o))) {
                    self.pause_under = Some(p);
                }
            }
            // rule 4: the game kept, the main menu
            Some(pause::Action::MainMenu) => leave = true,
            Some(pause::Action::Quit) => {
                self.keep();
                return false;
            }
            None => {}
        }
        if let Some(n) = jump {
            // F7 / F8, or a level of the level selection: a game from it
            let from_menu = matches!(self.screen, Screen::Menu { .. });
            self.begin(n);
            self.show_game_start(from_menu, now);
        }
        if let Some(k) = rewind {
            self.rewind_to(k, now);
        }
        if let Screen::Scene { scenes: sc, after } = &mut self.screen {
            sc.music_faded = self.music_faded;
            if pressed {
                sc.skip();
            }
            self.press_pending |= pressed;
            while self.tick <= now && !sc.done() {
                sc.tick(data, std::mem::take(&mut self.press_pending));
                for c in std::mem::take(&mut sc.music) {
                    match c {
                        scenes::MusicCommand::Play(id) => self.mixer.music(id),
                        scenes::MusicCommand::Fade { out, ticks } => self.mixer.fade_music(out, ticks),
                    }
                }
                self.tick += TICK;
            }
            self.music_faded = sc.music_faded;
            if sc.done() {
                self.press_pending = false;
                self.faded = sc.dark >= 256;
                self.screen = match std::mem::replace(after, After::Game(Overlay::None)) {
                    After::Menu(menu, page) => Screen::Menu { menu: *menu, options: None, page },
                    After::Game(o) => Screen::Game(o),
                };
                self.next = now;
            }
        }
        // the main menu: its ticks, sounds and what it asks for
        if let Screen::Menu { menu: m, .. } = &mut self.screen {
            while self.tick <= now {
                action = action.or(m.tick(data));
                self.tick += TICK;
            }
            self.mixer.events(&std::mem::take(&mut m.sounds), false);
        }
        if let Some(e) = opt_event
            && let Some(o) = self.options()
        {
            self.settings = o.settings.clone();
            self.display_changed = true;
            self.mixer.set_volume(self.settings.volume);
            self.mixer.set_music_volume(self.settings.music_volume);
            if e == options::Event::Done {
                self.save_settings();
                self.close_options();
                self.next = now;
            }
        }
        match action {
            Some(menu::Action::Options) => {
                if let Screen::Menu { options, .. } = &mut self.screen {
                    *options = Some(options::Screen::new(self.settings.clone()));
                }
            }
            Some(menu::Action::NewGame) => {
                self.begin(0);
                self.show_game_start(true, now);
            }
            Some(menu::Action::Levels) => {
                let l = self.level_selection();
                if let Screen::Menu { page, .. } = &mut self.screen {
                    *page = Some(l);
                }
            }
            Some(menu::Action::Worlds) => {
                let w = self.worlds_page(None, None);
                if let Screen::Menu { page, .. } = &mut self.screen {
                    *page = w;
                }
            }
            Some(menu::Action::Timeline) => {
                self.load_snapshots();
                let mut view = ouro_ui::timeline::Timeline::default();
                view.open(&self.rewind.tree(), self.rewind.current());
                if let Screen::Menu { page, .. } = &mut self.screen {
                    *page = Some(MenuPage::Timeline(view));
                }
            }
            // Continue (rule 4): the game kept when it was left
            Some(menu::Action::Continue) if self.load_kept() => self.resume(now),
            // else ContinueGame with the record saved in this session (a
            // copier save without the story)
            Some(menu::Action::Continue) => {
                // HARRY_SAVE=<file> continues from that record instead (for
                // testing, e.g. the saves of `ouro-harry-repro`)
                let saved = match std::env::var_os("HARRY_SAVE") {
                    Some(p) => std::fs::read(p).ok(),
                    None => self.save_path.as_ref().filter(|_| self.have_save).and_then(|p| std::fs::read(p).ok()),
                };
                if let Some(sg) = saved.map(|b| SaveGame::from_bytes(&b))
                    && let Some(missing) = self.game.continue_game(&sg, &data.levels, self.assets)
                {
                    self.level = (sg.level as usize).saturating_sub(1);
                    if !missing.is_empty() {
                        eprintln!("level {}: not ported yet: {missing:?}", self.level + 1);
                    }
                    self.show_game_start(!sg.copier, now);
                }
            }
            Some(menu::Action::Quit) => {
                self.keep();
                return false;
            }
            None => {}
        }
        if leave {
            self.keep();
            self.in_game = false;
            self.back_to_menu(render::draw(data, &self.game), Vec::new(), now);
        }
        // the map closes with its key once 12 ticks have passed
        if let Screen::Game(Overlay::Map(since)) = self.screen
            && now.saturating_duration_since(since) >= TICK * 12
            && input.held.down(self.settings.map_key)
        {
            self.screen = Screen::Game(Overlay::None);
            self.next = now;
        }
        // the pause: its sound (snd 198) as it starts; when it ends the
        // game goes on from now
        let in_game = matches!(self.screen, Screen::Game(_));
        let caps = self.settings.pause_key == Scancode::CapsLock && input.caps_lock;
        let paused = self.pausable() && (caps || self.pause_toggled || self.focus_paused);
        if paused && !self.paused {
            self.mixer.events(
                &[harry_core::sound::SoundEvent::Play {
                    id: 198,
                    left: 0x100,
                    right: 0x100,
                    rate: harry_core::sound::RATE,
                    channel: harry_core::sound::Channel::Effect,
                    handle: 0,
                }],
                false,
            );
        } else if !paused && self.paused {
            self.next = now;
        }
        self.paused = paused;
        if !in_game {
            (self.pause_toggled, self.focus_paused) = (false, false);
        }
        // the settings the game reads
        self.game.prefs.scroll = self.settings.camera;
        self.game.prefs.autosave = self.settings.autosave;
        self.game.prefs.bindings = self.settings.bindings;
        while matches!(self.screen, Screen::Game(Overlay::None)) && !paused && self.next <= now {
            self.next += FRAME;
            self.game_frame(&input.held, now);
        }
        true
    }

    /// One frame of the game with the keys held.
    fn game_frame(&mut self, keys: &KeyMap, now: Instant) {
        let (data, fonts) = (self.data, self.fonts);
        let mut asked = None;
        let mut show = |b: &Balloon| {
            asked = balloon::place(b, data, fonts);
            asked.is_some()
        };
        // CopierSave's dialog is not ported: at the copier Harry saves
        let mut save = || true;
        self.game.audio.playing = self.mixer.playing();
        // the picture behind a balloon this frame may show (a clone costs
        // a few microseconds)
        let before = Box::new(self.game.clone());
        let end = self.game.frame(keys, self.assets, &mut show, &mut save);
        self.frames_run += 1;
        self.frames += 1;
        self.run_frames += 1;
        // CheckGameLoopKeys: the map key (not again for 6 passes)
        self.map_cooldown = self.map_cooldown.saturating_sub(1);
        if keys.down(self.settings.map_key) && self.map_cooldown == 0 {
            self.screen = Screen::Game(Overlay::Map(now));
            self.map_cooldown = 6;
        }
        self.mixer.events(&self.game.sounds, self.game.level.own_sounds);
        if self.game.sounds.iter().any(|e| matches!(e, harry_core::sound::SoundEvent::FadeMusicOut(_))) {
            self.music_faded = true;
        }
        self.score.step(self.game.g.score);
        if let Some(b) = asked {
            self.screen = Screen::Game(Overlay::Balloon(b, now, before));
        }
        match end {
            FrameEnd::Running => {
                // a copier save is a snapshot of its own (rule 6)
                if self.game.session.save_pending && self.game.session.save.copier {
                    self.copier_frames = self.run_frames;
                    self.take_snapshot(true);
                } else if self.rewind.due(self.frames) {
                    self.take_snapshot(false);
                }
            }
            FrameEnd::LevelDone => {
                // the level's run (rule 3)
                self.records.add(self.level as i32 + 1, self.run_frames, self.run_deaths);
                self.run_frames = 0;
                self.run_deaths = 0;
                // the screen as the level ended, under the sequence
                let (screen, old) = (render::draw(data, &self.game), self.game.level.clone());
                let heard = self.game.sounds.len();
                let up = self.game.up_level(&data.levels, self.assets);
                // UpLevel's jingle (4800)
                self.mixer.events(&self.game.sounds[heard..], old.own_sounds);
                match up {
                    (UpLevel::Next, missing) => {
                        self.level = (self.game.counter.current as usize).saturating_sub(1);
                        if !missing.is_empty() {
                            eprintln!("level {}: not ported yet: {missing:?}", self.level + 1);
                        }
                        let scenes = scenes::Scenes::new(screen, self.faded, scenes::up_level(&old, &self.game.level, &data.world));
                        self.screen = Screen::Scene { scenes, after: After::Game(Overlay::None) };
                        self.tick = now;
                    }
                    // after Win the main menu; the game is over
                    (UpLevel::Won, _) => {
                        self.forget();
                        self.back_to_menu(screen, scenes::win(&data.world), now);
                    }
                }
            }
            // GameLoop's end (the original: EndLevelEffect, the main menu,
            // AskToContinue): the level again (rule 1)
            FrameEnd::Died => {
                self.deaths += 1;
                self.run_deaths += 1;
                self.restart_after_death(now);
            }
        }
        if std::mem::take(&mut self.game.session.save_pending) {
            // SaveSG: the record, dated, to the save file
            self.game.session.save.date = mac_seconds();
            if let Some(p) = &self.save_path {
                match std::fs::write(p, self.game.session.save.to_bytes()) {
                    Ok(()) => self.have_save = true,
                    Err(e) => eprintln!("{}: {e}", p.display()),
                }
            }
        }
    }

    /// The picture to show, its texts and how dark (of 256) it is.
    pub fn compose(&self) -> (render::Canvas, Vec<text::Line>, i32) {
        let (data, fonts) = (self.data, self.fonts);
        let dark = if self.faded { 256 } else { 0 };
        match &self.screen {
            Screen::Scene { scenes: sc, .. } => {
                // the sequence's picture; the panel's texts when it shows them
                let mut lines = if sc.texts { picture(data, &self.game, &self.score, None, self.deaths).1 } else { Vec::new() };
                let mut image = sc.image.clone();
                if let Some(card) = &sc.card {
                    lines.extend(scenes::card_lines(card, fonts, &mut image));
                }
                (image, lines, sc.dark)
            }
            Screen::Menu { menu, options, page } => {
                let look = theme::Look { fonts };
                if let Some(o) = options {
                    let mut c = render::Canvas::new(640, 480, 255);
                    let l = o.draw(&mut c, &look, &key_name);
                    return (c, l, dark);
                }
                match page {
                    Some(MenuPage::Worlds(w)) => {
                        let mut c = render::Canvas::new(640, 480, 255);
                        if let Some(b) = w.browser.borrow_mut().as_mut() {
                            let l = b.draw(&look, &mut c, SCREEN);
                            return (c, l, dark);
                        }
                        if let Some(shop) = w.online.borrow_mut().as_mut() {
                            let l = shop.draw(&look, &mut c, SCREEN, |c, r, shown| match shown {
                                Some(p) => theme::scaled_into(c, r, p),
                                None => c.fill(r.left, r.top, r.right - r.left, r.bottom - r.top, 255),
                            });
                            return (c, l, dark);
                        }
                        let current = self.worlds.as_ref().and_then(|p| p.current.as_deref());
                        let mut rows = vec![ouro_ui::levels::Row { number: None, name: "Episode 1".into(), done: current.is_none(), locked: false }];
                        let on = self.worlds.as_ref().map(|p| p.mods.clone()).unwrap_or_default();
                        rows.extend(w.worlds.iter().map(|i| {
                            if i.is_mod() {
                                ouro_ui::levels::Row { number: None, name: format!("Graphics: {}", i.name), done: on.contains(&i.id), locked: false }
                            } else {
                                ouro_ui::levels::Row { number: None, name: i.name.clone(), done: current == Some(i.id.as_str()), locked: false }
                            }
                        }));
                        rows.push(ouro_ui::levels::Row { number: None, name: "Add from a file...".into(), done: false, locked: false });
                        rows.push(ouro_ui::levels::Row { number: None, name: "Get packs online...".into(), done: false, locked: false });
                        let preview = self.world_preview(w);
                        let details = self.world_details(w);
                        let l = w.list.draw(&look, &mut c, SCREEN, "Worlds & Graphics", &rows, &details, |c, r| match &preview {
                            Some(p) => theme::scaled_into(c, r, p),
                            None => c.fill(r.left, r.top, r.right - r.left, r.bottom - r.top, 255),
                        });
                        (c, l, dark)
                    }
                    Some(MenuPage::Levels(levels)) => {
                        let mut c = render::Canvas::new(640, 480, 255);
                        let entries = story::entries(data);
                        let done = |n: usize| self.records.done(n as i32);
                        let rows: Vec<_> = entries
                            .iter()
                            .map(|&e| match e {
                                Entry::Level(k) => {
                                    ouro_ui::levels::Row { number: Some(k as i32 + 1), name: data.levels[k].name.clone(), done: done(k + 1), locked: false }
                                }
                                Entry::Story(s) => ouro_ui::levels::Row { number: None, name: story::title(s), done: false, locked: !self.story_unlocked(s) },
                            })
                            .collect();
                        let entry = entries[levels.selected.min(entries.len() - 1)];
                        // the chosen level: its records; the chosen story:
                        // what unlocks it
                        let (details, open) = match entry {
                            Entry::Level(k) => (self.records.lines(k as i32 + 1), true),
                            Entry::Story(s) if self.story_unlocked(s) => (vec![("Story: Return plays it".to_string(), ouro_ui::Ink::Normal)], true),
                            Entry::Story(s) => {
                                let n = story::needs(data, s).unwrap_or(1);
                                (vec![(format!("Finish level {n} to unlock"), ouro_ui::Ink::Normal), ("this story.".to_string(), ouro_ui::Ink::Normal)], false)
                            }
                        };
                        let preview = open.then(|| self.preview(entry));
                        let mut l = levels.draw(&look, &mut c, SCREEN, "Levels", &rows, &details, |c, r| match &preview {
                            Some(p) => theme::scaled_into(c, r, p),
                            None => c.fill(r.left, r.top, r.right - r.left, r.bottom - r.top, 255),
                        });
                        if !open {
                            use ouro_ui::Theme;
                            let r = ouro_ui::levels::layout(SCREEN).preview;
                            let w = look.width(ouro_ui::Role::Row, "Locked");
                            l.push(look.text(
                                (r.left + r.right) as f32 / 2.0 - w / 2.0,
                                ((r.top + r.bottom) / 2 + 4) as f32,
                                ouro_ui::Role::Row,
                                ouro_ui::Ink::Dim,
                                "Locked",
                            ));
                        }
                        (c, l, dark)
                    }
                    Some(MenuPage::Timeline(view)) => self.timeline_picture(view, &look, dark),
                    None => {
                        let (c, l) = menu.draw(data, fonts);
                        (c, l, dark)
                    }
                }
            }
            Screen::Game(overlay) => {
                let (shown, game) = match overlay {
                    Overlay::Balloon(b, _, before) => (Some(b), &**before),
                    _ => (None, &self.game),
                };
                if let Overlay::Timeline(view) = overlay {
                    return self.timeline_picture(view, &theme::Look { fonts }, dark);
                }
                let (mut c, mut l) = picture(data, game, &self.score, shown, self.deaths);
                if let Overlay::Options(o) = overlay {
                    // over the whole screen; the game waits
                    c = render::Canvas::new(640, 480, 255);
                    l = o.draw(&mut c, &theme::Look { fonts }, &key_name);
                } else if self.paused
                    && let Some(p) = data.pictures.get(&4921)
                {
                    self.draw_pause(&mut c, &mut l, p);
                }
                if let Overlay::Map(_) = overlay {
                    render::draw_map(&mut c, data, &self.game);
                }
                if let Overlay::Pause(p) = overlay {
                    p.draw(data, &mut c);
                }
                (c, l, dark)
            }
        }
    }

    /// The timeline over the whole screen: the chosen snapshot's picture.
    fn timeline_picture(&self, view: &ouro_ui::timeline::Timeline, look: &theme::Look, dark: i32) -> (render::Canvas, Vec<text::Line>, i32) {
        let mut c = render::Canvas::new(640, 480, 255);
        let chosen = view.chosen.and_then(|k| self.rewind.get(k)).and_then(|n| theme::from_png(&n.picture));
        let info = view.chosen.map(|k| self.rewind.info(k)).unwrap_or_default();
        let l = view.draw(look, &mut c, SCREEN, &self.rewind.tree(), self.rewind.current(), &info, |c, r| {
            if let Some(p) = &chosen {
                theme::scaled_into(c, r, p);
            }
        });
        (c, l, dark)
    }

    /// Pause: PICT 4921 at (128, 192), over the game area's middle, with its
    /// "Press CAPS LOCK To Resume" (rows 64–82) replaced when something else
    /// goes on.
    fn draw_pause(&self, c: &mut render::Canvas, l: &mut Vec<text::Line>, p: &harry_data::Image) {
        c.draw_picture(p, 128, 192);
        let hint = if self.focus_paused {
            Some("Press any key to resume".to_string())
        } else if self.settings.pause_key != Scancode::CapsLock {
            Some(format!("Press {} to resume", self.settings.pause_key.name()))
        } else {
            None
        };
        if let Some(hint) = hint {
            if let Some(grey) = p.get(20, 60) {
                c.fill(128 + 6, 192 + 62, 213, 22, grey);
            }
            let w = self.fonts.width(text::Face::HelveticaBold, 14.0, &hint);
            l.push(text::Line {
                x: 128.0 + (225.0 - w) / 2.0,
                baseline: 192.0 + 79.0,
                size: 14.0,
                face: text::Face::HelveticaBold,
                color: [0; 3],
                text: hint,
            });
        }
    }

    /// Whether the game's pause can show: nothing over the game but the
    /// map. Over a balloon, the pause menu, the options or the timeline the
    /// game waits already, and the pause picture would cover them (a
    /// balloon's text drawn through it).
    fn pausable(&self) -> bool {
        matches!(self.screen, Screen::Game(Overlay::None | Overlay::Map(_)))
    }

    /// What shows, for the tests: "scene", "menu" (with "+options") or
    /// "game" with what is over it.
    #[cfg(test)]
    pub fn describe(&self) -> String {
        match &self.screen {
            Screen::Scene { .. } => "scene".into(),
            Screen::Menu { options, page, .. } => match (options, page) {
                (Some(_), _) => "menu+options",
                (None, Some(MenuPage::Levels(_))) => "menu+levels",
                (None, Some(MenuPage::Worlds(w))) if w.browser.borrow().is_some() => "menu+worlds+files",
                (None, Some(MenuPage::Worlds(w))) if w.online.borrow().is_some() => "menu+worlds+online",
                (None, Some(MenuPage::Worlds(_))) => "menu+worlds",
                (None, Some(MenuPage::Timeline(_))) => "menu+timeline",
                (None, None) => "menu",
            }
            .into(),
            Screen::Game(o) => {
                let paused = if self.paused { "+paused" } else { "" };
                match o {
                    Overlay::None => format!("game{paused}"),
                    Overlay::Pause(_) => format!("game+pause{paused}"),
                    Overlay::Options(_) => format!("game+options{paused}"),
                    Overlay::Timeline(_) => format!("game+timeline{paused}"),
                    Overlay::Map(_) => format!("game{paused}+map"),
                    Overlay::Balloon(..) => format!("game{paused}+balloon"),
                }
            }
        }
    }

    /// When the main loop should run again: the next tick of a sequence or
    /// the menu, else the next game frame.
    pub fn wake(&self) -> Instant {
        if matches!(self.screen, Screen::Game(_)) { self.next } else { self.tick }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::hash::{Hash, Hasher};

    fn key(sc: Scancode, keymod: Mod) -> Event {
        Event::KeyDown { timestamp: 0, window_id: 0, keycode: None, scancode: Some(sc), keymod, repeat: false, which: 0, raw: 0 }
    }

    /// Runs an `App` on a made-up clock; `APP_TRACE=1` prints what shows
    /// and a hash of the picture after each step (to compare two versions).
    struct Driver<'a> {
        app: App<'a>,
        now: Instant,
        input: Input,
        steps: usize,
    }

    impl Driver<'_> {
        fn step(&mut self, events: Vec<Event>) -> bool {
            let go = self.app.step(events, &self.input, self.now);
            self.steps += 1;
            if std::env::var_os("APP_TRACE").is_some() {
                let (image, lines, dark) = self.app.compose();
                let mut h = std::collections::hash_map::DefaultHasher::new();
                image.pixels.hash(&mut h);
                format!("{lines:?}").hash(&mut h);
                dark.hash(&mut h);
                eprintln!("TRACE {} {} {:016x}", self.steps, self.app.describe(), h.finish());
            }
            go
        }

        /// Time passes, a tick at a time.
        fn run(&mut self, d: Duration) {
            let end = self.now + d;
            while self.now < end {
                self.now += TICK;
                assert!(self.step(Vec::new()));
            }
        }

        fn press(&mut self, sc: Scancode, keymod: Mod) -> bool {
            self.step(vec![key(sc, keymod)])
        }

        /// Until the game shows (keys end the pictures), at most `limit`.
        fn until_game(&mut self, limit: Duration) {
            let end = self.now + limit;
            while self.app.describe() != "game" {
                assert!(self.now < end, "still {} after {limit:?}", self.app.describe());
                self.run(Duration::from_millis(500));
                if self.app.describe() == "scene" {
                    self.press(Scancode::Space, Mod::NOMOD);
                }
            }
        }
    }

    #[test]
    fn a_game_from_the_menu_with_everything_over_it() {
        let Ok(data) = harry_data::pack::read(crate::BUNDLED) else { return };
        let loaded = crate::Loaded::new(&data).unwrap();
        let face_bounds = |f: i16| data.faces.get(&f).map_or([0; 4], |x| x.bounds);
        let assets = loaded.assets(&face_bounds);
        let fonts = text::Fonts::load();
        let t0 = Instant::now();
        let game = start_game(&data, &assets, 0, PlayerGlobals::new_game(), 1);
        let settings = options::Settings::default();
        let app = App::new(&data, &assets, &fonts, settings, None, None, audio::Mixer::silent(&data), game, 0, false, t0);
        let mut d = Driver { app, now: t0, input: Input::default(), steps: 0 };
        let cmd = options_mod();

        // the first start: the logo, the loading screen with its bar, the
        // menu; a key goes on to the menu at once (fading in)
        assert_eq!(d.app.describe(), "scene");
        d.run(Duration::from_millis(1500));
        dump(&d, "start_up_logo");
        d.run(Duration::from_millis(2000));
        dump(&d, "start_up_loading");
        assert_eq!(d.app.describe(), "scene");
        d.press(Scancode::Space, Mod::NOMOD);
        d.run(Duration::from_millis(500));
        assert_eq!(d.app.describe(), "menu");

        // the next start: the menu at once, fading in
        let game = start_game(&data, &assets, 0, PlayerGlobals::new_game(), 1);
        let settings = options::Settings { start_up_seen: true, ..Default::default() };
        let app = App::new(&data, &assets, &fonts, settings, None, None, audio::Mixer::silent(&data), game, 0, false, d.now);
        let mut d = Driver { app, now: d.now, input: Input::default(), steps: 0 };
        assert_eq!(d.app.describe(), "scene");
        d.run(Duration::from_millis(500));
        assert_eq!(d.app.describe(), "menu");
        dump(&d, "menu");
        // Preferences: the options over the menu, closed with Escape
        d.press(Scancode::P, Mod::NOMOD);
        d.run(Duration::from_secs(1));
        assert_eq!(d.app.describe(), "menu+options");
        d.press(Scancode::Escape, Mod::NOMOD);
        assert_eq!(d.app.describe(), "menu");

        // New Game: the story and the level's start, then the game
        d.press(Scancode::N, Mod::NOMOD);
        d.run(Duration::from_secs(1));
        assert_eq!(d.app.describe(), "scene");
        d.until_game(Duration::from_secs(120));
        let frames = |d: &Driver| d.app.frames_run;
        let f = frames(&d);
        d.run(Duration::from_secs(1));
        assert!(frames(&d) >= f + 29, "the game runs at 30 frames a second ({} in a second)", frames(&d) - f);

        // Backspace: the timeline (a snapshot at the start), the game waits;
        // Escape goes on
        d.press(Scancode::Backspace, Mod::NOMOD);
        assert_eq!(d.app.describe(), "game+timeline");
        assert!(!d.app.rewind.is_empty(), "a snapshot at the level's start");
        let f = frames(&d);
        d.run(Duration::from_millis(500));
        assert_eq!(frames(&d), f, "the game waits");
        d.press(Scancode::Escape, Mod::NOMOD);
        d.run(Duration::from_millis(500));
        assert_eq!(d.app.describe(), "game");
        assert!(frames(&d) > f);

        // caps lock pauses while locked
        d.input.caps_lock = true;
        d.run(Duration::from_millis(100));
        assert_eq!(d.app.describe(), "game+paused");
        let f = frames(&d);
        d.run(Duration::from_millis(500));
        assert_eq!(frames(&d), f);
        d.input.caps_lock = false;
        d.run(Duration::from_millis(500));
        assert_eq!(d.app.describe(), "game");
        assert!(frames(&d) > f);

        // losing the focus pauses until a key
        d.step(vec![Event::Window { timestamp: 0, window_id: 0, win_event: sdl3::event::WindowEvent::FocusLost }]);
        d.run(Duration::from_millis(100));
        assert_eq!(d.app.describe(), "game+paused");
        d.press(Scancode::LShift, Mod::NOMOD);
        d.run(Duration::from_millis(100));
        assert_eq!(d.app.describe(), "game");

        // Command-I: the options over the game, which waits
        d.press(Scancode::I, cmd);
        assert_eq!(d.app.describe(), "game+options");
        let f = frames(&d);
        d.run(Duration::from_millis(500));
        assert_eq!(frames(&d), f);
        d.press(Scancode::Escape, Mod::NOMOD);
        d.run(Duration::from_millis(100));
        assert_eq!(d.app.describe(), "game");

        // over a balloon losing the focus does not pause (the balloon
        // waits for a key already); the pause key's pause waits until it
        // is closed
        let shown = balloon::Shown { x: 100, y: 100, height: 40, lines: vec!["A balloon".into()] };
        d.app.screen = Screen::Game(Overlay::Balloon(shown, d.now, Box::new(d.app.game.clone())));
        d.step(vec![Event::Window { timestamp: 0, window_id: 0, win_event: sdl3::event::WindowEvent::FocusLost }]);
        d.input.caps_lock = true;
        d.run(Duration::from_millis(100));
        assert_eq!(d.app.describe(), "game+balloon");
        d.press(Scancode::Return, Mod::NOMOD);
        d.run(Duration::from_millis(100));
        assert_eq!(d.app.describe(), "game+paused", "caps lock still locked");
        d.input.caps_lock = false;
        d.run(Duration::from_millis(100));
        assert_eq!(d.app.describe(), "game");
        // nor over the pause menu
        d.press(Scancode::Escape, Mod::NOMOD);
        d.step(vec![Event::Window { timestamp: 0, window_id: 0, win_event: sdl3::event::WindowEvent::FocusLost }]);
        d.run(Duration::from_millis(100));
        assert_eq!(d.app.describe(), "game+pause");
        d.press(Scancode::Escape, Mod::NOMOD);
        d.run(Duration::from_millis(100));
        assert_eq!(d.app.describe(), "game");

        // the map opens with its key and closes with it after 12 ticks
        d.input.held.press(d.app.settings.map_key);
        d.run(Duration::from_millis(100));
        d.input.held = KeyMap::default();
        assert_eq!(d.app.describe(), "game+map");
        let f = frames(&d);
        d.run(Duration::from_secs(1));
        assert_eq!((d.app.describe().as_str(), frames(&d)), ("game+map", f));
        d.input.held.press(d.app.settings.map_key);
        d.run(Duration::from_millis(50));
        d.input.held = KeyMap::default();
        assert_eq!(d.app.describe(), "game");

        // F8: the next level, after its start
        d.press(Scancode::F8, Mod::NOMOD);
        assert_eq!(d.app.describe(), "scene");
        assert_eq!(d.app.game.counter.current, 2);
        d.until_game(Duration::from_secs(60));

        // Escape: the pause menu, the game waits; Escape again plays on
        d.press(Scancode::Escape, Mod::NOMOD);
        assert_eq!(d.app.describe(), "game+pause");
        let f = frames(&d);
        d.run(Duration::from_millis(500));
        assert_eq!(frames(&d), f, "the game waits");
        d.press(Scancode::Escape, Mod::NOMOD);
        d.run(Duration::from_millis(100));
        assert_eq!(d.app.describe(), "game");
        // its Main Menu: the game is left (kept for Continue), back to the
        // menu; L the level selection, Escape back
        d.press(Scancode::Escape, Mod::NOMOD);
        d.press(Scancode::End, Mod::NOMOD);
        d.press(Scancode::Up, Mod::NOMOD);
        d.press(Scancode::Return, Mod::NOMOD);
        assert_eq!(d.app.describe(), "scene");
        d.run(Duration::from_secs(3));
        assert_eq!(d.app.describe(), "menu");
        d.press(Scancode::L, Mod::NOMOD);
        // (the LEVELS button is drawn pressed for 10 ticks)
        d.run(Duration::from_millis(200));
        assert_eq!(d.app.describe(), "menu+levels");
        d.press(Scancode::Escape, Mod::NOMOD);
        assert_eq!(d.app.describe(), "menu");
        // Escape in the menu quits
        assert!(!d.press(Scancode::Escape, Mod::NOMOD));
    }

    /// A balloon goes over the game as it was before the frame that showed
    /// it, as the original paints it onto the window's last picture. Level 5
    /// shows Dr. Ubermann's memo while the view still moves toward Harry, so
    /// the picture behind it is one view step short of the game's.
    #[test]
    fn a_balloon_goes_over_the_last_picture() {
        let Ok(data) = harry_data::pack::read(crate::BUNDLED) else { return };
        let loaded = crate::Loaded::new(&data).unwrap();
        let face_bounds = |f: i16| data.faces.get(&f).map_or([0; 4], |x| x.bounds);
        let assets = loaded.assets(&face_bounds);
        let fonts = text::Fonts::load();
        let now = Instant::now();
        let game = start_game(&data, &assets, 4, PlayerGlobals::new_game(), 1);
        let settings = options::Settings::default();
        let mut app = App::new(&data, &assets, &fonts, settings, None, None, audio::Mixer::silent(&data), game, 4, false, now);
        app.screen = Screen::Game(Overlay::None);
        for _ in 0..300 {
            let last = serde_json::to_vec(&app.game).unwrap();
            app.game_frame(&KeyMap::default(), now);
            if let Screen::Game(Overlay::Balloon(_, _, before)) = &app.screen {
                assert_eq!(serde_json::to_vec(&**before).unwrap(), last, "the game before the balloon's frame");
                assert_ne!(before.view.corner, app.game.view.corner, "the view moved in that frame");
                return;
            }
        }
        panic!("no balloon in level 5's first 300 frames");
    }

    /// A game kept as JSON plays on exactly as the one it was made from
    /// (Continue and rewind keep the core's state so).
    #[test]
    fn a_kept_game_plays_on_the_same() {
        let Ok(data) = harry_data::pack::read(crate::BUNDLED) else { return };
        let loaded = crate::Loaded::new(&data).unwrap();
        let face_bounds = |f: i16| data.faces.get(&f).map_or([0; 4], |x| x.bounds);
        let assets = loaded.assets(&face_bounds);
        let mut game = start_game(&data, &assets, 2, PlayerGlobals::new_game(), 7);
        let b = game.prefs.bindings;
        let keys = [b.left, b.right, b.scoot, b.inch, b.kick];
        let held = |f: usize| {
            let mut k = KeyMap::default();
            k.press(keys[f / 13 % keys.len()]);
            k
        };
        let mut no_balloon = |_: &Balloon| false;
        let mut save = || true;
        for f in 0..300 {
            game.frame(&held(f), &assets, &mut no_balloon, &mut save);
        }
        let json = serde_json::to_vec(&game).unwrap();
        eprintln!("a game as JSON: {} bytes", json.len());
        let packed = miniz_oxide_size(&json);
        eprintln!("deflated: {packed} bytes");
        let mut copy: Game = serde_json::from_slice(&json).unwrap();
        for f in 300..700 {
            game.frame(&held(f), &assets, &mut no_balloon, &mut save);
            copy.frame(&held(f), &assets, &mut no_balloon, &mut save);
        }
        assert_eq!(serde_json::to_vec(&game).unwrap(), serde_json::to_vec(&copy).unwrap());
    }

    fn miniz_oxide_size(json: &[u8]) -> usize {
        let mut r: ouro_play::rewind::Rewind<serde_json::Value> = ouro_play::rewind::Rewind::new(1, 1);
        r.take(0, &serde_json::from_slice(json).unwrap(), Vec::new(), String::new());
        r.get(0).unwrap().state.as_ref().unwrap().len()
    }

    /// Rule 1: a death starts the level again (no game over), counted;
    /// rule 3: the level selection starts a level.
    #[test]
    fn a_death_starts_the_level_again() {
        let Ok(data) = harry_data::pack::read(crate::BUNDLED) else { return };
        let loaded = crate::Loaded::new(&data).unwrap();
        let face_bounds = |f: i16| data.faces.get(&f).map_or([0; 4], |x| x.bounds);
        let assets = loaded.assets(&face_bounds);
        let fonts = text::Fonts::load();
        let t0 = Instant::now();
        let game = start_game(&data, &assets, 0, PlayerGlobals::new_game(), 1);
        let app = App::new(&data, &assets, &fonts, options::Settings { start_up_seen: true, ..Default::default() }, None, None, audio::Mixer::silent(&data), game, 0, false, t0);
        let mut d = Driver { app, now: t0, input: Input::default(), steps: 0 };
        d.run(Duration::from_secs(3));
        // the level selection: level 3
        d.press(Scancode::L, Mod::NOMOD);
        // (the LEVELS button is drawn pressed for 10 ticks)
        d.run(Duration::from_millis(200));
        d.press(Scancode::Down, Mod::NOMOD);
        d.press(Scancode::Down, Mod::NOMOD);
        d.press(Scancode::Return, Mod::NOMOD);
        d.until_game(Duration::from_secs(120));
        assert_eq!(d.app.game.counter.current, 3);
        let score = d.app.game.g.score;
        // comfort gone: Harry dies
        d.app.game.g.comfort = 0;
        // the meter runs down, Harry's death takes 110 frames
        for _ in 0..100 {
            if d.app.deaths > 0 {
                break;
            }
            d.run(Duration::from_millis(100));
        }
        assert_eq!(d.app.deaths, 1);
        assert_eq!(d.app.describe(), "scene", "EndLevelEffect and the level's start");
        d.until_game(Duration::from_secs(120));
        assert_eq!((d.app.game.counter.current, d.app.game.g.comfort, d.app.game.g.score), (3, 72, score), "the level again as it began");
        let (_, lines, _) = d.app.compose();
        assert!(lines.iter().any(|l| l.text == "Deaths: 1"));
        // the level from its start: the run's time from 0, its death counted
        assert!(d.app.run_frames < 30, "the run's time started again: {}", d.app.run_frames);
        assert_eq!(d.app.run_deaths, 1);
        // from a copier save the run's time goes on
        d.run(Duration::from_secs(2));
        d.app.game.copier_save_game(1);
        d.run(Duration::from_secs(2));
        let before = d.app.run_frames;
        assert!(before > 30, "{before}");
        d.app.game.g.comfort = 0;
        for _ in 0..100 {
            if d.app.deaths > 1 {
                break;
            }
            d.run(Duration::from_millis(100));
        }
        assert_eq!(d.app.deaths, 2);
        d.until_game(Duration::from_secs(120));
        let at_copier = d.app.copier_frames;
        assert!(at_copier > 30 && at_copier < before, "{at_copier}");
        assert!(d.app.run_frames >= at_copier && d.app.run_frames < before, "the run's time from the copier's: {} ({at_copier}, {before})", d.app.run_frames);
        assert_eq!(d.app.run_deaths, 2);
    }

    /// A picture of the app now, with HARRY_SCENE_DUMP=<dir>.
    fn dump(d: &Driver, name: &str) {
        if let Ok(dir) = std::env::var("HARRY_SCENE_DUMP") {
            let (c, lines, dark) = d.app.compose();
            crate::write_picture(&std::path::Path::new(&dir).join(format!("{name}.bmp")), &c, &lines, dark, d.app.fonts).unwrap();
        }
    }

    /// The WORLDS page: W opens it on Episode 1; a world file dropped on
    /// the window is converted, kept in `packs/` and chosen; the same file
    /// again is refused; Return on it asks the main loop for that world;
    /// Return on the world played closes the page; Delete removes a world
    /// (asked first; not the one played).
    /// A server on 127.0.0.1 answering each path from `files` (others with
    /// 404); returns its address.
    fn serve(files: Vec<(&'static str, Vec<u8>)>) -> String {
        use std::io::{BufRead, BufReader, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut request = String::new();
                let _ = reader.read_line(&mut request);
                // the rest of the head
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                        break;
                    }
                }
                let path = request.split_whitespace().nth(1).unwrap_or("");
                let _ = match files.iter().find(|(name, _)| *name == path) {
                    Some((_, body)) => write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len())
                        .and_then(|_| stream.write_all(body)),
                    None => write!(stream, "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"),
                };
            }
        });
        address
    }

    /// "Get packs online..." on the WORLDS page: a world from a library on
    /// this computer (`OURO_PACKS_INDEX`) is listed, installed, marked as
    /// the library's, and on the page when the screen closes.
    #[test]
    fn a_world_from_the_pack_library() {
        let Ok(data) = harry_data::pack::read(crate::BUNDLED) else { return };
        let loaded = crate::Loaded::new(&data).unwrap();
        let face_bounds = |f: i16| data.faces.get(&f).map_or([0; 4], |x| x.bounds);
        let assets = loaded.assets(&face_bounds);
        let fonts = text::Fonts::load();
        let prefs = std::env::temp_dir().join(format!("harry-online-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&prefs);
        std::fs::create_dir_all(&prefs).unwrap();

        // the library: one world (Episode 1's first level, a black preview)
        let mut world = data.world_part();
        world.levels.truncate(1);
        let mut manifest = harry_data::pack::Manifest::converted("Test World", env!("CARGO_PKG_VERSION"));
        manifest.description = "A world for the test.".into();
        let zip = harry_data::pack::write_world(&world, &data, &manifest, &vec![0; 640 * 480 * 3]).unwrap();
        let preview = vec![0u8; 0];
        let address = serve(vec![("/test-world.zip", zip.clone()), ("/test-world.png", preview)]);
        let index = format!(
            r#"{{"format": 1, "packs": [{{"id": "test-world", "name": "Test World", "kind": "levels", "authors": ["Tester"], "licence": "CC0-1.0",
                "description": "A world for the test.", "game": "harry", "versions": [{{"version": "1.0.0", "port": ">=0.1.0", "size": {},
                "sha256": "{}", "zip": "{address}/test-world.zip", "preview": "{address}/test-world.png", "approved": "2026-12-20"}}]}}]}}"#,
            zip.len(),
            ouro_pack::sha256_hex(&zip)
        );
        let index_address = serve(vec![("/index.json", index.into_bytes())]);
        // (no other test of this program fetches the index)
        unsafe { std::env::set_var(ouro_pack::online::INDEX_ENV, format!("{index_address}/index.json")) };

        let t0 = Instant::now();
        let game = start_game(&data, &assets, 0, PlayerGlobals::new_game(), 1);
        let settings = options::Settings { start_up_seen: true, ..Default::default() };
        let mut app = App::new(&data, &assets, &fonts, settings, None, None, audio::Mixer::silent(&data), game, 0, false, t0);
        app.worlds = Some(WorldsPlace { base: &data, plain: &data, pref: prefs.clone(), current: None, mods: Vec::new() });
        let mut d = Driver { app, now: t0, input: Input::default(), steps: 0 };
        d.run(Duration::from_secs(3));
        d.press(Scancode::W, Mod::NOMOD);
        d.run(Duration::from_millis(200));
        assert_eq!(d.app.describe(), "menu+worlds");
        let texts = |d: &Driver| d.app.compose().1.into_iter().map(|l| l.text).collect::<Vec<_>>();
        // Episode 1, "Add from a file...", "Get packs online..."
        d.press(Scancode::Up, Mod::NOMOD);
        assert!(texts(&d).contains(&"Return: the pack library - worlds".to_string()), "{:?}", texts(&d));
        d.press(Scancode::Return, Mod::NOMOD);
        assert_eq!(d.app.describe(), "menu+worlds+online");

        // the threads are real: real time passes
        let wait_for = |d: &mut Driver, text: &str| {
            for _ in 0..400 {
                if texts(d).iter().any(|t| t.contains(text)) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(25));
                d.step(Vec::new());
            }
            panic!("no {text:?} in {:?}", texts(d));
        };
        wait_for(&mut d, "Test World");
        dump(&d, "worlds_online");
        d.press(Scancode::Return, Mod::NOMOD);
        wait_for(&mut d, "Installed: Test World 1.0.0");
        let dir = crate::worlds::packs_dir(&prefs);
        let installed = crate::worlds::installed(&dir);
        assert_eq!(installed.iter().map(|w| (w.id.as_str(), w.levels)).collect::<Vec<_>>(), [("test-world", 1)]);
        assert_eq!(crate::worlds::from_library(&dir), ["test-world"]);
        assert!(crate::worlds::here(&dir)[0].from_library);

        // closed: the page lists the world, "Get packs online..." chosen
        d.press(Scancode::Escape, Mod::NOMOD);
        assert_eq!(d.app.describe(), "menu+worlds");
        assert!(texts(&d).contains(&"Test World".to_string()), "{:?}", texts(&d));
        let Screen::Menu { page: Some(MenuPage::Worlds(w)), .. } = &d.app.screen else { unreachable!() };
        assert_eq!((w.list.selected, w.rows()), (3, 4));
        // removed: no longer the library's
        d.press(Scancode::Up, Mod::NOMOD);
        d.press(Scancode::Up, Mod::NOMOD);
        d.press(Scancode::Delete, Mod::NOMOD);
        d.press(Scancode::Return, Mod::NOMOD);
        assert!(crate::worlds::installed(&dir).is_empty());
        assert!(crate::worlds::from_library(&dir).is_empty());
        let _ = std::fs::remove_dir_all(&prefs);
    }

    #[test]
    fn worlds_are_added_and_chosen() {
        let Ok(data) = harry_data::pack::read(crate::BUNDLED) else { return };
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../re/work/worlds/GoofWorld.rsrc");
        if !file.exists() {
            return;
        }
        let loaded = crate::Loaded::new(&data).unwrap();
        let face_bounds = |f: i16| data.faces.get(&f).map_or([0; 4], |x| x.bounds);
        let assets = loaded.assets(&face_bounds);
        let fonts = text::Fonts::load();
        let t0 = Instant::now();
        let prefs = std::env::temp_dir().join(format!("harry-worlds-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&prefs);
        std::fs::create_dir_all(&prefs).unwrap();
        let game = start_game(&data, &assets, 0, PlayerGlobals::new_game(), 1);
        let settings = options::Settings { start_up_seen: true, ..Default::default() };
        let save = Some(prefs.join("Harry Save.hrsg"));
        let mut app = App::new(&data, &assets, &fonts, settings, None, save, audio::Mixer::silent(&data), game, 0, false, t0);
        app.worlds = Some(WorldsPlace { base: &data, plain: &data, pref: prefs.clone(), current: None, mods: Vec::new() });
        let mut d = Driver { app, now: t0, input: Input::default(), steps: 0 };
        d.run(Duration::from_secs(3));
        d.press(Scancode::W, Mod::NOMOD);
        d.run(Duration::from_millis(200));
        assert_eq!(d.app.describe(), "menu+worlds");
        let (_, lines, _) = d.app.compose();
        assert!(lines.iter().any(|l| l.text == "Episode 1"), "{lines:?}");
        assert!(lines.iter().any(|l| l.text == "Playing now"), "{lines:?}");

        let drop = |f: &std::path::Path| Event::DropFile { timestamp: 0, window_id: 0, filename: f.display().to_string() };
        d.step(vec![drop(&file)]);
        let installed = crate::worlds::installed(&crate::worlds::packs_dir(&prefs));
        assert_eq!(installed.iter().map(|w| (w.id.as_str(), w.name.as_str())).collect::<Vec<_>>(), [("goofworld", "GoofWorld")]);
        dump(&d, "worlds_added");
        let (_, lines, _) = d.app.compose();
        assert!(lines.iter().any(|l| l.text == "Added: GoofWorld"), "{lines:?}");
        assert!(lines.iter().any(|l| l.text == "Return: play this world"), "{lines:?}");
        // (the count from the pack's directory, the levels as the game loads them)
        let levels = crate::worlds::load(&installed[0], &data).unwrap().levels.len();
        assert!(levels > 1);
        assert!(lines.iter().any(|l| l.text == format!("{levels} levels, 0 done")), "{lines:?}");
        let Screen::Menu { page: Some(MenuPage::Worlds(w)), .. } = &d.app.screen else { unreachable!() };
        assert_eq!(w.list.selected, 1);
        // the same world again: refused
        d.step(vec![drop(&file)]);
        let (_, lines, _) = d.app.compose();
        assert!(lines.iter().any(|l| l.text == "Not added: GoofWorld is here already"), "{lines:?}");
        assert_eq!(crate::worlds::installed(&crate::worlds::packs_dir(&prefs)).len(), 1);
        // a file that is no world: refused, nothing kept, the row stays
        std::fs::write(prefs.join("notes.txt"), "no world").unwrap();
        d.step(vec![drop(&prefs.join("notes.txt"))]);
        let (_, lines, _) = d.app.compose();
        assert!(lines.iter().any(|l| l.text.starts_with("Not added: not a world")), "{lines:?}");
        assert_eq!(crate::worlds::installed(&crate::worlds::packs_dir(&prefs)).len(), 1);

        // Return on it: the main loop is asked for it
        d.press(Scancode::Return, Mod::NOMOD);
        assert_eq!(d.app.switch_world.take(), Some(Some("goofworld".to_string())));
        // Episode 1, the world played: the page closes
        d.press(Scancode::Home, Mod::NOMOD);
        d.press(Scancode::Return, Mod::NOMOD);
        assert_eq!(d.app.switch_world, None);
        assert_eq!(d.app.describe(), "menu");

        // Delete: the world played is not removed
        let lines_of = |d: &Driver| d.app.compose().1.into_iter().map(|l| l.text).collect::<Vec<_>>();
        d.press(Scancode::W, Mod::NOMOD);
        d.run(Duration::from_millis(200));
        d.press(Scancode::Down, Mod::NOMOD);
        d.app.worlds.as_mut().unwrap().current = Some("goofworld".into());
        d.press(Scancode::Delete, Mod::NOMOD);
        assert!(lines_of(&d).contains(&"The world played cannot be removed".to_string()), "{:?}", lines_of(&d));
        d.app.worlds.as_mut().unwrap().current = None;
        // asked first; another key keeps it
        assert!(lines_of(&d).contains(&"Delete: remove it".to_string()));
        d.press(Scancode::Delete, Mod::NOMOD);
        assert!(lines_of(&d).contains(&"Remove GoofWorld?".to_string()), "{:?}", lines_of(&d));
        dump(&d, "worlds_remove");
        d.press(Scancode::Escape, Mod::NOMOD);
        assert_eq!(d.app.describe(), "menu+worlds");
        assert!(!lines_of(&d).contains(&"Remove GoofWorld?".to_string()));
        assert_eq!(crate::worlds::installed(&crate::worlds::packs_dir(&prefs)).len(), 1);
        // Return removes it: its pack goes, its folder stays
        std::fs::create_dir_all(prefs.join("worlds/goofworld")).unwrap();
        d.press(Scancode::Backspace, Mod::NOMOD);
        d.press(Scancode::Return, Mod::NOMOD);
        assert_eq!(d.app.switch_world, None);
        assert!(crate::worlds::installed(&crate::worlds::packs_dir(&prefs)).is_empty());
        assert!(prefs.join("worlds/goofworld").exists());
        assert!(lines_of(&d).contains(&"Removed: GoofWorld".to_string()), "{:?}", lines_of(&d));
        let Screen::Menu { page: Some(MenuPage::Worlds(w)), .. } = &d.app.screen else { unreachable!() };
        assert_eq!((w.list.selected, w.rows()), (0, 3));

        // InvertedHARRY's Harry Graphics: a graphics mod, named after its
        // folder, listed after the worlds; Return switches it on
        let gfx = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../re/work/x/inverted/Inverted Harry ƒ/Harry Graphics.rsrc");
        if gfx.exists() {
            d.step(vec![drop(&gfx)]);
            assert!(lines_of(&d).contains(&"Added: Inverted Harry".to_string()), "{:?}", lines_of(&d));
            assert!(lines_of(&d).contains(&"Off - Return: switch it on".to_string()), "{:?}", lines_of(&d));
            let (_, lines, _) = d.app.compose();
            assert!(lines.iter().any(|l| l.text == "Graphics: Inverted Harry"), "{lines:?}");
            assert!(lines.iter().any(|l| l.text == "Worlds & Graphics"), "{lines:?}");
            dump(&d, "worlds_graphics_added");
            d.press(Scancode::Return, Mod::NOMOD);
            assert_eq!(d.app.switch_mods.take(), Some(vec!["inverted-harry-graphics".to_string()]));
            // on: not removed; Return asks to switch it off
            d.app.worlds.as_mut().unwrap().mods = vec!["inverted-harry-graphics".into()];
            d.press(Scancode::Delete, Mod::NOMOD);
            assert!(lines_of(&d).contains(&"Switch it off to remove it".to_string()), "{:?}", lines_of(&d));
            d.press(Scancode::Return, Mod::NOMOD);
            assert_eq!(d.app.switch_mods.take(), Some(Vec::new()));
            // off: removed
            d.app.worlds.as_mut().unwrap().mods = Vec::new();
            d.press(Scancode::Delete, Mod::NOMOD);
            d.press(Scancode::Return, Mod::NOMOD);
            assert!(crate::worlds::installed(&crate::worlds::packs_dir(&prefs)).is_empty());
            // the game's own graphics change nothing: refused
            let orig = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../re/work/installed/Harry Graphics.bin");
            if orig.exists() {
                d.step(vec![drop(&orig)]);
                assert!(lines_of(&d).contains(&"Not added: the game's own graphics: nothing to change".to_string()), "{:?}", lines_of(&d));
            }
        }
        let _ = std::fs::remove_dir_all(&prefs);
    }

    /// The stories: in the level selection between the levels (locked
    /// until the level before is done), played on their own and back to
    /// the selection; in the pause menu for the level played.
    #[test]
    fn the_stories_play_from_the_level_selection_and_the_menu() {
        let Ok(data) = harry_data::pack::read(crate::BUNDLED) else { return };
        let loaded = crate::Loaded::new(&data).unwrap();
        let face_bounds = |f: i16| data.faces.get(&f).map_or([0; 4], |x| x.bounds);
        let assets = loaded.assets(&face_bounds);
        let fonts = text::Fonts::load();
        let t0 = Instant::now();
        let prefs = std::env::temp_dir().join(format!("harry-stories-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&prefs);
        std::fs::create_dir_all(&prefs).unwrap();
        let game = start_game(&data, &assets, 0, PlayerGlobals::new_game(), 1);
        let app =
            App::new(&data, &assets, &fonts, options::Settings { start_up_seen: true, ..Default::default() }, None, Some(prefs.join("save")), audio::Mixer::silent(&data), game, 0, false, t0);
        let mut d = Driver { app, now: t0, input: Input::default(), steps: 0 };
        d.run(Duration::from_secs(3));
        // the selection opens on level 1, the beginning's story above it
        d.press(Scancode::L, Mod::NOMOD);
        // (the LEVELS button is drawn pressed for 10 ticks)
        d.run(Duration::from_millis(200));
        dump(&d, "levels_level1");
        d.press(Scancode::Up, Mod::NOMOD);
        dump(&d, "levels_story_beginning");
        let (_, lines, _) = d.app.compose();
        assert!(lines.iter().any(|l| l.text == "Story: Return plays it"));
        d.press(Scancode::Return, Mod::NOMOD);
        assert_eq!(d.app.describe(), "scene");
        d.run(Duration::from_secs(5));
        dump(&d, "story_beginning_scrolling");
        // a key ends the picture; then the selection again, on the story
        d.press(Scancode::Space, Mod::NOMOD);
        d.run(Duration::from_secs(5));
        assert_eq!(d.app.describe(), "menu+levels");
        let Screen::Menu { page: Some(MenuPage::Levels(l)), .. } = &d.app.screen else { unreachable!() };
        assert_eq!(l.selected, 0);
        // the story after level 3 (rows: story, 1, 2, 3, story): locked
        for _ in 0..4 {
            d.press(Scancode::Down, Mod::NOMOD);
        }
        dump(&d, "levels_story_locked");
        let (_, lines, _) = d.app.compose();
        assert!(lines.iter().any(|l| l.text == "Finish level 3 to unlock"));
        d.press(Scancode::Return, Mod::NOMOD);
        assert_eq!(d.app.describe(), "menu+levels", "a locked story does not play");
        // level 3 done: it opens
        d.app.records.add(3, 1000, 0);
        d.press(Scancode::Return, Mod::NOMOD);
        assert_eq!(d.app.describe(), "scene");
        d.run(Duration::from_secs(3));
        d.press(Scancode::Space, Mod::NOMOD);
        d.run(Duration::from_secs(5));
        assert_eq!(d.app.describe(), "menu+levels");

        // level 3 from the selection; Escape: the pause menu offers its
        // story after it (unlocked)
        d.press(Scancode::Up, Mod::NOMOD);
        d.press(Scancode::Return, Mod::NOMOD);
        d.until_game(Duration::from_secs(120));
        assert_eq!(d.app.game.counter.current, 3);
        d.press(Scancode::Escape, Mod::NOMOD);
        assert_eq!(d.app.describe(), "game+pause");
        dump(&d, "pause_level3");
        let pause_items = |d: &Driver| match &d.app.screen {
            Screen::Game(Overlay::Pause(p)) => (p.items().to_vec(), p.chosen()),
            _ => panic!("no pause menu: {}", d.app.describe()),
        };
        let (items, _) = pause_items(&d);
        assert_eq!(
            items,
            [pause::Action::Resume, pause::Action::Story(Story::After(2)), pause::Action::Timeline, pause::Action::Options, pause::Action::MainMenu, pause::Action::Quit]
        );
        // the story plays, then the pause menu again, on it, over level 3
        d.press(Scancode::Down, Mod::NOMOD);
        d.press(Scancode::Return, Mod::NOMOD);
        assert_eq!(d.app.describe(), "scene");
        d.run(Duration::from_secs(3));
        dump(&d, "pause_story_scrolling");
        d.press(Scancode::Space, Mod::NOMOD);
        d.run(Duration::from_secs(5));
        assert_eq!(d.app.describe(), "game+pause");
        assert_eq!(pause_items(&d).1, pause::Action::Story(Story::After(2)));
        assert_eq!(d.app.game.counter.current, 3);
        // the timeline and the options come back to it
        d.press(Scancode::Down, Mod::NOMOD);
        d.press(Scancode::Return, Mod::NOMOD);
        assert_eq!(d.app.describe(), "game+timeline");
        d.press(Scancode::Escape, Mod::NOMOD);
        assert_eq!(d.app.describe(), "game+pause");
        d.press(Scancode::Down, Mod::NOMOD);
        d.press(Scancode::Return, Mod::NOMOD);
        assert_eq!(d.app.describe(), "game+options");
        d.press(Scancode::Escape, Mod::NOMOD);
        assert_eq!(d.app.describe(), "game+pause");
        // Resume: the game goes on
        d.press(Scancode::Home, Mod::NOMOD);
        d.press(Scancode::Return, Mod::NOMOD);
        assert_eq!(d.app.describe(), "game");
        let f = d.app.frames_run;
        d.run(Duration::from_millis(500));
        assert!(d.app.frames_run > f);
        // Backspace's timeline (not from the pause menu) goes back to the game
        d.press(Scancode::Backspace, Mod::NOMOD);
        d.press(Scancode::Escape, Mod::NOMOD);
        assert_eq!(d.app.describe(), "game");
        let _ = std::fs::remove_dir_all(&prefs);
    }

    #[test]
    fn the_whole_level_shows_every_sprite_with_a_face() {
        let Ok(data) = harry_data::pack::read(crate::BUNDLED) else { return };
        let loaded = crate::Loaded::new(&data).unwrap();
        let face_bounds = |f: i16| data.faces.get(&f).map_or([0; 4], |x| x.bounds);
        let assets = loaded.assets(&face_bounds);
        let mut game = start_game(&data, &assets, 7, PlayerGlobals::new_game(), 1);
        let near = game.world.sprites.list.len();
        game.whole_level(&assets);
        let w = &game.world;
        let live: Vec<_> = w.sprites.list.iter().map(|&i| w.rec(i)).filter(|r| r.task.is_some()).collect();
        assert!(live.len() > near, "the parked sprites come back ({near} near the start, {} in all)", live.len());
        // of the level's sprites only what the game shows by nothing:
        // invisible message spots (sprites made just now get their face
        // in the next frame)
        let faceless: Vec<i16> = live.iter().filter(|r| r.face == 0 && r.level_index >= 0).map(|r| r.kind).collect();
        assert!(faceless.iter().all(|&k| k == 21000), "{faceless:?}");
        let c = crate::render::draw_level(&data, &game).unwrap();
        assert_eq!((c.width, c.height), (4096, 4096));
    }
}
