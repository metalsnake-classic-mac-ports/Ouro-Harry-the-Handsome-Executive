"""List the tile sets of the fan worlds (re/work/worlds) that the original
dithers: their PICT's first pixel opcode has the transfer mode ditherCopy (64)
and its colours are not all in clut 8 (direct colour, or an indexed picture
whose colour table has colours outside it). `LoadEncFaceSetFromPICT` draws the
set with `DrawPicture` into an 8-bit GWorld, so QuickDraw dithers those; the
port maps each colour to the nearest (BUGS.md, "Fan tile sets are not
dithered").

Usage: re/work/venv/bin/python3 -I re/tools/world_dither.py
"""
import struct, sys, pathlib
sys.path.insert(0, __import__("os").path.dirname(__file__))
from sl_world import resource_fork

steps = [0xFF, 0xCC, 0x99, 0x66, 0x33, 0x00]
clut8 = {(r, g, b) for r in steps for g in steps for b in steps}
for v in [0xEE, 0xDD, 0xBB, 0xAA, 0x88, 0x77, 0x55, 0x44, 0x22, 0x11]:
    clut8 |= {(v, 0, 0), (0, v, 0), (0, 0, v), (v, v, v)}

def resources(rsrc):
    data_off, map_off = struct.unpack(">II", rsrc[0:8])
    mp = rsrc[map_off:]
    tl = mp[struct.unpack(">H", mp[24:26])[0]:]
    res = {}
    for i in range(struct.unpack(">H", tl[0:2])[0] + 1):
        rtype, n, ref = struct.unpack(">4sHH", tl[2 + 8 * i:10 + 8 * i])
        for j in range(n + 1):
            rid, _, attr_off = struct.unpack(">hhI", tl[ref + 12 * j:ref + 12 * j + 8])
            at = data_off + (attr_off & 0xFFFFFF)
            ln = struct.unpack(">I", rsrc[at:at + 4])[0]
            res[(rtype, rid)] = rsrc[at + 4:at + 4 + ln]
    return res

def first_pixel_op(p):
    """Walk a version 2 PICT's opcodes to the first pixel opcode: (op, depth, mode, colours outside clut 8)."""
    pos = 10 + 2 + 2 + 2 + 24  # size + frame, version op + version, header op + header
    while pos + 2 <= len(p):
        op = struct.unpack(">H", p[pos:pos + 2])[0]; pos += 2
        if op in (0x98, 0x99):
            pm = pos
            depth = struct.unpack(">H", p[pm + 28:pm + 30])[0]
            ct = pm + 46
            n = struct.unpack(">H", p[ct + 6:ct + 8])[0] + 1
            outside = sum(1 for k in range(n) if tuple(v >> 8 for v in struct.unpack(">HHH", p[ct + 8 + 8 * k + 2:ct + 8 + 8 * k + 8])) not in clut8)
            after = ct + 8 + 8 * n + 16
            mode = struct.unpack(">H", p[after:after + 2])[0]
            return hex(op), depth, mode, outside
        if op in (0x9a, 0x9b):
            pm = pos + 4
            depth = struct.unpack(">H", p[pm + 28:pm + 30])[0]
            after = pm + 46 + 16
            return hex(op), depth, struct.unpack(">H", p[after:after + 2])[0], None
        if op == 0x00: continue
        if op == 0x1e: continue
        if op == 0x01: pos += struct.unpack(">H", p[pos:pos + 2])[0]; pos += pos % 2; continue
        if op == 0xa1: pos += 2; pos += 2 + struct.unpack(">H", p[pos:pos + 2])[0]; pos += pos % 2; continue
        if op == 0xa0: pos += 2; continue
        if op == 0x0c00: pos += 24; continue
        if op in (0x1a, 0x1b, 0x1f, 0x1d): pos += 6; continue
        if op in (0x03, 0x04, 0x05, 0x08, 0x0d, 0x15, 0x16): pos += 2; continue
        if op in (0x06, 0x07, 0x0b, 0x0c, 0x0e, 0x0f, 0x2e): pos += 4; continue
        if op == 0xff: return None
        return ("unknown", hex(op))
    return None

for f in sorted(pathlib.Path("re/work/worlds").rglob("*")):
    if not f.is_file(): continue
    raw = f.read_bytes()
    if raw[:4] != b"\x00\x05\x16\x07" or b"HwldHary" not in raw[:0x80]: continue
    try:
        res = resources(resource_fork(f))
    except Exception as e:
        print(f, "unreadable", e); continue
    sets = set()
    for (t, rid), h in res.items():
        if t == b"Hlvl" and len(h) >= 0x12100:
            fg, bg = struct.unpack(">hh", h[0x120fc:0x12100])
            sets |= {("fg", fg), ("bg", bg)}
    dithered = []
    for kind, pid in sorted(sets):
        p = res.get((b"PICT", pid))
        if not p: continue
        info = first_pixel_op(p)
        if info and len(info) == 4 and info[2] & 64 and (info[3] is None or info[3] > 0):
            dithered.append((kind, pid, info))
    if dithered:
        print(f.relative_to("re/work/worlds"), f"({len(sets)} sets used):", ", ".join(f"{kind} {pid} (op {info[0]}, {info[1]}-bit, {info[3] if info[3] is not None else 'direct, pixels not checked'} colours outside clut 8 by their high bytes)" for kind, pid, info in dithered))
