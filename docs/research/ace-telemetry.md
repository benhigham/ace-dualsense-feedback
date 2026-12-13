# What telemetry does ACE publish?

Research for [issue #2](https://github.com/benhigham/ace-dualsense-feedback/issues/2), 13 December 2026. The current game version is 0.10.1 ([11 December][n-0101]).

## Short answer

ACE publishes enough telemetry for every effect we have planned, and the data is good. Most of what we need is on one 800-byte page that has kept the same layout since at least version 0.6.

- **There is official documentation:** a [Steam guide][guide] from April 2026, with the full structs. It is wrong about several fields we care about, and it hasn't been updated since 0.6.
- **Slip ratio is usable, and it is negative under braking.** It is positive on driven wheels under power.
- **ABS and TC activity are in the fields named `abs` and `tc`.** The fields called `absInAction` and `tcInAction` read 0 in every recording I checked.
- **`slipRatio` and `wheelSlip` are different things.** `wheelSlip` mixes lengthways and sideways slip and has no sign. Use `slipRatio` for the triggers.
- **The shift-up and rev-limiter flags work in one car from 0.9.1,** but they are simple RPM thresholds. The per-tyre lock flag never came on.
- **The four vibration values are signed waveforms from -1 to +1,** not 0 to 1 strengths as documented.
- **Physics updates at about 333 Hz.** Half-written frames are rare but appear to be possible, so read the counter before and after copying.
- **Pausing is not clean.** Values fade out over about a second while the counter stands still. Leaving to the menu keeps the last driving values in memory. Output must depend on the `status` field.
- **The format version string can't be used to detect changes.** It says `1.0` in every version from 0.6.2 to 0.10.1. A reader needs its own plausibility checks.

The biggest gaps are replays, the setup page, and cars that aren't rear-wheel-drive race cars. No recording I found covers them.

## How far to trust this

ACE was not run for this research. Claims are marked by where they come from:

| Mark | Meaning |
| --- | --- |
| **Official** | The Steam guide or the patch notes |
| **Measured** | I decoded public raw recordings of real ACE sessions and checked the numbers |
| **Project** | Another project's code or notes say so; I didn't verify it myself |
| **Inferred** | My reasoning, not directly observed |

The recordings are test fixtures in [RaceIQ][riq-rec], which hold byte-for-byte copies of the pages:

| Recording | Game version | Car | Frames |
| --- | --- | --- | --- |
| `ac-evo-2026-04-15…` | Not recorded (static page empty); made on 0.6 release day | Porsche 992 GT3 R | 20,407 |
| `session-ac-evo-mid-2026-04-21…` | 0.6.2 | Porsche 992 GT3 R | 21,697 |
| `session-ac-evo-menu-exit-2026-04-23…` | 0.6.2 | None (pause and menu only) | 11,601 |
| `ac-evo-unknown-track-session17` | 0.8.0.1 | Audi R8 LMS GT3 Evo II | 22,458 |
| `ac-evo-tourist-2026-10-10` | 0.9.1 | Mercedes-AMG GT2 | 232,858 (some repeated) |
| `ac-evo-eifel-restart-2026-12-12` | 0.10.1 | Mercedes-AMG GT2 | 13,147 |

Three limits apply to everything marked **Measured**:

- All three cars are rear-wheel-drive race cars with ABS and TC.
- The recorder sampled at roughly 63 to 94 Hz, well below the physics rate.
- I don't know the input device or force feedback settings used.

RaceIQ is AGPL-3.0, so its recordings shouldn't be copied into this MIT repo. They can still be used locally for development.

## What is official

**Official.** The [Shared Memory Documentation guide][guide] was posted on 15 April 2026 and last updated on 17 April. The account that posted it, Rwaggy505Games, also posts the game's official Steam announcements, so I treat it as official even though it isn't a Kunos-named account. The tables are images. RaceIQ keeps a [PDF copy][riq-pdf], and [dSyncro's header][dsy] has the same structs as text.

The patch notes mention telemetry five times:

| Version | Date | What it says |
| --- | --- | --- |
| [0.5][n-05] | 12 Feb 2026 | Physics channel updates, "added blending to shared memory when game is paused", and "disabled shared memory output while setup page is active" |
| [0.6][n-06] | 15 Apr 2026 | "Official MoTeC telemetry support via an updated sharedmemory stack" |
| [0.6.2][n-062] | 21 Apr 2026 | "Improvements to Shared Memory mapping" |
| [0.6.3][n-063] | 6 May 2026 | Fix for a startup crash "caused by the shared memory writer", and "additional protections" |
| 0.7 to [0.10.1][n-0101] | Jun to Dec 2026 | Nothing about shared memory |

The guide mentions an example solution. I couldn't find it published anywhere.

## Layout

**Official**, and confirmed by decoding the recordings. All three pages are little-endian with 4-byte packing ([`#pragma pack(4)`][dsy-pack]). Strings are fixed-length, single-byte and zero-terminated. Booleans are one byte.

| Page | Struct size | Observed mapping size | Contents |
| --- | --- | --- | --- |
| `Local\acevo_pmf_physics` | 800 | 4096 | Car physics, all 4-byte fields |
| `Local\acevo_pmf_graphics` | 4900 | 8192 | Status, dashboard, aids, damage, timing |
| `Local\acevo_pmf_static` | 208 | 4096 | Versions, session, track |

Struct sizes come from [IRMS][irms-size], which checks its offsets [against a C++ compiler][irms-comp]. Mapping sizes come from [a 0.8.1 capture by MarvinsAIRARefactored][maira-size], and are the struct sizes rounded up to whole 4 KB memory pages.

### Offsets we need

Wheel order is front left, front right, rear left, rear right.

| Page | Field | Offset | Type |
| --- | --- | --- | --- |
| Physics | `packetId` | 0 | int |
| Physics | `gas`, `brake` | 4, 8 | float |
| Physics | `gear`, `rpms` | 16, 20 | int |
| Physics | `steerAngle`, `speedKmh` | 24, 28 | float |
| Physics | `velocity` | 32 | float[3] |
| Physics | `accG` | 44 | float[3] |
| Physics | `wheelSlip` | 56 | float[4] |
| Physics | `wheelLoad` | 72 | float[4] |
| Physics | `suspensionTravel` | 184 | float[4] |
| Physics | `tc` | 204 | float |
| Physics | `carDamage` | 224 | float[5] |
| Physics | `abs` | 252 | float |
| Physics | `localVelocity` | 568 | float[3] |
| Physics | `currentMaxRpm` | 588 | int |
| Physics | `slipRatio`, `slipAngle` | 640, 656 | float[4] |
| Physics | `tcinAction`, `absInAction` | 672, 676 | int |
| Physics | `suspensionDamage` | 680 | float[4] |
| Physics | `isEngineRunning` | 780 | int |
| Physics | `kerbVibration`, `slipVibrations`, `roadVibrations`, `absVibrations` | 784, 788, 792, 796 | float |
| Graphics | `packetId`, `status` | 0, 4 | int |
| Graphics | `rpm` | 40 | uint16 |
| Graphics | `is_rpm_limiter_on`, `is_change_up_rpm`, `is_change_down_rpm` | 42, 43, 44 | bool |
| Graphics | `tc_active`, `abs_active` | 45, 46 | bool |
| Graphics | `gear_int` | 68 | int16 |
| Graphics | `rpm_percent` | 72 | float |
| Graphics | Tyre `slip`, `lock` (front left) | 220, 224; add 256 for each further wheel | float, bool |
| Graphics | `car_damage` | 1260 | 128-byte struct |
| Graphics | `car_model` | 3086 | char[33] |
| Static | `sm_version`, `ac_evo_version` | 0, 15 | char[15] |

### Where implementations disagree

**On layout, very little.** dSyncro's header and [Simulator Controller's copy][sc-header] have identical fields. The physics offsets match in every project I compared. The only real layout question is the end of the graphics page:

- The guide's images stop at `use_single_compound`, which makes 3940 bytes.
- dSyncro and Simulator Controller add [`car_ids[60][2]`][dsy-carids], which makes 4900.
- [RaceIQ][riq-size] decodes the first 3944 and notes extra car ID data after 3940.

The array is real. IRMS's [0.6.2 capture][irms-fix] already has the player's car ID in its first entry (**Measured**). An [independent mod][ht-size] also gives the page size as 0x1324, which is 4900. None of the fields we need are near it.

**On meaning, quite a lot.** The recordings settle these:

| Field | Who says what | What the recordings show |
| --- | --- | --- |
| `abs`, `tc` against `absInAction`, `tcInAction` | [Guide][dsy-tc]: the first pair are intensity, the second pair are on/off. [live-telemetry-evo][lte-aids]: the first pair are strength settings, the second pair are live. [ac-evo-pedal-telemetry][hk-aids]: the second pair are always 0 | The second pair are always 0. The first pair are the live signal, but only ever 0 or 1 |
| `accG` order | [Guide][dsy-accg]: lateral, longitudinal, vertical. [live-telemetry-evo][lte-accg]: lateral, vertical, longitudinal | live-telemetry-evo is right |
| Vibration values | [Guide][dsy-vib]: "intensity". [live-telemetry-evo][lte-vib]: 0 to 1 | Signed, -1 to +1 |
| `steerAngle` | Guide: -1 to +1. [live-telemetry-evo][lte-steer]: radians | The guide is right |
| `carDamage` | Guide: 0 to 1. [live-telemetry-evo][lte-damage]: larger absolute units | live-telemetry-evo is right |

### Race Element's ACE support

The map uses Race Element as the counter-example, so I checked why its triggers feel the way they do. This is from reading the code; I haven't run it.

- Its generic trigger code reads only [pedal position and slip][re-haptics]. With slip below a threshold it sends "normal", meaning no resistance at all. ABS isn't used.
- For ACE, its "slip ratio" is [actually `wheelSlip`][re-slip], which is [combined slip with no sign](#wheelslip-is-not-slip-ratio). The brake trigger therefore also reacts to cornering slip.
- It reads ABS and TC activity from [the two fields that are always 0][re-aids].
- **Inferred:** much of its graphics page is probably misread. Its [boolean fields][re-bool] have no explicit one-byte size, and .NET treats them as four bytes by default.

The harsh on/off feel and missing effects therefore come from Race Element's design. They aren't evidence of a limit in ACE's telemetry.

## Which fields ACE fills in

All of this is **Measured** unless marked otherwise. "Moving" means status is live and speed is above 40 km/h.

| Field | Filled in? | What it means in practice |
| --- | --- | --- |
| `slipRatio` | Yes | Signed. Negative when braking, positive under power |
| `slipAngle` | Yes | Radians, opposite sign to steering |
| `wheelSlip` | Yes | Lengthways and sideways slip combined; never negative, no upper limit |
| Tyre `slip` (graphics) | Yes | Follows `wheelSlip` |
| Tyre `lock` (graphics) | **No** | Always 0, even with a wheel stopped |
| `abs`, `tc` | Yes | Exactly 0 or 1: working right now or not |
| `absInAction`, `tcInAction` | **No** | Always 0 |
| `abs_active`, `tc_active` (graphics) | Only from 0.9.1 | Same signal, slightly late |
| `kerbVibration`, `slipVibrations`, `roadVibrations`, `absVibrations` | Yes | Signed waveforms |
| `suspensionTravel` | Yes | Metres, compression is positive, rest point differs by car |
| `wheelLoad` | Yes | Newtons, 0 when a wheel is in the air |
| `rpms`, `currentMaxRpm` | Yes | Redline is fixed per car |
| `is_rpm_limiter_on`, `is_change_up_rpm`, `is_change_down_rpm` (graphics) | Only from 0.9.1 | RPM thresholds, with a gap in third gear |
| `gear` | Yes | 0 reverse, 1 neutral, 2 first |
| `accG` | Yes | Lateral, vertical, longitudinal, with gravity removed |
| `carDamage`, `suspensionDamage` | Yes | Two different scales |

"Only from 0.9.1" has a catch: the recordings with empty flags also use different cars, so the car could be the cause.

### Slip ratio and slip angle

Slip ratio behaves like (wheel speed - car speed) / car speed. A locked wheel is about -1.

| Recording | Wheels negative under hard braking | Typical value there | Driven wheels positive at full throttle | Typical value there |
| --- | --- | --- | --- | --- |
| 0.6 | 99.9 to 100% | -0.05 to -0.06 | 95 to 96% | +0.01 |
| 0.6.2 | 92 to 94% | -0.05 | 99% | +0.01 |
| 0.8.0.1 | 98 to 99.6% | -0.02 to -0.03 | 98% | +0.01 |
| 0.9.1 | 97 to 98% | -0.03 to -0.05 | 98% | +0.01 |
| 0.10.1 | 95 to 99% | -0.06 to -0.07 | 95 to 97% | +0.04 to +0.05 |

Hard braking means more than 50% brake and less than 5% throttle. Full throttle means more than 90% throttle.

- **It blows up at low speed.** Values reach 24 below 20 km/h. Clamp it, and fade slip effects out below about 20 km/h.
- **Grip limit:** while ABS is working, the typical value is about -0.04 to -0.10. While TC is working, it is about +0.04 to +0.135.

Slip angle has the opposite sign to steering, where positive steering is right. It is limited to ±π/2 and also means little at walking pace.

### `wheelSlip` is not slip ratio

The guide describes `wheelSlip` only as a ["tyre slip value"][dsy-slip]. The recordings show it is a combined figure:

- It was never negative in any moving frame, while `slipRatio` was negative in more than half of them.
- **In a straight line** it follows the size of `slipRatio` (correlation 0.88 to 0.99), at about 9 to 12 times the value.
- **In corners with almost no slip ratio** it follows the size of `slipAngle` (correlation 0.77 to 0.96), at about 8 to 12 times the value.
- A rough formula is 10 × √(`slipRatio`² + `slipAngle`²), with the angle in radians. It is an approximation and fits some recordings much better than others.

So `wheelSlip` can't tell braking from wheelspin, or either from cornering. It also spikes into the millions in a crash. `slipRatio` is the right input for both triggers. `wheelSlip` could still suit a general "near the limit" haptic effect, if clamped.

### ABS and TC

| Recording | Moving frames with `abs` on | With `tc` on | Any frame with `absInAction` or `tcInAction` on |
| --- | --- | --- | --- |
| 0.6 | 368 | 1,705 | 0 |
| 0.6.2 | 686 | 958 | 0 |
| 0.8.0.1 | 34 | 73 | 0 |
| 0.9.1 | 5,507 | 12,384 | 0 |
| 0.10.1 | 1,073 | 2,486 | 0 |

ac-evo-pedal-telemetry [found the same][hk-aids] independently. ACC's TC flag is reportedly unused too, but I didn't check that.

`abs` and `tc` are only ever exactly 0 or 1, so they say when an aid is working but not how hard. The ABS and TC level settings are elsewhere, in the graphics page's electronics struct.

From 0.9.1 the graphics flags agree with the physics fields most of the time: about 91% for TC, and 67 to 79% for ABS. The differences look like delay from the slower graphics page (**Inferred**). Use the physics fields.

### Vibration values

These are wave samples to play back, not strengths. About half of all nonzero samples are negative. A reader that clamps them at zero, as [OpenShaker does][os-clamp], loses half the wave.

| Field | Active | Range | Character |
| --- | --- | --- | --- |
| `absVibrations` | Almost only while ABS is working | ±1 | Square-like, about 15.5 Hz |
| `slipVibrations` | 27 to 76% of moving frames | ±1 | About 19 Hz, stronger with more slip |
| `roadVibrations` | Always while moving | ±1 | Noise that grows with speed |
| `kerbVibration` | 6 to 19% of moving frames | ±0.5 | Peaks cluster at 0.1, 0.3 and 0.5 |

**The frequencies are provisional.** The recordings sample too slowly to rule out a faster wave being misread as a slow one.

### Suspension, load and G-forces

- **Suspension travel** ranges from about -0.07 to +0.09 m. It rises with wheel load, so compression is positive. The rest point isn't zero (-0.0375 m at the front of the Audi), so use the rate of change. live-telemetry-evo reports that the [sign varies by car][lte-susp]. I saw no sign of that in three cars.
- **Wheel load** adds up to a plausible car weight of 1,560 to 1,775 kg. It spikes to 270 kN in crashes, so clamp it.
- **Longitudinal G** is positive when accelerating and negative when braking. It matches the rate of change of speed almost exactly (correlation 0.96 to 0.99).
- **Lateral G** is negative in right turns. Paddock also found the [lateral sign mirrored][pad-g] on 0.9.1.
- **Vertical G** is about 0 at rest.
- G-forces jump to ±200 on resets and crashes.

MarvinsAIRARefactored reached the same conclusion about [axis order, signs and gravity][maira-phys] from its own 0.8.1 capture.

### RPM, redline and gear

- `currentMaxRpm` gives a redline per car: 9,400 (Porsche), 8,600 (Audi), 7,000 (AMG GT2). The engine can go slightly past it: 9,500 in the Porsche.
- `rpm_percent` is RPM divided by `currentMaxRpm`. It reaches about 1.05, so don't assume it stops at 1.
- Every gear change passes through neutral for a few frames. A gear-shift effect must ignore that. Also, `gear` reads 0 (reverse) once a pause has zeroed the page.

### Shift, limiter and tyre lock flags

**The RPM flags work in the AMG GT2 on 0.9.1 and 0.10.1.** They behaved identically in both recordings, with no exceptions to these rules:

| Flag | On when | Never on in |
| --- | --- | --- |
| `is_rpm_limiter_on` | 6,700 RPM and above | Any frame below that |
| `is_change_up_rpm` | 6,800 RPM and above | **Third gear** (0 of 2,086 frames above 6,800) |
| `is_change_down_rpm` | Below 4,300 RPM, from second gear up | Reverse, neutral and first |

- **The limiter flag doesn't mean the limiter is cutting,** despite its [description][dsy-lim]. It comes on 300 RPM below `currentMaxRpm` and before the shift-up flag, even off the throttle.
- **The third-gear gap is unexplained.** It could be a fault in the game or in that car's data.
- **They never came on in the 0.6, 0.6.2 and 0.8.0.1 recordings,** even though those cars reached or came close to their redline. I can't tell whether the version or the car is the reason.
- They are on the slower graphics page, so they may arrive a few hundredths of a second late.

They are a promising source of shift points per car, but one car isn't enough to rely on. A fixed fraction of `currentMaxRpm` is a sound fallback, because that field was filled in for every car and version. No hand-made table looks necessary for a basic redline.

**The tyre lock flag doesn't work in any recording.** It stayed 0 for all four wheels, including hundreds of frames where a wheel had almost stopped under braking above 20 km/h. `slipRatio` near -1 detects the same thing.

### Damage

`carDamage` uses large units (up to 388 seen). The graphics page's `car_damage` is the same value divided by 100 and limited to 0 to 1, which makes it easier to use. `suspensionDamage` is already 0 to 1.

### Fields to avoid

- **Always zero in these recordings:** tyre wear, inner/middle/outer tyre temperatures, DRS, KERS, ERS and tyres-off-track count. Hybrid and DRS cars may differ.
- **Not what it says:** `brakeTorque` is documented in Nm but is only brake pedal × brake bias.

## Update rate

| Source | Physics rate |
| --- | --- |
| Measured, 0.9.1 recording timestamps | 333.3 Hz |
| [MarvinsAIRARefactored][maira-phys], 0.8.1 | 330 Hz |
| [RaceIQ][riq-rate] | 336 Hz |
| [OpenShaker][os-rate] | About 316 to 335 Hz |

The graphics page is slower. It is documented as updating once per drawn frame, and I measured about 49 updates a second in one recording.

**Windows timing can quietly limit a reader.** RaceIQ asked for 100 Hz and got about 63, because [the default Windows timer ticks every 15.6 ms][riq-timer]. Raising the timer resolution with `timeBeginPeriod(1)` fixed it. RaceIQ also warns that Windows 11 may ignore this for a minimised or hidden window, which matters for an app that sits in the background.

## Half-written frames

No lock is documented, and nothing proves that the counter protects a write ([godspeed-you's notes][abi] make the same point). The counter is also only at the start of the page, so a reader can't tell from one copy whether the rest is complete.

I tested for mixed frames by comparing two versions of car speed stored 536 bytes apart. Out of about 258,500 moving frames, one disagreed by more than rounding error, and only by 0.006 m/s. Mixed frames are therefore rare and small, at least at these polling rates.

**Recommended:**

1. Read `packetId`, copy all 800 bytes in one go, then read `packetId` again. If it changed, retry. [IRMS does this][irms-read].
2. Check that the length of `velocity` matches the length of `localVelocity`. If not, drop the frame and keep the last good one.
3. Clamp every value before it reaches the controller.

## Menus, pause, replay and setup

`status` on the graphics page is [0 off, 1 replay, 2 live, 3 paused][dsy-status].

| Situation | What happens | Source |
| --- | --- | --- |
| Session loading | Static page can be empty, and status is briefly 0 | Measured |
| Pausing | Status goes to 3 at once. Decimal values fade to 0 over about 1 second while `packetId` is frozen. Then everything is zeroed, including gear and RPM, and `packetId` starts counting again | Measured, 0.6.2; matches the 0.5 "blending" note |
| Resuming | Status goes to 2 at once. Values fade back in over about 2 seconds, again with `packetId` frozen | Measured |
| Leaving to the menu | Status goes to 0 and graphics is zeroed, but **physics keeps its last driving values** | Measured, 0.6.2 |
| Setup page | Output is disabled; what that looks like is unknown | [0.5 patch notes][n-05] |
| Replay | Status should be 1; whether physics is filled in is unknown | Documentation only |

What this means for a reader:

- **Only drive effects when status is 2.** Fade or clear them for any other value.
- **An unchanged `packetId` doesn't mean unchanged data,** and it isn't a reliable pause detector on its own.
- **Treat a counter that stays still for longer than the 2-second resume fade as lost telemetry.** IRMS uses 3 seconds.

One unexplained case: in the 0.8.0.1 recording, physics stayed live for 4,979 frames while status said paused. An online session or a parked car might explain it.

## What broke between versions

| Version | Change | Effect |
| --- | --- | --- |
| 0.6 | Pages renamed from `acpmf_*` to `acevo_pmf_*`, with new graphics and static structs ([guide][guide]) | [Tools stopped finding telemetry][disc] |
| 0.6 | Struct sizes fixed, and `display_current_page_index` grew from 9 to 16 entries ([guide changelog][guide]) | Only matters for headers made before the 31 March revision |
| 0.6 to 0.6.2 | The game could crash at startup if a tool was already using the new pages ([Fanatec forum][fanatec]) | Fixed in [0.6.3][n-063] |
| 0.6.3 | "Access denied" message at startup with Fanatec's app running ([same thread][fanatec]) | One user reported SimHub then stopped receiving data |
| By 0.6.2 | Car ID list at the end of the graphics page | No earlier offsets moved |
| 0.7 to 0.10.1 | No change found | The same offsets decode correctly in 0.8.0.1, 0.9.1 and 0.10.1 |

The physics page didn't change layout in any version I could check. SetupMan's author also found [0.10.0 unchanged][setupman] on a real PC.

**The startup problem matters to us.** I think the safe approach is to open the pages read-only and never create them (**Inferred**). [Race Element][re-create] and [Simulator Controller][sc-create] both use calls that create a page if ACE hasn't yet. A mismatched page created first could plausibly cause that "access denied" message.

### Detecting a layout change

`sm_version` was `1.0` in every version from 0.6.2 to 0.10.1, so it is worth checking but won't warn us reliably. A layered check is better:

1. **Page missing:** if `acevo_pmf_physics` doesn't exist while ACE is running and in a session, report it clearly. This would have caught the 0.6 rename.
2. **Format version:** if `sm_version` isn't `1.0`, don't drive the controller. An empty string means the session is still loading.
3. **Game version:** compare `ac_evo_version` with a tested list. Warn on an unknown version, but don't block, because most updates change nothing.
4. **Size:** each mapping must be at least as big as the struct we read.
5. **Plausibility, on every frame:**
   - Speed from `velocity`, `localVelocity` and `speedKmh` agree.
   - `abs` and `tc` are exactly 0 or 1, and status is 0 to 3.
   - Pedals are 0 to 1, and gear and RPM are in a sensible range.
   - Physics and graphics RPM roughly agree.
   - `car_model` is printable text.

If a check keeps failing, release the triggers, stop haptics and tell the user. IRMS uses [similar checks][irms-check] and documents their weak spot: removed bytes can look like a stopped game.

## Which version each source was checked against

| Source | Checked against |
| --- | --- |
| [Official guide][guide] | 0.6 |
| [dSyncro/acevo-shared-memory][dsy] | Header labelled for 0.6.3; no test against the game found |
| [Simulator-Controller][sc-header] | Not stated; same fields as dSyncro |
| [MarvinsAIRARefactored][maira-size] | Real capture, 0.8.1 |
| [Race Element][re-slip] | Not stated |
| [live-telemetry-evo][lte-aids] | Not stated; notes last updated August 2026 |
| [ac-evo-pedal-telemetry][hk-aids] | 0.6 |
| [RaceIQ][riq-rec] | Real recordings, 0.6 to 0.10.1 |
| [ACEVO-ABI notes][abi] | None: marked "BLOCKED / unverified", with no layout |
| [IRMS][irms-comp] | Real capture, 0.6.2, graphics and static only |
| [SetupMan][setupman] | Live, 0.10.0, parked car only |
| [AC-EVO-Paddock][pad-g] | Only G-forces checked, 0.9.1 |

## What I couldn't establish

- What telemetry contains during a replay or on the setup page.
- Whether the vibration values change with force feedback settings, or when playing on a gamepad instead of a wheel.
- The true frequencies of the vibration waveforms.
- Whether front-wheel-drive, all-wheel-drive, electric and aid-free cars fill in the same fields.
- Why the graphics flags were empty before 0.9.1: the game version or the cars.
- Why the shift-up flag is missing in third gear, and whether the tyre lock flag ever works.
- Any promise from Kunos to keep the layout stable.

## What a real recording must confirm

The recorder should save all three whole pages, unmodified, with a precise timestamp and both version strings. It should poll physics at 1,000 Hz, so that no frame is missed and waveforms can be measured properly. Play on the DualSense, because no public recording is known to use one.

**Must confirm before building triggers**

- [ ] `slipRatio` is negative under braking and positive under power in a road car, a front-wheel-drive car and an all-wheel-drive car.
- [ ] `slipRatio` approaches -1 on a locked wheel, in a car without ABS.
- [ ] `abs` and `tc` switch between 0 and 1 in a road car, and stay 0 in a car without them or with them turned off.
- [ ] `absInAction` and `tcInAction` are still always 0.
- [ ] The tyre `lock` flag: does it come on for a fully locked wheel, with ABS off or not fitted?
- [ ] All of these fields are filled in when playing on a gamepad.

**Must confirm before building haptics**

- [ ] The shape and frequency of all four vibration values at the full physics rate.
- [ ] Whether they change with the game's force feedback and vibration settings.
- [ ] What `kerbVibration` does on flat, raised and sausage kerbs.
- [ ] The sign and rest point of `suspensionTravel` in several cars.

**Must confirm before building the lightbar**

- [ ] `currentMaxRpm` is sensible across several cars, including an electric one.
- [ ] The shift-up and limiter flags come on in several cars, in every gear. Hold each gear to the limiter, including third.
- [ ] Whether the flags match the car's own shift lights.

**Must confirm before relying on failure handling**

- [ ] Status and physics values during a replay.
- [ ] Status and physics values on the setup page.
- [ ] Pause and resume on the current version, both offline and online.
- [ ] Returning to the menu, closing the game, and the game crashing: which values stay, and do the pages disappear?
- [ ] Alt-tabbing out of the game.
- [ ] ACE starts normally when our reader is already running and opens the pages read-only.

**Worth measuring at the same time**

- [ ] The exact physics rate, and how often `packetId` changes during a copy at 1,000 Hz.
- [ ] Damage values after a light touch and after a heavy crash.
- [ ] `sm_version`, `ac_evo_version` and the size of each mapping.

[guide]: https://steamcommunity.com/sharedfiles/filedetails/?id=3707421508
[n-05]: https://store.steampowered.com/news/app/3058630/view/1824459501606300
[n-06]: https://store.steampowered.com/news/app/3058630/view/1830163047254369
[n-062]: https://store.steampowered.com/news/app/3058630/view/1830163047268106
[n-063]: https://store.steampowered.com/news/app/3058630/view/1832065502808277
[n-0101]: https://store.steampowered.com/news/app/3058630/view/1851729137119542
[disc]: https://steamcommunity.com/app/3058630/discussions/0/807974496347651875/
[fanatec]: https://forum.fanatec.com/topic/19932-assetto-corsa-evo-does-not-start-after-updating-fanatec-app-to-1423/
[dsy]: https://github.com/dSyncro/acevo-shared-memory/blob/9d54c2fea714e407e0bd3b8f8192a733b2df900f/src/bindings/source/wrapper.hpp
[dsy-pack]: https://github.com/dSyncro/acevo-shared-memory/blob/9d54c2fea714e407e0bd3b8f8192a733b2df900f/src/bindings/source/wrapper.hpp#L86-L90
[dsy-status]: https://github.com/dSyncro/acevo-shared-memory/blob/9d54c2fea714e407e0bd3b8f8192a733b2df900f/src/bindings/source/wrapper.hpp#L8-L17
[dsy-accg]: https://github.com/dSyncro/acevo-shared-memory/blob/9d54c2fea714e407e0bd3b8f8192a733b2df900f/src/bindings/source/wrapper.hpp#L109-L110
[dsy-slip]: https://github.com/dSyncro/acevo-shared-memory/blob/9d54c2fea714e407e0bd3b8f8192a733b2df900f/src/bindings/source/wrapper.hpp#L111-L112
[dsy-tc]: https://github.com/dSyncro/acevo-shared-memory/blob/9d54c2fea714e407e0bd3b8f8192a733b2df900f/src/bindings/source/wrapper.hpp#L239-L242
[dsy-lim]: https://github.com/dSyncro/acevo-shared-memory/blob/9d54c2fea714e407e0bd3b8f8192a733b2df900f/src/bindings/source/wrapper.hpp#L564-L569
[dsy-vib]: https://github.com/dSyncro/acevo-shared-memory/blob/9d54c2fea714e407e0bd3b8f8192a733b2df900f/src/bindings/source/wrapper.hpp#L267-L274
[dsy-carids]: https://github.com/dSyncro/acevo-shared-memory/blob/9d54c2fea714e407e0bd3b8f8192a733b2df900f/src/bindings/source/wrapper.hpp#L861-L862
[sc-header]: https://github.com/SeriousOldMan/Simulator-Controller/blob/5a15418ad86e30ecceaf973473307b4d6a69bddd/Sources/Special/ACE%20SHM%20Provider/ACE%20SHM%20Provider/SharedFileOut.h#L48
[sc-create]: https://github.com/SeriousOldMan/Simulator-Controller/blob/5a15418ad86e30ecceaf973473307b4d6a69bddd/Sources/Special/ACE%20SHM%20Provider/ACE%20SHM%20Provider/ACE%20SHM%20Provider.cpp#L20
[maira-size]: https://github.com/mherbold/MarvinsAIRARefactored/blob/a0c1c7ff298012b57d2b87dc5079420505a44f9f/MarvinsAIRARefactored/GameBridges/Ac/AcEvoData.cs#L8-L32
[maira-phys]: https://github.com/mherbold/MarvinsAIRARefactored/blob/a0c1c7ff298012b57d2b87dc5079420505a44f9f/MarvinsAIRARefactored/GameBridges/AssettoCorsaEvoBridge.cs#L8-L18
[re-slip]: https://github.com/RiddleTime/Race-Element/blob/a54c041223d8ddd7f5cf1ff79573df129ab515c7/Race%20Element.Data/Games/AssettoCorsaEvo/DataMapper/LocalCarMapper.cs#L29
[re-aids]: https://github.com/RiddleTime/Race-Element/blob/a54c041223d8ddd7f5cf1ff79573df129ab515c7/Race%20Element.Data/Games/AssettoCorsaEvo/DataMapper/LocalCarMapper.cs#L38-L41
[re-haptics]: https://github.com/RiddleTime/Race-Element/blob/a54c041223d8ddd7f5cf1ff79573df129ab515c7/Race%20Element.HUD.Common/Overlays/Driving/DSX/TriggerHaptics.cs#L22-L97
[re-bool]: https://github.com/RiddleTime/Race-Element/blob/a54c041223d8ddd7f5cf1ff79573df129ab515c7/Race%20Element.Data/Games/AssettoCorsaEvo/SharedMemory/AcEvoSharedMemory.cs#L610-L639
[re-create]: https://github.com/RiddleTime/Race-Element/blob/a54c041223d8ddd7f5cf1ff79573df129ab515c7/Race%20Element.Data/Games/AssettoCorsaEvo/SharedMemory/AcEvoSharedMemory.cs#L1011-L1029
[lte-aids]: https://github.com/albertowd/live-telemetry-evo/blob/0dd9992cde4d599d8f914300957eb16955b05804/docs/SHARED_MEMORY.md?plain=1#L801-L812
[lte-accg]: https://github.com/albertowd/live-telemetry-evo/blob/0dd9992cde4d599d8f914300957eb16955b05804/docs/SHARED_MEMORY.md?plain=1#L794-L799
[lte-vib]: https://github.com/albertowd/live-telemetry-evo/blob/0dd9992cde4d599d8f914300957eb16955b05804/docs/SHARED_MEMORY.md?plain=1#L242-L245
[lte-steer]: https://github.com/albertowd/live-telemetry-evo/blob/0dd9992cde4d599d8f914300957eb16955b05804/docs/SHARED_MEMORY.md?plain=1#L111-L113
[lte-damage]: https://github.com/albertowd/live-telemetry-evo/blob/0dd9992cde4d599d8f914300957eb16955b05804/docs/SHARED_MEMORY.md?plain=1#L844-L846
[lte-susp]: https://github.com/albertowd/live-telemetry-evo/blob/0dd9992cde4d599d8f914300957eb16955b05804/docs/SHARED_MEMORY.md?plain=1#L174
[hk-aids]: https://github.com/hammerkid/ac-evo-pedal-telemetry/blob/0f92f564d04f633f6478d2f574e71abaa88e0e3a/src/telemetry.rs#L93-L95
[riq-rec]: https://github.com/SpeedHQ/RaceIQ/tree/cfbc95ec902dfa6cc5493f926c2b1cd1a0f34b0c/packages/test-fixtures/artifacts/sessions
[riq-pdf]: https://github.com/SpeedHQ/RaceIQ/blob/cfbc95ec902dfa6cc5493f926c2b1cd1a0f34b0c/docs/reference/external/ac-evo/ac-evo-shared-memory-v1.pdf
[riq-size]: https://github.com/SpeedHQ/RaceIQ/blob/cfbc95ec902dfa6cc5493f926c2b1cd1a0f34b0c/packages/capture-formats/src/ac-evo/structs.ts#L281-L284
[riq-rate]: https://github.com/SpeedHQ/RaceIQ/blob/cfbc95ec902dfa6cc5493f926c2b1cd1a0f34b0c/docs/research/telemetry-fidelity.md?plain=1#L58-L64
[riq-timer]: https://github.com/SpeedHQ/RaceIQ/blob/cfbc95ec902dfa6cc5493f926c2b1cd1a0f34b0c/docs/research/telemetry-fidelity.md?plain=1#L35-L50
[irms-size]: https://github.com/IRMSCRC/irms-emu-pro/blob/f338429daaa3f0c5533a3ef97a386c7cb93d2252/docs/CONNECTEUR_EVO.md?plain=1#L11-L13
[irms-comp]: https://github.com/IRMSCRC/irms-emu-pro/blob/f338429daaa3f0c5533a3ef97a386c7cb93d2252/docs/CONNECTEUR_EVO.md?plain=1#L46-L54
[irms-read]: https://github.com/IRMSCRC/irms-emu-pro/blob/f338429daaa3f0c5533a3ef97a386c7cb93d2252/docs/CONNECTEUR_EVO.md?plain=1#L19-L22
[irms-check]: https://github.com/IRMSCRC/irms-emu-pro/blob/f338429daaa3f0c5533a3ef97a386c7cb93d2252/docs/CONNECTEUR_EVO.md?plain=1#L57-L68
[irms-fix]: https://github.com/IRMSCRC/irms-emu-pro/blob/f338429daaa3f0c5533a3ef97a386c7cb93d2252/tests/fixtures/evo_0_6_2_graphics.hex
[ht-size]: https://github.com/itsloopyo/assetto-corsa-evo-headtracking/blob/5563d82fca21b0b073d2876fc428f761f9f15c0b/src/sim_state.cpp#L14-L17
[os-rate]: https://github.com/baddo-baddo/OpenShaker/blob/f50db55c93bc572ad8f9a1056d623fa73440d1a2/docs/DEVELOPMENT.md?plain=1#L148-L154
[os-clamp]: https://github.com/baddo-baddo/OpenShaker/blob/f50db55c93bc572ad8f9a1056d623fa73440d1a2/openshaker/sources/ace.py#L136
[setupman]: https://github.com/LaurensVR3/SetupMan/blob/756db18cb69aba16a5277b6ddc2f7cb6001e5bc0/SetupMan%20Spec.md?plain=1#L357
[pad-g]: https://github.com/mkulacki/AC-EVO-Paddock/blob/a2b679502847ef452afd131b063c2e3c2741a67d/docs/FEATURE_INVENTORY.md?plain=1#L121
[abi]: https://github.com/godspeed-you/simracing-telemetry-/blob/6099c6fa509aa72e90c29302603b5a1bcc576528/docs/ACEVO-ABI.md
