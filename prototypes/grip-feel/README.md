# Prototype: how the grips feel

**Throwaway code.** It answers [issue #17](https://github.com/benhigham/ace-dualsense-feedback/issues/17): what should each grip haptic effect feel like, and how do they combine? Only [`src/synth.rs`](src/synth.rs) (the grip effects) and [`src/tele.rs`](src/tele.rs) (ACE telemetry to those effects) are meant to outlive it. Built on the [grip layers prototype](https://github.com/benhigham/ace-dualsense-feedback/tree/prototype/grip-layers/prototypes/grip-layers).

## Build

```sh
cargo xwin build --release --target x86_64-pc-windows-msvc
```

Copy `target/x86_64-pc-windows-msvc/release/grip-feel.exe` to the Windows PC. It needs nothing else. `cargo run --release -- --sim` runs the page on Linux with a fake controller.

## Run

1. Close DSX and Race Element. Connect the DualSense by USB.
2. Start `grip-feel.exe`. A page opens at http://127.0.0.1:8739. Every change on it applies at once.
3. Work down the left side with haptics, then the real drives, then switch to rumble and repeat. Then drive ACE.
4. Press **Copy settings, votes and log** at the end.

## What's in it

| Effect | Versions |
| --- | --- |
| Gear shifts | *Thump* (issue #10's); *clunk* (a click, then a heavy body); *double clunk* |
| Collisions | *Knock* (issue #10's); *slam* (stronger, longer and rougher with the impact); *slam and motors* (rumble takes over for heavy hits) |
| Grass | *Faint kerb* (what it was before); *bumps*; *churn* |
| Kerbs, road | Ours, ACE's waveform, or both |
| Mixing | *Cut off* (what doesn't fit); *limit*; *give way* (hits and shifts push the rest down, then limit) |

Rumble has one version of each effect, with its own lengths.

## What's new in reading the telemetry

- **The surface:** `kerbVibration` is a sawtooth whose height and length depend only on what's under the tyres: 0.10 every 0.6 m on grass, 0.10 every 0.5 m on painted edges or run-off, 0.30 every 0.8 or 2 m on kerbs, and 0.50 every 3 m on one surface at the Nordschleife. The names are our reading of where each turns up.
- **Impacts:** a jump in horizontal g starts a hit, and the change in `localVelocity` over 40 ms says how hard it was. Peak g lasts a frame or two, so an app that looks every 4 ms can miss it.
- **Recorded drives:** six 22-second stretches of [real recordings](https://github.com/benhigham/ace-dualsense-feedback/releases/tag/recordings-ace-0.10.1), cut out by [`tools/stretches.py`](tools/stretches.py) into `src/rec/`.
