# TODO

Open work only; what is done is in NOTES.md, BUGS.md, CHANGELOG.md and the
git history.

## Game

## Rules for all ports (`../CLAUDE.md`, "How every port plays", 2026-11-12)
- [ ] What counts as a run's time: for now from the level's start to its exit, deaths
      included, the game's frames while playing (NOTES.md, "Port improvements"); confirm
      or change
- [ ] Game speed apart from the frame rate: the picture at the display's rate, the game at
      30 frames a second; sprites drawn between game frames
- [ ] Fan datasets: graphics in higher resolution and with more animation steps, sounds,
      levels and worlds with higher limits, a config file in the format shared by the
      ports; loading from the pack library (server side later)
- [ ] The original's own fan files as datasets (decided 2026-11-19): a custom world
      (`Hwld`, 54 in the fan archive) or a replaced data file (`Hrdt`: InvertedHARRY's
      `Harry Graphics`) is converted by the extract tool's code and kept as an Ouro fan
      dataset in the settings folder; also by the extract tool on the command line.
      Worlds are picked on a "Worlds" page of Harry's own menu (decided 2026-12-16), not
      in the game library. Steps (findings in NOTES.md, "Custom worlds"; the converter
      `harry_original::world` and the world packs `pack::write_world` / `read_world`
      are done):
  1. [ ] World music: 14 worlds bring `Tune`s; all of them play General MIDI
         instruments of QuickTime Musical Instruments the data pack lacks (about 70;
         it holds the 24 Episode 1 uses), and 2 tunes do not read (Episode 1.5's 700,
         SwivelWorld's 914). Decide how to get the instruments; then the converter
         and world packs carry the tunes (the sounds already come with the world).
         The name card for levels without a title picture is done.
  2. [ ] "Worlds" page in the main menu: Episode 1 and the worlds added, "Add from a
         file..." (also drop a file on the window: convert, `render::draw` of level 1's
         start as `preview.png`, `write_world`, `ouro_pack::check` against
         `pack::catalogue`, kept in the pref folder's `packs/`); records, Continue and
         kept games per world; fix "a copier save does not name its world" (BUGS.md)
  3. [ ] InvertedHARRY (`Hrdt` in place of `Harry Graphics`): faces and icons over the base
  4. [ ] Tests: all 54 worlds load and play their first level for some frames; a few
         compared with the original in the emulator; README, CHANGELOG
- [ ] Gamepad (rule 10, decided 2026-11-12): stick / d-pad and buttons for Harry's
      actions, set on the keys page; the menus by gamepad too. Maybe later shared by all
      ports in a common Ouro framework

## Bugs of the original
- [ ] Watch them with the `ouro-harry-repro` saves (systemless: `re/tools/sl_repro.py`, values
      with `re/tools/sl_peek.py`; then SheepShaver for what systemless may draw wrong) and note
      what is seen in BUGS.md ("See it"). Seen so far: meter-end, backfire, vial. Next: the shots
      passing walls and the garbage-scale frame (needs a jump over a hole)
- [ ] Saves for the bugs still without one: two pushed ramps meeting (level 14), two robots at a
      wall
- [ ] Harry-big Easter egg (Shift + `=` + key 0x74): try a short press in SheepShaver

## Reverse engineering
- [ ] `Hwld` 0: decode the fields before the texts (0–0x3c8)
- [ ] Name the SAT routines in the PPC build (SAT source, 68k CODE 7 names) and the tile scroll
      routines (68k CODE 6: WRAPCOPY, SCROLLTO, ...)
- [ ] Keep naming globals (`re/ghidra/globals.txt`) and sprite fields (`re/ghidra/sprite.txt`)

## Release
- [ ] Homebrew bottles for Intel Macs, as for S.C.Out
- [ ] Build and test on Windows and Linux (the Linux bottle builds; not played on Linux or
      Windows yet)

## Lowest priority (decided 2026-11-04)
- [ ] `MakeITable`'s inverse table exactly (the port takes the nearest colour); second faces
      clipped like the original at the ring buffer's wrap
- [ ] Music closer to QuickTime: the instruments' knobs (envelopes, velocity curves,
      transposition), controller 33, the mixing level - against recordings from SheepShaver
- [ ] Compare with 1.0.0 (the older installer in the fan archive) - worth it?
- [ ] CodeWarrior 68k far-model loader for differential tests against Basilisk II
