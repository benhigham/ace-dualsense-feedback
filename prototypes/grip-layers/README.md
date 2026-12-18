# Prototype: engine layer, and separate front and rear slides

**Throwaway code.** It answers [issue #19](https://github.com/benhigham/ace-dualsense-feedback/issues/19): are an engine layer and separate front and rear slides worth having on the grips in v1, and if so, roughly what do they feel like? Only [`src/synth.rs`](src/synth.rs) (the grip effects) and [`src/tele.rs`](src/tele.rs) (ACE telemetry to those effects) are meant to outlive it. Built on the [haptics prototype](https://github.com/benhigham/ace-dualsense-feedback/tree/prototype/haptics/prototypes/haptics).

## Build

```sh
cargo xwin build --release --target x86_64-pc-windows-msvc
```

Copy `target/x86_64-pc-windows-msvc/release/grip-layers.exe` to the Windows PC. It needs nothing else. `cargo run -- --sim` runs the page on Linux with a fake controller.

## Run

1. Close DSX and Race Element. Connect the DualSense by USB.
2. Start `grip-layers.exe`. A page opens at http://127.0.0.1:8738. Every change on it applies at once.
3. Work down the page: the front-or-rear test, the recorded drives, then ACE.
4. Press **Copy settings and results** at the end.

## What's in it

- **Engine:** off; *hum* (a smooth tone in step with the revs); *growl* (the same with a throb and some grit); or *build* (silent until 75% of the redline, then growing). It gives way to kerbs, slides, shifts and hits. Electric cars get none.
- **Slides:** *single* (the haptics prototype's effect, from the size of ACE's slip waveform); *front and rear* (a thin, fast buzz for the front; slow, heavy lurches for the rear; from each axle's slip angle); or *both* at once.
- **The grip limit** is learned while driving, because it differs by car and ACE doesn't publish it. Front and rear slides are measured as shares of it.
- **Recorded drives:** five 22-second stretches of [real recordings](https://github.com/benhigham/ace-dualsense-feedback/releases/tag/recordings-ace-0.10.1), in `src/rec/`, so the effects can be felt without ACE.
