# <img src="docs/site/harry.png" alt="" width="32" height="32"> Harry the Handsome Executive
Mac game by Ben Spees and Ambrosia Software, 1997.
Website: https://metalsnake-classic-mac-ports.github.io/Ouro-Harry-the-Handsome-Executive/

![Level 1 of Harry the Handsome Executive in Ouro Harry](docs/site/screen-level1.png)

## About this project
Ouro Harry: a new implementation of Harry the Handsome Executive in Rust, for
macOS, Windows and Linux. The rules come from the original's PowerPC code
(version 1.0.1) and are checked against it: its routines run in Unicorn next
to the port, and both have to compute the same, case by case. The game data
comes from the original Mac version: `ouro-harry-extract` converts its files
into a data pack, `data/ouro-harry-data.zip` (PNG, WAV and text), which is
built into the game. The gameplay should stay as close to the original as
possible, with optional modern extensions.

Part of *MetalSnake's Classic Mac Ports*; "Ouro" (from Ouroboros) is the
name these ports share.

Work in progress, see [TODO.md](TODO.md): all 15 levels of Episode 1 play.

## Installing
With [Homebrew](https://brew.sh) (macOS, Linux on x86-64 and ARM64):

    brew install metalsnake-classic-mac-ports/games/ouro-harry
    ouro-harry

On Windows (10 or newer, x64), download `ouro-harry-windows-x64.zip` from the
[latest release](https://github.com/metalsnake-classic-mac-ports/Ouro-Harry-the-Handsome-Executive/releases/latest), unpack it and start
`ouro-harry.exe`. It is not signed: the first time, Windows asks you to confirm
(More info, Run anyway).

## Playing
`ouro-harry` opens the main menu: New Game, Continue Game, Levels, Worlds,
Timeline (once a game has been started), Instructions, Options, Credits and
Quit. Pick an entry with the mouse, its letter, or the arrows and Return.

Worlds (W) plays the custom worlds made for the original game: "Add from a
file..." takes a world file (or drop it on the window), and Return plays the
world chosen, Delete removes it. Each world keeps its own records, saved
games and Continue. A replaced `Harry Graphics` of the original (such as
InvertedHARRY's) or a graphics pack is added the same way and listed after
the worlds: Return switches it on or off, over every world.

"Get packs online..." on the same page lists the worlds and graphics packs of
the Ouro pack library (made by fans, approved by MetalSnake): Return installs
one. This is the only place where the game goes online, and it only connects
to GitHub, where the library is kept.

As in every Ouro port:
- Dying costs no game: the level starts again, and the panel counts your deaths.
- The level selection (L) starts any level and shows your best, first and
  latest time (a death that starts the level again starts its time again; after
  a copier save it goes on from the copier's time). A later level brings the guns the levels before it hold. The
  story pictures between the levels are listed there once you have reached them.
- Leaving a game or quitting keeps it for Continue.
- Backspace rewinds: the snapshots (one every 5 seconds, and each copier save)
  form a timeline to play on from.

Keys, as on the Mac (they can be changed in the options):

| Key | Action |
|---|---|
| ← → | Turn |
| ↓ | Scoot (push off with both feet) |
| ↑ | Inch forward |
| Space | Kick |
| Control | Select the next item |
| Option (Alt) | Use the selected item |
| 1–4 | Pick a weapon or the swivel |
| Tab | Map of where Harry has been |
| Caps Lock | Pause |
| Command I (Ctrl I) | Options during a game |
| F11 | Full screen |
| Backspace | Rewind: the timeline |
| Esc | Pause menu: Resume, the level's stories (Prologue, Epilogue), Timeline, Options, Main Menu, Quit |

The game pauses when its window loses the focus.

### Options and files
The options set the keys, the scaling (whole pixels, free, or the original
size), full screen, the volumes, saving between levels and the start-up
screens (the Ambrosia logo and the loading screen, shown at the first start;
a key skips them). They are saved in SDL's preference folder (macOS:
`~/Library/Application Support/MetalSnake/Ouro Harry`), together with the
records and the kept game (an added world's in `worlds/<id>/`, the worlds
themselves in `packs/`). `OURO_PREFS=<folder>` keeps all of them in another
folder instead, for tests or a fresh start.

The game data is built into the program. A data pack given on the command line
(`ouro-harry pack.zip`), in `HARRY_DATA`, or as `ouro-harry-data.zip` next to
the program or in the current folder replaces it.

## Building
You need Rust (via [rustup](https://rustup.rs)) and SDL3
(macOS: `brew install sdl3`). The port takes the screens shared by all
Ouro ports from [ouro-framework](https://github.com/metalsnake-classic-mac-ports/ouro-framework),
which must sit next to it:

    git clone https://github.com/metalsnake-classic-mac-ports/ouro-framework
    git clone https://github.com/metalsnake-classic-mac-ports/Ouro-Harry-the-Handsome-Executive
    cd Ouro-Harry-the-Handsome-Executive
    cargo test
    cargo run --release -p harry

Without Homebrew (older Macs, Linux, Windows) Cargo can build SDL3 itself and
link it into the game; it needs CMake and a C compiler (on Linux also the
development files of X11/Wayland, ALSA/PulseAudio/PipeWire; the website lists
the packages):

    cargo run --release -p harry --features sdl3/build-from-source-static

For testing:
- `ouro-harry [pack.zip] [level]`: a level number starts that level at once.
- F8 / F7 jump to the next / previous level.
- `ouro-harry --screenshot out.bmp [level] [frames]` runs the frames without
  a window and writes the picture. With `HARRY_SAVE=<file>` it starts from
  that saved game, and so does Continue Game.
- `ouro-harry --level-map out.png [level] [frames]` draws a whole level as one
  4096 × 4096 PNG (both tile layers, the props, every sprite with its face and
  colours), after the frames (default 1).
- `ouro-harry --catalogue` prints the list of the game's files that fan packs
  are checked against (for the pack library).
- `ouro-harry --convert FILE... [--to FOLDER]` turns world and graphics files
  of the original into world and graphics packs, as the Worlds page adds
  them (the current folder by default); a folder given is searched, so a
  whole fan archive converts at once.

The data pack is made from the original game, Harry the Handsome
Executive 1.0.1 (installed on a classic Mac or in SheepShaver, its files
as MacBinary in `re/work/installed/`), and the resource fork of Apple's
QuickTime Musical Instruments (`re/work/qtmi/`):

    cargo run --release -p harry-original --bin ouro-harry-extract -- \
        re/work/installed data/ouro-harry-data.zip

The tests against the original (crate `harry-original`) need the
recordings and files in the gitignored `re/work/` and are skipped without
them.

## Folders
- `crates/harry-core/`: game logic, one call per frame of the original, no
  I/O; the doc comments name the original's routines
- `crates/harry-data/`: the game data and the data pack the game reads
- `crates/harry-original/`: reads the original (MacBinary, resource fork,
  PICT, `cicn`, `HrSp` faces, `snd`, the levels, QuickTime music), writes
  the data pack; the tools `ouro-harry-extract` and `ouro-harry-repro`
  (saved games that put Harry where a bug of the original shows) and the
  tests against the original
- `crates/harry/`: the SDL3 frontend, `ouro-harry`
- `data/ouro-harry-data.zip`: the game data, built into the game
- `re/tools/`: the recorders that run the original's routines in Unicorn
  (`emu_*.py`), tools to run the original in systemless (`sl_repro.py`,
  `sl_peek.py`), the licence file for testing the original registered
  (`harry_license.py`) and the website's pictures (`site_assets.py`)
- `docs/`: the website (GitHub Pages)
- `NOTES.md`: how the original works, from the analysis of its code, and
  the port's deliberate differences ("Port improvements")
- `BUGS.md`: bugs and oddities of the original, how to see them, and what
  the port does with them
- `CHANGELOG.md`: what changed in each version; `TODO.md`: what is still to do

## Credits
Harry the Handsome Executive © 1997 Ben Spees / Ambrosia Software, Inc.
Programming and design: Ben Spees; music: Eric Speier; plot and design:
Blake Wilson, Josh Rothman; game and title artwork: John Sledd; additional
artwork: Ben Spees; sound effects: Ben Spees (voice of Harry), Andrew
Welch / Ambrosia Labs, Juliet Wong. The instruments of the music that are
not the game's own come from QuickTime Musical Instruments © Apple. The
game data in `data/` is theirs; this project is not affiliated with them.

## License
The code is free software under the GNU General Public License, version 3
or later (see [LICENSE](LICENSE)). The game data in `data/` (pictures,
sounds, music, instruments, levels) is not covered by it: it belongs to the
authors of the original game and to Apple, as do the pictures of the
website made from it.
