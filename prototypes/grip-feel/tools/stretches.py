"""Cuts the 22-second stretches in src/rec/ out of the recordings (issue #7's release).

    python3 tools/stretches.py FOLDER_WITH_RECORDINGS   # needs numpy and the release's acetrec.py there

Layout, little-endian: frames and columns (u32), redline and grip limit (f32), one scale per column
(f32), then frames x columns of i16."""

import struct
import sys
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

import numpy as np

folder = Path(sys.argv[1] if len(sys.argv) > 1 else ".").resolve()
sys.path.insert(0, str(folder))
import acetrec  # noqa: E402

# name: (recording, start in seconds, redline or 0 for electric, grip limit in degrees from issue #19)
STRETCHES = {
    "kerbs": ("amg-kerbs-left", 57.0, 7000, 4.5),
    "busy": ("caterham", 451.0, 6900, 5.5),
    "slabs": ("rs3", 315.0, 7200, 5.5),
    "taps": ("amg-collision-light", 31.5, 7000, 4.5),
    "crash": ("amg-collision-heavy", 58.5, 7000, 4.5),
    "grass": ("junior", 183.0, 0, 7.5),
}
COLUMNS = [(28, "f", 1), (4, "f", 1), (8, "f", 1), (20, "i", 1), (16, "i", 1), (44, "f", 1), (52, "f", 1), (184, "f", 4),
           (640, "f", 4), (656, "f", 4), (784, "f", 4), (252, "f", 1), (204, "f", 1), (568, "f", 1), (576, "f", 1)]  # fmt: skip


def cut(name):
    recording, start, redline, limit = STRETCHES[name]
    path = next(folder.glob(recording + "*.acetrec"))
    rows, first, last = [], None, None
    for r in acetrec.read(str(path))[1]:
        if r.type != acetrec.PHYSICS or r.data[:4] == last:
            continue
        last = r.data[:4]
        first = r.seconds if first is None else first
        if r.seconds - first > start + 22:
            break
        if r.seconds - first >= start:
            rows.append([v for at, kind, n in COLUMNS for v in struct.unpack_from(f"<{n}{kind}", r.data, at)])
    a = np.array(rows, dtype=np.float64)
    scale = np.maximum(np.abs(a).max(0), 1e-6) / 32767
    out = struct.pack("<IIff", *a.shape, redline, limit) + scale.astype("<f4").tobytes()
    out += np.round(a / scale).astype("<i2").tobytes()
    Path(__file__).parent.parent.joinpath("src/rec", name + ".bin").write_bytes(out)
    return f"{name}: {a.shape[0]} frames, {a[:, 0].min():.0f} to {a[:, 0].max():.0f} km/h"


if __name__ == "__main__":
    with ProcessPoolExecutor() as pool:
        print(*pool.map(cut, STRETCHES), sep="\n")
