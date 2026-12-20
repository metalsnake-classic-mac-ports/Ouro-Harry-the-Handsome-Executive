# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Custom worlds: the main menu's new WORLDS page (W) lists Episode 1 and the worlds added,
  with a picture of each world's start and how many of its levels are done. "Add from a
  file..." (or a file dropped on the window) takes a custom world of the original (the
  54 of the fan archive play) or an Ouro world pack; the world chosen is played from the
  next start on. Delete removes a world (asked first); its records and saved games stay
  for when it is added again. Each world keeps its own records, Continue, timeline and
  saved game.
- The swarms of flies some custom worlds put over the floor show (Episode 1 has none, so
  the port lacked them); as in the original they are decoration.
- Graphics mods: a replaced `Harry Graphics` of the original (InvertedHARRY's) or an Ouro
  graphics pack is added on the page too (now "Worlds & Graphics") and switched on or off
  there; it changes the pictures of every world, never how the game plays.
- A custom world's levels start with their name on the title card when the world has no
  picture for it, as in the original, and its own music plays.
- The data pack holds all of QuickTime's instruments (the custom worlds' music uses
  instruments Episode 1 does not).
- `ouro-harry --catalogue` prints the list of the game's files that fan packs are checked
  against (for the pack library).
- `ouro-harry --convert FILE... [--to FOLDER]` converts world and graphics files of the
  original (or whole folders of them) into packs without the menu.
- "Get packs online..." on the WORLDS page: the worlds and graphics packs of the Ouro pack
  library for this version, with their pictures, installed with Return (and updated when
  the library has a newer version). A graphics pack installed stays off until it is
  switched on. Packs the library has withdrawn stay installed and are marked so.

### Changed

- A level's time starts again when a death starts the level from its beginning; after a
  copier save it goes on from the time the copier saved at (the deaths of the run stay
  counted either way).
- On high-resolution screens (Retina) the window is drawn at the screen's own pixels: the
  picture and the texts are sharper, and whole-multiple scaling has finer steps.

### Fixed

- A speech balloon shows over the picture from just before it appeared, as in the
  original; at a level's start, while the view still moves toward Harry, the game area
  behind it was a few pixels off.
- The file chooser for adding a world no longer crashes the game on a file that is not a
  world.
- A game saved at a copier in a custom world opens that world again (the original's
  copier save left out the world's name).
- The walls and other foreground tiles of levels 5–15 look as in the original: white
  pixels are see-through and the edges keep their coloured pixels (the port cut them with
  the tile sets' 1-bit masks, which the game does not use).

## [0.3.0] - 2026-12-09

### Added

- The level selection lists the story pictures between the levels (The Beginning, after
  levels 3, 5, 6, 7, 10 and 11, before level 11, after 14, The End); a story opens once the
  level before it is done and plays on its own, then the selection comes back.
- A pause menu over the game, in the main menu's look (its metal panel and green LCD
  buttons, the game darkened behind it): Resume, the level's stories (Prologue before it,
  Epilogue after it, Ending after the last, once unlocked), Timeline, Options, Main Menu,
  Quit. The timeline, the options and a story come back to it.
- A level started from the level selection brings the guns the levels before it hold
  (staple gun, B.A.D.A.S.S., shrapnel gun, power of the swivel), each gun with the ammo of
  its first pick-up, as the player would have carried them; read from the levels, so fan
  worlds work too.
- The start-up screens of the original: the Ambrosia logo, then the loading screen with its
  progress bar, before the main menu. They show at the first start; the option "Logo at
  Start" shows them every time, and a key or a click skips them. The data pack holds their
  pictures now (older packs start without them).

### Changed

- The main menu's Levels and Timeline are buttons in the original's panel, in its green
  LCD letters, instead of a box at the bottom left; the arrow keys choose a button and
  Return takes it. Continue Game plays on the kept game.
- Main menu letters: C (or R) continues, O or P opens the options; the credits have no letter
  any more (the original: O continue, P options, C credits).
- Esc in a game opens the pause menu instead of going straight to the main menu; Main Menu
  there leaves the game (kept for Continue) as Esc did before.
- Built with ouro-framework 0.2.0.

### Fixed

- A key pressed between two ticks of a sequence was lost, so a story picture sometimes did
  not end on a key press.
- The panel's texts no longer flash over the main menu while it fades in.
- Switching to another window while a balloon (or the pause menu) was shown drew the pause
  picture over it, the balloon's text through it. The game waits there already; it pauses
  only when nothing is over it.

## [0.2.1] - 2026-11-23

Built with [ouro-framework](https://github.com/metalsnake-classic-mac-ports/ouro-framework)
0.1.0, as 0.2.0.

### Added

- A ready-made Windows version (x64): `ouro-harry-windows-x64.zip` on the release page,
  with the 0.2.0 release as the first.
- Homebrew installs ready-made on Linux on ARM64 too.
- Scaling can be off: "Original size" shows the picture at its size in the middle of the
  window or the screen.
- `OURO_PREFS=<folder>` keeps the settings, records and the kept game in that folder
  instead of the usual one (for tests or a fresh start).

### Removed

- `HARRY_SETTINGS`, replaced by `OURO_PREFS` (a folder for all of the game's files).

### Fixed

- Harry's voices no longer go missing at the start of a game: getting hurt (by darts,
  for example), eating and using items said nothing while any other sound played,
  until Harry had chattered once (a bug of the original that the port brought back
  with every new game).

## [0.2.0] - 2026-11-20

Built with [ouro-framework](https://github.com/metalsnake-classic-mac-ports/ouro-framework)
0.1.0, the screens shared by all Ouro ports; building from source needs it next to
the port (see the README).

### Added

- A level selection (L, or the box in the main menu): every level with its name, a
  preview and your best, first and latest time.
- Continue: Esc or quitting keeps the game; Continue plays on exactly there.
- Rewind: Backspace shows a timeline of snapshots (one every 5 seconds, and each copier
  save) to play on from.

### Changed

- Dying costs no game: the level starts again from its start or the last copier; the
  panel counts your deaths. Esc no longer asks before giving up: the game is kept.
- The options and keys are the pages shared by all Ouro ports; the music volume is set
  there too.

### Fixed

- The stapler's shot sound no longer jumps to a very low pitch now and
  then (its random rate above 65535 was cut to 16 bits).
- Sounds play where and as loud as in the original: each from the point
  the original gives it (stereo), the fan, the chair and some explosions
  quieter, a boulder's rumble from where it stopped.

## [0.1.0] - 2026-11-05

### Added

- First version: Harry the Handsome Executive 1.0.1 with all 15 levels of
  Episode 1, its menu, story, instructions, credits, music and sounds; the
  game data built in.
- Options of the port: keys, scaling (whole pixels or free), full screen,
  volumes, saving between levels; letters by the keyboard layout; a pause
  on focus loss; the options during a game (Command or Ctrl + I).
- Install with Homebrew: `brew install metalsnake-classic-mac-ports/games/ouro-harry`.

[Unreleased]: https://github.com/metalsnake-classic-mac-ports/Ouro-Harry-the-Handsome-Executive/compare/v0.3.0...HEAD
[0.3.0]: https://github.com/metalsnake-classic-mac-ports/Ouro-Harry-the-Handsome-Executive/compare/v0.2.1...v0.3.0
[0.2.1]: https://github.com/metalsnake-classic-mac-ports/Ouro-Harry-the-Handsome-Executive/compare/v0.2.0...v0.2.1
[0.2.0]: https://github.com/metalsnake-classic-mac-ports/Ouro-Harry-the-Handsome-Executive/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/metalsnake-classic-mac-ports/Ouro-Harry-the-Handsome-Executive/releases/tag/v0.1.0
