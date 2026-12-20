"""Put the original game with its debug mode on in both builds, its data files,
`Register Harry` and fan worlds into the emulators' shared folder (the Mac's
"Unix" disk; Basilisk II and SheepShaver share re/work/emu-ppc/shared), as the
folder "Harry Worlds". Used to look at fan worlds in the original on real
Toolbox code (68k in Basilisk II, PowerPC in SheepShaver) - systemless is only
for looking, and differs where its Toolbox does (no ditherCopy, for one).

Debug mode on (NOTES.md, "Cheats / Easter eggs"): the PowerPC build's
`InitAppGlobals` byte as in sheepshaver_debug.py, and the 68k build's
`clr.b $7f1a.l` at CODE 1 offset 0x1490 made `st.b $7f1a.l` (4239 -> 50f9).
In play, F11 goes to the next level.

In the original: File > New Game In Custom World (needs a registered copy:
Register Harry beside it, the code from harry_license.py), not a double-click
on the world in the Finder (BUGS.md: the world stays open).

Usage: re/work/venv/bin/python3 -I re/tools/shared_worlds.py WORLD_FILE... [--work re/work]
"""
import argparse
import os
import pathlib
import struct
import sys

sys.path.insert(0, os.path.dirname(__file__))
from sheepshaver_debug import CLEAR_DEBUG, DATA_FILES, PATCHED, macbinary, write_mac_file  # noqa: E402
from sl_world import resource_fork  # noqa: E402

CODE1_CLEAR_DEBUG_AT = 0x1490
CLR_B_ABS_LONG = b"\x42\x39"
ST_B_ABS_LONG = b"\x50\xf9"


def resource_offset(rsrc, wanted_type, wanted_id):
    """Offset of a resource's data in a resource fork."""
    data_offset, map_offset = struct.unpack(">II", rsrc[0:8])
    resource_map = rsrc[map_offset:]
    type_list = resource_map[struct.unpack(">H", resource_map[24:26])[0]:]
    for type_index in range(struct.unpack(">H", type_list[0:2])[0] + 1):
        resource_type, count, reference_list = struct.unpack(">4sHH", type_list[2 + 8 * type_index:10 + 8 * type_index])
        if resource_type != wanted_type:
            continue
        for entry in range(count + 1):
            at = reference_list + 12 * entry
            resource_id, _, attributes_and_offset = struct.unpack(">hhI", type_list[at:at + 8])
            if resource_id == wanted_id:
                return data_offset + (attributes_and_offset & 0xFFFFFF) + 4
    sys.exit(f"no {wanted_type.decode()} {wanted_id}")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("worlds", nargs="+", type=pathlib.Path)
    parser.add_argument("--work", default="re/work")
    arguments = parser.parse_args()
    out = os.path.join(arguments.work, "emu-ppc", "shared", "Harry Worlds")
    os.makedirs(out, exist_ok=True)

    name, file_type, creator, flags, data, rsrc = macbinary(os.path.join(arguments.work, "installed", "Harry 1.0.1.bin"))
    at = data.find(CLEAR_DEBUG)
    if at < 0 or data.find(CLEAR_DEBUG, at + 1) >= 0:
        sys.exit("the PowerPC debug flag's clearing is not where it was")
    data = data[:at] + PATCHED + data[at + len(PATCHED):]
    at68k = resource_offset(rsrc, b"CODE", 1) + CODE1_CLEAR_DEBUG_AT
    if rsrc[at68k:at68k + 2] != CLR_B_ABS_LONG:
        sys.exit("the 68k debug flag's clearing is not where it was")
    rsrc = rsrc[:at68k] + ST_B_ABS_LONG + rsrc[at68k + 2:]
    write_mac_file(os.path.join(out, name + " (debug)"), file_type, creator, flags, data, rsrc)
    print(f"{name} (debug): both builds")

    for data_file in DATA_FILES + ["Register Harry.bin"]:
        name, file_type, creator, flags, data, rsrc = macbinary(os.path.join(arguments.work, "installed", data_file))
        write_mac_file(os.path.join(out, name), file_type, creator, flags, data, rsrc)
    for world in arguments.worlds:
        world_name = world.name.removesuffix(".rsrc")
        write_mac_file(os.path.join(out, world_name), b"Hwld", b"Hary", 0, b"", resource_fork(world))
        print(f"{world_name}: Hwld/Hary")
    print("written to", out)


if __name__ == "__main__":
    main()
