"""Compare a custom world's levels between the original Harry (PowerPC, in
systemless) and the port, picture by picture.

    re/work/venv/bin/python3 -I re/tools/sl_world.py WORLD_FILE LEVEL... [--frames N]

WORLD_FILE is a world file of the fan archive (a bare resource fork or
AppleDouble, as `unar -forks visible` writes them; re/work/worlds). For
each LEVEL:

- the original: the world goes in as "Episode 1" (the game opens Episode 1
  by name; a custom world has the same resources, NOTES.md "Custom
  worlds"). Playing Episode 1, `CheckWorldCorruption` compares each
  level's number and name with Episode 1's and quits on any other; a
  custom world opened from the File menu is never checked
  (`HandleFileMenuSelection` clears the flag). So the application runs
  as a copy whose `CheckWorldCorruption` returns at once (its first
  instruction a `blr`, file offset 0x6138 of the MacBinary) - nothing else
  changes. Continue Game opens a save made at that level's start
  (`ouro-harry-repro --start`), so the level begins as it does after
  UpLevel; `sl_repro.py` takes the picture 90 ticks after the level's
  balloon, and another after a further Return and 240 ticks (some
  levels show a picture or a longer title card first; the closer one
  counts);
- the port: the world converted (`ouro-harry --convert`) into a throwaway
  OURO_PREFS folder and chosen there, `ouro-harry --screenshot` after
  FRAMES game frames (default 45, about the same time).

It writes re/work/worldcmp/<world>/LEVEL.png: the original's 640 x 480
screen on the left, the port's in the middle, their difference on the
right (black: equal; the game area only), and prints the share of the
game area's pixels that differ, and how many of them the port shows
white: the original leaves the white of background tiles out (BUGS.md),
the port draws it. Moving things (enemies, animations) and
systemless's own drawing (the panel's level name, NOTES.md "systemless")
differ anyway: the tiles, the walls and what stands still are what to
look at. Needs a release build of the port (cargo build --release) and
systemless.
"""
import pathlib
import shutil
import struct
import subprocess
import sys

from PIL import Image, ImageChops

ROOT = pathlib.Path(__file__).resolve().parents[2]
WORK = ROOT / 're/work'
PORT = ROOT / 'target/release/ouro-harry'
REPRO = ROOT / 'target/release/ouro-harry-repro'
# the game area of the 640 x 480 screen, and where systemless's 800 x 600
# screen has the game's
GAME_AREA = (16, 16, 16 + 448, 16 + 448)
# CheckWorldCorruption (0x10004ab8) in the MacBinary of Harry 1.0.1: its
# first instruction (mflr r0) and a blr
CHECK_AT = 0x6138
MFLR_R0, BLR = bytes.fromhex('7c0802a6'), bytes.fromhex('4e800020')
SCREEN_AT = (80, 60)


def crc16(data):
    """CRC-16/XMODEM, as MacBinary II uses it for the header."""
    crc = 0
    for b in data:
        crc ^= b << 8
        for _ in range(8):
            crc = ((crc << 1) ^ 0x1021) if crc & 0x8000 else crc << 1
            crc &= 0xFFFF
    return crc


def resource_fork(path):
    """The resource fork of a fan archive file: AppleDouble's entry 2, else
    the file itself."""
    data = path.read_bytes()
    if data[:4] == b'\x00\x05\x16\x07':
        count = struct.unpack('>H', data[24:26])[0]
        for k in range(count):
            entry, offset, length = struct.unpack('>III', data[26 + 12 * k:38 + 12 * k])
            if entry == 2:
                return data[offset:offset + length]
        sys.exit(f'{path}: AppleDouble without a resource fork')
    return data


def level_count(rsrc):
    """The levels the world counts (`Hwld` 0 +0x1c6): the original plays
    those and wins after the last; `Hlvl`s past it are never played, and
    the port's `--screenshot` takes its last level for a higher number."""
    data_at, map_at = struct.unpack('>II', rsrc[:8])
    rmap = rsrc[map_at:]
    types_at = struct.unpack('>H', rmap[24:26])[0]
    types = rmap[types_at:]
    for t in range(struct.unpack('>H', types[:2])[0] + 1):
        kind, count, refs = struct.unpack('>4sHH', types[2 + 8 * t:10 + 8 * t])
        if kind != b'Hwld':
            continue
        for r in range(count + 1):
            ident, _, attrs_offset = struct.unpack('>hhI', types[refs + 12 * r:refs + 12 * r + 8])
            if ident == 0:
                at = data_at + (attrs_offset & 0xFFFFFF) + 4
                return struct.unpack('>h', rsrc[at + 0x1c6:at + 0x1c8])[0]
    sys.exit('not a Harry world: it has no Hwld 0')


def macbinary(name, rsrc, file_type=b'Hwld', creator=b'Hary'):
    """MacBinary II with an empty data fork."""
    n = name.encode('mac_roman')
    h = bytearray(128)
    h[1] = len(n)
    h[2:2 + len(n)] = n
    h[65:73] = file_type + creator
    h[87:91] = struct.pack('>I', len(rsrc))
    h[122] = h[123] = 0x81
    h[124:126] = struct.pack('>H', crc16(h[:124]))
    return bytes(h) + rsrc + bytes(-len(rsrc) % 128)


def unchecked_app(out):
    """The application with CheckWorldCorruption returning at once."""
    app = bytearray((WORK / 'installed/Harry 1.0.1.bin').read_bytes())
    if app[CHECK_AT:CHECK_AT + 4] != MFLR_R0:
        sys.exit('Harry 1.0.1.bin: CheckWorldCorruption not where expected')
    app[CHECK_AT:CHECK_AT + 4] = BLR
    path = out / 'Harry 1.0.1.bin'
    path.write_bytes(bytes(app))
    return path


def port_prefs(world, out):
    """A throwaway preference folder with the world converted and chosen."""
    prefs = out / 'prefs'
    if prefs.exists():
        shutil.rmtree(prefs)
    packs = prefs / 'packs'
    r = subprocess.run([str(PORT), '--convert', str(world), '--to', str(packs)], capture_output=True, text=True)
    if r.returncode:
        sys.exit(r.stderr)
    for line in r.stderr.splitlines():
        print('  port:', line.split(': ', 1)[-1])
    pack = next(packs.glob('*.zip'))
    # <id>-<version>.zip
    world_id = pack.stem.rsplit('-', 1)[0]
    (prefs / 'settings.txt').write_text(f'world {world_id}\n')
    return prefs


def compare(original_png, port_bmp, out_png):
    original = Image.open(original_png).convert('RGB')
    original = original.crop((SCREEN_AT[0], SCREEN_AT[1], SCREEN_AT[0] + 640, SCREEN_AT[1] + 480))
    port = Image.open(port_bmp).convert('RGB')
    if port.size != (640, 480):
        port = port.resize((640, 480), Image.NEAREST)
    a, b = original.crop(GAME_AREA), port.crop(GAME_AREA)
    diff = ImageChops.difference(a, b)
    # where the port shows white and the original not: mostly the
    # background tiles' white, which the original leaves out (BUGS.md)
    differing = white = 0
    for x, y in zip(a.getdata(), b.getdata()):
        if x != y:
            differing += 1
            white += y == (255, 255, 255)
    sheet = Image.new('RGB', (640 * 3, 480))
    sheet.paste(original, (0, 0))
    sheet.paste(port, (640, 0))
    sheet.paste(diff.point(lambda v: 255 if v else 0), (1280 + GAME_AREA[0], GAME_AREA[1]))
    sheet.save(out_png)
    return differing / (448 * 448), white / (448 * 448)


def main():
    args = sys.argv[1:]
    frames = 45
    if '--frames' in args:
        i = args.index('--frames')
        frames = int(args[i + 1])
        del args[i:i + 2]
    if len(args) < 2:
        sys.exit(__doc__)
    world = pathlib.Path(args[0]).resolve()
    levels = [int(a) for a in args[1:]]
    counted = level_count(resource_fork(world))
    for level in [lv for lv in levels if lv > counted]:
        print(f'level {level}: past the {counted} levels the world counts (the game ends before it)')
    levels = [lv for lv in levels if lv <= counted]
    if not levels:
        return
    name = world.stem
    out = WORK / 'worldcmp' / name
    out.mkdir(parents=True, exist_ok=True)
    episode = out / 'Episode 1.bin'
    episode.write_bytes(macbinary('Episode 1', resource_fork(world)))
    subprocess.run([str(REPRO), str(WORK / 'harry-data.zip'), str(WORK / 'repro')]
                   + [x for level in levels for x in ('--start', str(level))], check=True, capture_output=True)
    app = unchecked_app(out.parent)
    prefs = port_prefs(world, out)
    for level in levels:
        shots = out / f'orig-{level}'
        r = subprocess.run([sys.executable, '-I', str(ROOT / 're/tools/sl_repro.py'), f'start-{level}',
                            # a second picture later, after another Return:
                            # some levels show a picture or a longer title
                            # card first
                            'return:4', 'wait:240', 'shot:later',
                            '--episode', str(episode), '--app', str(app), '--out', str(shots)],
                           capture_output=True, text=True)
        if not (shots / 'start.png').exists():
            print(f'level {level}: the original gave no picture: {r.stdout.strip()} {r.stderr[-500:]}')
            continue
        port_bmp = out / f'port-{level}.bmp'
        r = subprocess.run([str(PORT), '--screenshot', str(port_bmp), str(level), str(frames)],
                           env={'OURO_PREFS': str(prefs), 'PATH': '/usr/bin:/bin'}, capture_output=True, text=True)
        if r.returncode:
            print(f'level {level}: the port failed: {r.stderr[-500:]}')
            continue
        # the original's picture closer to the port's; its sheet is kept
        results = {}
        for shot in ('start', 'later'):
            if (shots / f'{shot}.png').exists():
                results[shot] = compare(shots / f'{shot}.png', port_bmp, out / f'{level}-{shot}.png')
        best = min(results, key=results.get)
        (out / f'{level}-{best}.png').replace(out / f'{level}.png')
        (out / f'{level}-{"later" if best == "start" else "start"}.png').unlink(missing_ok=True)
        share, white = results[best]
        print(f'level {level}: {share:.1%} of the game area differs ({white:.1%} white in the port) -> {out / f"{level}.png"}')


if __name__ == '__main__':
    main()
