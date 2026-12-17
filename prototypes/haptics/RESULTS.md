# Raw results

What the maintainer sent back, as sent, for [FINDINGS.md](FINDINGS.md). Three sessions on the Windows PC, December 2026.

## Session 1: every mode, bench A/B, live ACE

Latency runs alternate haptics and rumble ("after rumble"). Live ACE was driven in shared mode. Peak motion wasn't measured yet.

### Latency

```
Device: Speakers (DualSense Wireless Controller); mix 4 channels, 48000 Hz, 32-bit float, mask 0x33; default output: Headphones (FiiO K11)
Mode | grips | median | 10-90% | min-max | missed | queued ahead
shared, period 10.0 ms, after rumble | Haptics | 89 | 87-91 | 86-91 | 0/20 | 12
  all: 91, 89, 89, 91, 91, 89, 86, 89, 90, 87, 91, 91, 89, 90, 91, 89, 87, 87, 89, 89
rumble (HID report) | Rumble | 72 | 68-80 | 68-88 | 0/20 | –
  all: 72, 84, 76, 80, 72, 68, 76, 68, 72, 76, 72, 72, 68, 68, 88, 68, 80, 68, 76, 80
low-latency shared, period 10.0 ms, after rumble | Haptics | 88 | 87-90 | 87-90 | 0/20 | 12
  all: 90, 90, 90, 88, 88, 90, 88, 90, 88, 87, 87, 87, 88, 90, 90, 88, 87, 90, 88, 88
rumble (HID report) | Rumble | 72 | 72-80 | 68-84 | 0/20 | –
  all: 76, 72, 80, 72, 72, 68, 72, 72, 72, 80, 80, 72, 72, 80, 72, 80, 84, 76, 72, 72
exclusive, events, period 3.0 ms, after rumble | Haptics | 34 | 34-35 | 32-36 | 0/20 | 3
  all: 34, 35, 35, 35, 36, 35, 35, 34, 34, 32, 35, 34, 36, 34, 34, 34, 34, 32, 34, 34
rumble (HID report) | Rumble | 52 | 44-56 | 40-68 | 0/20 | –
  all: 56, 52, 48, 44, 48, 68, 44, 52, 56, 56, 40, 48, 52, 52, 44, 52, 48, 48, 52, 52
exclusive, polling, period 3.0 ms, after rumble | Haptics | 59 | 59-60 | 58-60 | 0/20 | 5
  all: 58, 59, 59, 60, 59, 59, 59, 59, 59, 59, 59, 59, 59, 59, 59, 59, 60, 59, 60, 60
rumble (HID report) | Rumble | 76 | 72-80 | 68-88 | 0/20 | –
  all: 80, 84, 68, 72, 68, 80, 72, 80, 72, 72, 76, 88, 80, 72, 76, 76, 72, 80, 72, 80
```

### Bench

- Very slight delay between clicking and experiencing effects, probably not a cause for concern

```
kerb on the left: haptics 1, rumble 0, same 0
kerb on the right: haptics 1, rumble 0, same 0
road texture: haptics 1, rumble 0, same 0
slide: haptics 1, rumble 0, same 0
upshift: haptics 1, rumble 0, same 0
collision: haptics 0, rumble 1, same 0
lap: haptics 1, rumble 0, same 0
```

### Live ACE

- Triggers held throughout the session, didn't notice any glitches or dropouts.
- Haptics for collision is very subtle and too short. Depending on the level of impact I'd expect more through the controller.
- Haptics overall provides more detail and texture, especially for the extended effects like road, kerb, slide, and rubbing collisions. It feels pretty nice on the upshifts too, we could perhaps make it a more satisfying "clunk" feeling.
- Rumble works well for head-on collisions, seems to produce a longer, deeper vibration. Haptics works well for extended collisions like driving against a wall, but in my head-on collision testing it doesn't have enough impact.
- Current rumble settings for upshift aren't snappy enough, the vibration extends too long. I didn't want to change it because it might affect the haptics configuration.
- Turned down the rumble level on road texture to 0.05, the original setting felt like a constant vibration through the hands. 0.05 seems more balanced with the other effects.

```
Changed by themselves 0
Other programs' writes 31 (reclaimed 31)
```

```
{
  "source": "Live",
  "output": "Haptics",
  "audio_mode": "Shared",
  "poll_periods": 2,
  "tuning": {
    "master": 0.8,
    "source": "Ours",
    "kerb": {
      "haptics": 0.8,
      "rumble": 0.8,
      "hz": 80,
      "ms": 0
    },
    "kerb_spacing_m": 1,
    "road": {
      "haptics": 0.25,
      "rumble": 0.05,
      "hz": 90,
      "ms": 0
    },
    "slide": {
      "haptics": 0.5,
      "rumble": 0.45,
      "hz": 180,
      "ms": 0
    },
    "slide_judder_hz": 19,
    "shift": {
      "haptics": 0.9,
      "rumble": 0.8,
      "hz": 45,
      "ms": 70
    },
    "hit": {
      "haptics": 1,
      "rumble": 1,
      "hz": 35,
      "ms": 350
    },
    "ace_gain": [
      1.2,
      0.6,
      0.4,
      0
    ],
    "burst": {
      "haptics": 1,
      "rumble": 1,
      "hz": 60,
      "ms": 150
    }
  },
  "bench_speed": 120,
  "triggers": true,
  "reclaim": true,
  "test": {
    "kind": "Alternate",
    "trials": 20,
    "accel_counts": 60,
    "gyro_counts": 60,
    "noise_times": 4
  }
}
```

## Session 2: shared with enhancements off and on, against exclusive

Haptics only. Runs 1 to 3 used a 60 Hz burst and runs 4 to 6 a 45 Hz burst; the "Burst: 45 Hz" line showed the setting when the results were copied, not per run (fixed afterwards). Runs 1 and 4 had Windows' audio enhancements off, runs 2 and 5 on.

```
Device: Speakers (DualSense Wireless Controller); mix 4 channels, 48000 Hz, 32-bit float, mask 0x33; default output: Headphones (FiiO K11)
Burst: 45 Hz, 150 ms, level 1 haptics / 1 rumble, master 0.8
Mode | grips | median | 10-90% | min-max | missed | queued ahead | peak motion accel/gyro
shared, period 10.0 ms | Haptics | 91 | 89-91 | 89-91 | 0/10 | 12 | 12201/134
  all: 91, 89, 91, 91, 89, 91, 91, 89, 89, 89
shared, period 10.0 ms | Haptics | 62 | 60-62 | 60-62 | 0/10 | 12 | 12221/136
  all: 60, 62, 60, 61, 60, 62, 62, 62, 62, 60
exclusive, events, period 3.0 ms | Haptics | 59 | 58-60 | 58-60 | 0/10 | 3 | 12540/139
  all: 59, 59, 59, 58, 59, 60, 58, 58, 58, 60
shared, period 10.0 ms | Haptics | 91 | 91-91 | 89-91 | 0/10 | 12 | 5536/138
  all: 91, 91, 91, 91, 89, 91, 91, 91, 91, 91
shared, period 10.0 ms | Haptics | 62 | 62-64 | 62-64 | 0/10 | 12 | 5442/141
  all: 62, 62, 62, 62, 62, 62, 64, 62, 64, 64
exclusive, events, period 3.0 ms | Haptics | 59 | 58-60 | 58-60 | 0/10 | 3 | 5523/153
  all: 59, 60, 59, 59, 60, 58, 60, 58, 58, 60
```

## Session 3: fresh streams

Each run reopened the stream (mode switched away and back). Windows' audio enhancements were off throughout; the "enhancements on" label is the prototype misreading them (see FINDINGS.md).

```
Device: Speakers (DualSense Wireless Controller); mix 4 channels, 48000 Hz, 32-bit float, mask 0x33; default output: Headphones (FiiO K11)
Mode | grips | median | 10-90% | min-max | missed | queued ahead | peak motion accel/gyro
shared, period 10.0 ms, enhancements on, burst 60 Hz | Haptics | 90 | 90-92 | 90-92 | 0/10 | 12 | 12608/131
  all: 90, 90, 90, 90, 92, 92, 90, 92, 92, 90
shared, period 10.0 ms, enhancements on, burst 60 Hz | Haptics | 90 | 88-90 | 88-92 | 0/10 | 12 | 12533/143
  all: 88, 88, 88, 90, 88, 88, 90, 90, 90, 92
shared, period 10.0 ms, enhancements on, burst 60 Hz | Haptics | 88 | 88-90 | 88-92 | 0/10 | 12 | 12428/152
  all: 88, 90, 88, 89, 92, 88, 88, 88, 88, 90
shared, period 10.0 ms, enhancements on, burst 60 Hz | Haptics | 90 | 88-92 | 87-92 | 0/10 | 12 | 12422/163
  all: 90, 88, 88, 90, 87, 92, 92, 90, 90, 88
exclusive, events, period 3.0 ms, burst 60 Hz | Haptics | 59 | 58-60 | 58-60 | 0/10 | 3 | 12594/169
  all: 60, 59, 58, 60, 58, 59, 58, 60, 59, 58
exclusive, events, period 3.0 ms, burst 60 Hz | Haptics | 60 | 59-60 | 58-60 | 0/10 | 3 | 12572/178
  all: 60, 60, 60, 59, 60, 59, 60, 60, 58, 59
exclusive, events, period 3.0 ms, burst 60 Hz | Haptics | 60 | 59-62 | 58-62 | 0/10 | 3 | 12480/177
  all: 62, 59, 59, 59, 58, 60, 60, 62, 59, 62
exclusive, events, period 3.0 ms, burst 60 Hz | Haptics | 59 | 58-60 | 58-60 | 0/10 | 3 | 12434/176
  all: 58, 60, 59, 58, 60, 60, 60, 58, 59, 59
exclusive, events, period 3.0 ms, burst 60 Hz, after rumble | Haptics | 59 | 58-60 | 58-60 | 0/10 | 3 | 12576/182
  all: 59, 60, 60, 58, 60, 59, 58, 58, 59, 59
rumble (HID report) | Rumble | 76 | 68-80 | 68-80 | 0/10 | – | 3102/123
  all: 76, 68, 72, 80, 76, 80, 72, 68, 80, 72
```
