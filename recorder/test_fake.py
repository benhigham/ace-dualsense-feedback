"""Checks a recording of fake-ace.ps1: python test_fake.py FILE FRAMES_WRITTEN"""

import sys

from acetrec import EVENT, GRAPHICS, PHYSICS, STATIC, field, read, summarise, text

path, written = sys.argv[1], int(sys.argv[2])
summarise(path)
records = list(read(path)[1])
physics = [r for r in records if r.type == PHYSICS]
graphics = [r for r in records if r.type == GRAPHICS]
static = [r for r in records if r.type == STATIC]
events = [r.data.decode() for r in records if r.type == EVENT]

ids = {field(r.data, "packetId") for r in physics}
assert min(ids) < 100, f"first frame recorded was {min(ids)}"
assert len(ids) > (written - min(ids)) * 0.98, f"only {len(ids)} of {written} frames recorded"
assert all(field(r.data, "speedKmh") in (0, 100) or field(r.data, "packetId") == written
           for r in physics)  # fmt: skip
fading = [r for r in physics if 0 < field(r.data, "speedKmh") < 100]
assert len(fading) > 40, "changes during a frozen counter were lost"
assert len(physics[0].data) == 4096 and len(graphics[0].data) == 8192
assert not any(b"SECRET" in r.data for r in records), "driver name was saved"
assert text(graphics[-1].data, 3086, 33) == "fake_car"
assert text(static[-1].data, 15, 15) == "0.0.0-fake"
order = ["not available, error 2", "game process started", "acevo_pmf_physics opened, size 4096",
         "status 2", "status 3", "status 0", "game process exited", "closed by recorder",
         "not available, error 2", "recorder stopped"]  # fmt: skip
rest = iter(events)
for wanted in order:
    assert any(wanted in e for e in rest), f"missing or out of order: {wanted}"
print("\nAll checks passed")
