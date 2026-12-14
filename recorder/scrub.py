"""Makes public copies of recordings with player-specific IDs blanked: scrub.py OUT_DIR FILE..."""

import gzip
import json
import pathlib
import struct
import sys

from acetrec import EVENT, GRAPHICS, RECORD, read

# Graphics page: focused_car_id and player_car_id (16 bytes each), driver name and surname, and the car_ids array.
BLANK = ((8, 40), (3020, 3086), (3940, 4900))


def scrub(source, out_dir):
    header, records = read(source)
    ticks = header["ticksPerSecond"]
    header["blanked"] = "graphics bytes " + ", ".join(f"{a} to {b - 1}" for a, b in BLANK)
    target = pathlib.Path(out_dir) / (pathlib.Path(source).name.removesuffix(".gz"))
    ids, count, live, mid_copy, graphics, status = set(), 0, 0, 0, 0, None
    with open(target, "xb") as raw, gzip.GzipFile("", "wb", 6, raw, mtime=0) as out:
        text = json.dumps(header).encode()
        out.write(b"ACETREC1" + struct.pack("<i", len(text)) + text)
        for r in records:
            data = r.data
            if r.type == GRAPHICS:
                ids |= {data[24:40], data[24:32], data[32:40]}
                status = data[4]
                graphics += status == 2
                page = bytearray(data)
                for a, b in BLANK:
                    page[a:b] = bytes(b - a)
                data = bytes(page)
            elif r.type == 0 and status == 2:
                live += 1
                mid_copy += r.id_before != r.id_after
            count += 1
            out.write(RECORD.pack(r.type, round(r.seconds * ticks), r.id_before, r.id_after, len(data)))
            out.write(data)
    ids = {i for i in ids if any(i)}
    copied = 0
    for r, o in zip(read(target)[1], read(source)[1], strict=True):
        copied += 1
        assert not any(i in r.data for i in ids), f"{target}: ID left in page {r.type}"
        assert (r.type, r.seconds, r.id_before, r.id_after) == (o.type, o.seconds, o.id_before, o.id_after)
        if r.type != GRAPHICS:
            assert r.data == o.data
    assert copied == count
    print(f"{target.name}: {count} records, live {live}, mid-copy {mid_copy}, graphics live {graphics}")


if __name__ == "__main__":
    for name in sys.argv[2:]:
        scrub(name, sys.argv[1])
