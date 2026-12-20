#!/bin/sh
# Decompile the original's level editor (Extras:Harry Editor 1.0.0b3, a
# PowerPC application) with the shared pipeline, as run.sh does for the
# game: how it writes Hwld 0 and the levels (NOTES.md, "World Hwld 0").
# Usage: re/ghidra/editor.sh          (from the repository root)
# Needs: re/work/installed/Extras/Harry Editor 1.0.0b3.bin (MacBinary, from
# the installer), Ghidra (brew), re/work/venv with capstone, ouro-tools.
# Output in re/work/editor/: pef.bin (data fork), rsrc.bin (resource
# fork: its dialogs), ppc/game.c and the other files of run_ghidra.sh.
set -e
R="$(cd "$(dirname "$0")/../.." && pwd)"
W="$R/re/work"
TOOLS="${OURO_TOOLS:-$(cd "$R/.." && pwd)/ouro-tools}"
mkdir -p "$W/editor"
"$W/venv/bin/python3" -I - "$W/installed/Extras/Harry Editor 1.0.0b3.bin" "$W/editor" <<'EOF'
import struct, sys
data = open(sys.argv[1], 'rb').read()
# MacBinary: the data fork after the 128-byte header, the resource fork
# after the data fork padded to 128 bytes
data_length, rsrc_length = struct.unpack('>II', data[83:91])
rsrc_at = 128 + (data_length + 127) // 128 * 128
open(sys.argv[2] + '/pef.bin', 'wb').write(data[128:128 + data_length])
open(sys.argv[2] + '/rsrc.bin', 'wb').write(data[rsrc_at:rsrc_at + rsrc_length])
EOF
PATH="$W/venv/bin:$PATH" sh "$TOOLS/re/ppc/run_ghidra.sh" "$W/editor/pef.bin" "$W/editor/ppc"
