"""Reads .acetrec recordings. Run it on files to print a summary: python3 acetrec.py FILE..."""

import collections
import gzip
import json
import re
import struct
import sys

PHYSICS, GRAPHICS, STATIC, EVENT = range(4)
RECORD = struct.Struct("<BqiiI")
Record = collections.namedtuple("Record", "type seconds id_before id_after data")

WHEELS = ("FL", "FR", "RL", "RR")
# name: (offset, format)
FIELDS = {
    "packetId": (0, "i"), "gas": (4, "f"), "brake": (8, "f"), "gear": (16, "i"), "rpms": (20, "i"),
    "steerAngle": (24, "f"), "speedKmh": (28, "f"), "accG": (44, "3f"), "wheelSlip": (56, "4f"),
    "wheelLoad": (72, "4f"), "suspensionTravel": (184, "4f"), "tc": (204, "f"),
    "carDamage": (224, "5f"), "abs": (252, "f"), "currentMaxRpm": (588, "i"),
    "slipRatio": (640, "4f"), "slipAngle": (656, "4f"), "tcinAction": (672, "i"),
    "absInAction": (676, "i"), "suspensionDamage": (680, "4f"), "isEngineRunning": (780, "i"),
    "kerbVibration": (784, "f"), "slipVibrations": (788, "f"), "roadVibrations": (792, "f"),
    "absVibrations": (796, "f"),
}  # fmt: skip


def read(path):
    """Returns the header, then an iterator of records. A cut-off file ends early, without error."""
    stream = gzip.open(path, "rb")
    if stream.read(8) != b"ACETREC1":
        raise ValueError(f"{path} is not an ACE recording")
    header = json.loads(stream.read(struct.unpack("<i", stream.read(4))[0]))

    def records():
        try:
            while head := stream.read(RECORD.size):
                kind, ticks, before, after, length = RECORD.unpack(head)
                data = stream.read(length)
                if len(data) < length:
                    return
                yield Record(kind, ticks / header["ticksPerSecond"], before, after, data)
        except (EOFError, struct.error):
            print(f"{path}: file is cut off", file=sys.stderr)

    return header, records()


def field(page, name):
    offset, fmt = FIELDS[name]
    values = struct.unpack_from("<" + fmt, page, offset)
    return values if len(values) > 1 else values[0]


def text(page, offset, length):
    return page[offset : offset + length].split(b"\0")[0].decode("latin-1")


def summarise(path):
    header, records = read(path)
    print(f"\n== {path}\n{header}")
    counts, strings, ranges = collections.Counter(), collections.defaultdict(set), {}
    gaps, missed, mid_copy, frozen, previous, live = [], 0, 0, 0, None, 0
    status = None
    for r in records:
        counts[r.type] += 1
        if r.type == EVENT:
            print(f"  {r.seconds:8.3f}s  {r.data.decode()}")
            continue
        for s in re.findall(rb"[\x20-\x7e]{4,}", r.data) if counts[r.type] % 200 == 1 else ():
            strings[r.type].add(s.decode())
        if r.type == GRAPHICS:
            status = struct.unpack_from("<i", r.data, 4)[0]
        if r.type != PHYSICS:
            continue
        mid_copy += r.id_before != r.id_after
        packet = field(r.data, "packetId")
        if previous:
            step = packet - previous[0]
            if step == 1:
                gaps.append(r.seconds - previous[1])
            elif step == 0:
                frozen += 1
            elif 1 < step < 10000:
                missed += step - 1
        previous = packet, r.seconds
        if status != 2:
            continue
        live += 1
        for name in FIELDS:
            values = field(r.data, name)
            values = values if isinstance(values, tuple) else (values,)
            old = ranges.setdefault(name, [[v, v] for v in values])
            for pair, v in zip(old, values):
                pair[0], pair[1] = min(pair[0], v), max(pair[1], v)
    print(f"  frames: physics {counts[0]}, graphics {counts[1]}, static {counts[2]}")
    if gaps:
        gaps.sort()
        print(
            f"  physics rate {len(gaps) / sum(gaps):.1f} Hz, gap median {gaps[len(gaps) // 2] * 1e3:.2f} ms"
            f", 99th {gaps[int(len(gaps) * 0.99)] * 1e3:.2f} ms, max {gaps[-1] * 1e3:.2f} ms"
        )
    print(f"  missed {missed}, counter changed mid-copy {mid_copy}, changed while frozen {frozen}")
    print(f"  ranges while live ({live} frames):")
    for name, pairs in ranges.items():
        print(f"    {name:17}", "  ".join(f"{a:.4g} to {b:.4g}" for a, b in pairs))
    for kind, found in sorted(strings.items()):
        print(f"  text in {('physics', 'graphics', 'static')[kind]}: {sorted(found)}")


if __name__ == "__main__":
    for name in sys.argv[1:]:
        summarise(name)
