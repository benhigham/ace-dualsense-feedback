# What real ACE recordings show

> **The app replaces this recorder.** Its "Record a drive" ([#45](https://github.com/benhigham/ace-dualsense-feedback/issues/45)) saves the last 2 minutes in the same format, with the driver's name and car IDs already blanked. It passed on a real drive on 22 December 2026 ([#46](https://github.com/benhigham/ace-dualsense-feedback/issues/46)). These findings and `acetrec.py` still apply.

Findings for [issue #7](https://github.com/benhigham/ace-dualsense-feedback/issues/7), 14 December 2026. They confirm or correct the [telemetry research](https://github.com/benhigham/ace-dualsense-feedback/blob/research/ace-telemetry/docs/research/ace-telemetry.md).

**Setup:** ACE 0.10.1 on Windows 11, offline practice, DualSense over USB through Steam Input.

**Data:** 24 [recordings](https://github.com/benhigham/ace-dualsense-feedback/releases/tag/recordings-ace-0.10.1) of five cars at Brands Hatch, Monza and the Nordschleife. They hold about 1.68 million live physics frames, of which the recorder missed about 50.

## Timing and layout

- **Page sizes:** 4096 (physics), 8192 (graphics) and 4096 bytes (static). Nothing is stored past the known structs.
- **Physics:** 333.3 Hz while driving. **Graphics:** roughly 95 to 125 Hz, so it lags physics by up to about 10 ms.
- **Half-written frames:** the counter changed during 1 in about 5,000 copies. Copy, check the counter, and retry.
- **`sm_version`** is still `1.0`.
- **A high-resolution Windows timer** polled at 1,000 Hz behind the full-screen game without trouble.

## Cars

| Car | Drive | `currentMaxRpm` | Shift-up flag from | Limiter flag from | Gear with no shift-up flag |
| --- | --- | --- | --- | --- | --- |
| Mercedes-AMG GT2 | Rear | 7,000 | 6,800 | 6,700 | 3rd |
| Hyundai i30 N | Front | 6,750 | 6,200 | 6,450 | 4th |
| Audi RS 3 | All | 7,200 | 6,800 | 6,900 | 4th |
| Caterham Academy | Rear | 6,900 | 6,400 | 6,600 | 3rd |
| Alfa Romeo Junior (electric) | Front | 15,200 | 6,400 | 14,900 | None, but it has one gear |

- **The limiter flag is always `currentMaxRpm` minus 300.** It says nothing about the limiter cutting in.
- **The shift-up point varies by car,** from 200 to 550 RPM below the redline. In every petrol car, one gear never sets the flag.
- **In the electric car the shift-up flag is meaningless:** it is on for most of the drive. `engine_type` (graphics, offset 2416) is 1 for electric and 0 for the others, so the app can tell.
- **RPM can go far past the redline** on a bad downshift: 11,926 in the i30 N. Clamp it.

## Slip, ABS and TC

- **Signs are the same in all five cars:** `slipRatio` is negative under braking, and positive on the driven wheels under power.
- **A locked wheel reads -1.** The AMG with ABS off spent about 12 seconds locked, and the Caterham about 9.
- **The tyre `lock` flag never came on,** in any car.
- **`abs` and `tc` are 0 or 1 in road cars too.** They stay 0 with the aid off or not fitted. `absInAction` and `tcInAction` are always 0.
- **The levels are readable:** `tc_level`, `abs_level` and `esc_level` (graphics, offsets 1872, 1874 and 1875) matched the aids in use.

Slip of the worst wheel while the aid is working (middle 80% of frames):

| Aid | Typical | Range |
| --- | --- | --- |
| ABS, AMG | -0.10 to -0.13 | -0.07 to -0.30 |
| ABS, road cars | -0.10 to -0.15 | -0.07 to -0.26 |
| TC, AMG | 0.08 to 0.10 | 0.07 to 0.15 |
| TC, i30 N | 0.16 | 0.03 to 0.19 |

## Vibration values

These frequencies are reliable, because every physics frame was recorded. They are the same in every car.

| Field | Shape | Frequency | Strength |
| --- | --- | --- | --- |
| `absVibrations` | Square wave | About 16 Hz | Always ±1 |
| `slipVibrations` | Smooth wave | About 18 to 19 Hz | Grows with slip |
| `kerbVibration` | Sawtooth | Rises with speed: about 20 Hz at 50 km/h, 40 Hz at 115 km/h, 70 Hz at 200 km/h | ±0.3 or ±0.1, depending on the kerb |
| `roadVibrations` | Noise | No clear frequency | Grows with speed and rough ground |

- **Kerbs:** the stronger wave repeats about every 0.8 m of kerb. The field doesn't say which side the kerb is on. `suspensionTravel` does: the wheels on the kerb usually move 2 to 6 times faster than the others.
- **ACE's Vibrations and Rumble Effects settings don't change any of these values.** Force feedback settings weren't tested.

## Suspension

Compression is positive in all five cars. The rest position varies from about -0.04 to +0.04 m by car and axle, so use the rate of change.

## Collisions and damage

- **With damage at 0%, every damage value stays at 0,** even in a 147 G crash. Damage can't be relied on to detect collisions.
- **Horizontal G works instead.** It rarely passed 3 G in normal laps, and the deliberate hits peaked at 5 to 147 G. Vertical G is less useful, because bumps and kerbs also move it.
- **The graphics page's damage reaches its maximum early.** A few light taps took it from 0 to 1.

## When the numbers can't be trusted

| Situation | What ACE does |
| --- | --- |
| Pausing | Status 3 at once. Values fade to 0 over about 1 second, and the counter then runs at about 800 a second |
| Resuming | Status 2 at once. Values fade back in over about 2 seconds with the counter frozen, then the counter jumps by 668. Gear and RPM read 0 until the fade ends |
| Setup page | Status 3, everything 0 |
| Alt-tabbing | Stays live |
| **Replay** | **Status 0 and everything 0,** including during pause, rewind and fast-forward. Status 1 was never seen |
| Returning to the menu from a pause | Status 0, values stay at 0 |
| Quitting normally | Status 0 about 1 second before the process ends |
| **Force-closing** | **Status stays at 2 and the last driving values stay.** They were frozen for 14 seconds before the process ended |
| Loading a session | Physics appears 35 to 38 seconds after the other two pages. Status turns live about 10 seconds after that |

- **A live status isn't enough.** If the counter *and* the values stop changing for longer than a moment, telemetry is lost.
- **An open page outlives ACE.** Windows keeps it while any program holds it open, so the app must also watch the ACE process and close the pages when it ends. All three pages were gone once the recorder closed them.
- **ACE started normally both times** with the recorder already running.

## Not tested

- Pausing in an online session.
- Whether the flags match each car's own shift lights.
- Force feedback settings, and kerb types other than Monza's.
- All-wheel-drive TC, hybrid cars, and cars with DRS.

## Using the recordings

`python3 acetrec.py FILE` prints a summary, and `acetrec.read(FILE)` returns every record. Each file is gzip-compressed:

1. `ACETREC1`, then a 4-byte length and a JSON header.
2. Records until the end of the file: type (1 byte), time in ticks (8), counter before and after the copy (4 each), data length (4), then the data.

Types 0, 1 and 2 are whole physics, graphics and static pages, saved whenever any byte changed. Type 3 is a text event, such as the game closing. Numbers are little-endian.

The driver name, car IDs and car ID list are blanked in the graphics page (bytes 8 to 39, 3020 to 3085 and 3940 to 4899), because a car's ID differs between players.

Ignore the first 2.5 seconds after a resume when measuring anything.
