# TODO

Open work only; what is done is in NOTES.md, BUGS.md, CHANGELOG.md and the
git history.

## Game

## Rules for all ports (`../CLAUDE.md`, "How every port plays", 2026-11-12)
- [ ] Game speed apart from the frame rate: the picture at the display's rate, the game at
      30 frames a second; sprites drawn between game frames
- [ ] Fan datasets (rule 8): graphics in higher resolution and with more animation steps,
      sounds, levels and worlds with higher limits. Done: world packs and graphics mods in
      the shared format (`pack.toml`, checked by `ouro-pack`), on the WORLDS page, and
      "Get packs online..." there (2026-12-20). Next: Harry's catalogue in
      `../ouro-packs/catalogue/` at the next release (`tools/catalogues.sh` writes it from
      the released version), then a first approved Harry pack tried end to end
- [ ] The original's own fan files as datasets (decided 2026-11-19): a custom world
      (`Hwld`, 54 in the fan archive) or a replaced data file (`Hrdt`: InvertedHARRY's
      `Harry Graphics`) is converted by the extract tool's code and kept as an Ouro fan
      dataset in the settings folder; on the command line `ouro-harry --convert`.
      Worlds are picked on a "Worlds" page of Harry's own menu (decided 2026-12-16), not
      in the game library. Steps (findings in NOTES.md, "Custom worlds"; the converter
      `harry_original::world`, the world packs `pack::write_world` / `read_world`,
      the name card, the worlds' tunes, the WORLDS page, graphics mods and `--convert` are done):
  1. [ ] A few worlds compared with the original (`re/tools/sl_world.py`, NOTES.md
         "Custom worlds against the original"; SheepShaver with
         `re/tools/shared_worlds.py`, sorted with `re/tools/world_triage.py`): levels
         1-6 of all 54 worlds done, every difference explained (2026-12-20). Left: a
         world's tune with QuickTime in SheepShaver; levels past 6 only if a world is
         reported
  2. [ ] (low priority, decided 2026-12-20) Fan tile sets drawn with ditherCopy (NOTES.md,
         "In the emulators"; 11 worlds, `re/tools/world_dither.py`): the original dithers
         them, the converter maps to the nearest colour. Dithering becomes an option, not
         the default. Take QuickDraw's dithering from SheepShaver (the sets drawn into an
         8-bit GWorld, read back) and do the same in `harry_original::world`
- [ ] Gamepad (rule 10, decided 2026-11-12): stick / d-pad and buttons for Harry's
      actions, set on the keys page; the menus by gamepad too. What the ports can share
      of it goes into ouro-framework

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
- [ ] Windows and Linux: the builds run in CI; fix what the user finds playing them
      (USER.md)

## Lowest priority (decided 2026-11-04)
- [ ] `MakeITable`'s inverse table exactly (the port takes the nearest colour); second faces
      clipped like the original at the ring buffer's wrap
- [ ] Music closer to QuickTime: the instruments' knobs (envelopes, velocity curves,
      transposition), controller 33, the mixing level - against recordings from SheepShaver
- [ ] Compare with 1.0.0 (the older installer in the fan archive) - worth it?
- [ ] CodeWarrior 68k far-model loader for differential tests against Basilisk II
