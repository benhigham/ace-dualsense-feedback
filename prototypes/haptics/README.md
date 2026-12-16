# Prototype: full haptics or rumble?

**Throwaway code.** It answers [issue #10](https://github.com/benhigham/ace-dualsense-feedback/issues/10): are full haptics worth building for v1, or is rumble enough? Only [`src/synth.rs`](src/synth.rs) (the grip effects, played either way) and [`src/tele.rs`](src/tele.rs) (ACE telemetry to those effects) are meant to outlive it. [`src/feel.rs`](src/feel.rs) is the trigger feel chosen in issue #9, copied so the triggers behave as they will in the app.

## Build

```sh
cargo xwin build --release --target x86_64-pc-windows-msvc
```

Copy `target/x86_64-pc-windows-msvc/release/haptics.exe` to the Windows PC. It needs nothing else. `cargo run -- --sim` runs it on Linux with a fake controller and sound device: haptics "arrive" 80 ms after they're written and rumble 20 ms after its report, so the page and the latency test can be checked without hardware.

## Run

1. Close DSX and Race Element. Connect the DualSense by USB.
2. Start `haptics.exe`. A page opens at http://127.0.0.1:8738. Every change on it applies at once.
3. Close the window to quit. The triggers are released, and a hidden watchdog releases them if the program crashes.

The header warns in red when something's wrong: the controller's sound device isn't four channels, the controller has become Windows' default output, a trigger effect changed without us asking, or another program wrote to the controller.

## Test plan

### 1. Latency (controller flat on a table, hands off)

Each trial waits for the controller to be still, sends a burst, and times from the moment the burst leaves this program (audio handed to Windows, or the rumble report written) until the controller's own accelerometer or gyro moves. **Haptics and rumble in turns** also tests switching between them: every haptics trial follows a rumble one.

1. **Sound device mode: Shared.** Run 20 trials. Watch the **Last trial** graph: the line should sit near 0, then jump well past the red threshold. If it never crosses, raise **Burst level** or lower the thresholds; if it crosses before the burst (blue mark), raise them.
2. Repeat for **Low-latency shared**, **Exclusive, event driven** and **Exclusive, polling** (try 1, 2 and 4 periods queued). Note any mode that fails to open, and whether the burst sounds or feels chopped in any of them: ds5-native found exclusive mode faster but "chopped, stretched" on firmware 06.30, and the `wasapi` crate warns that event-driven exclusive mode stutters on Windows' own USB audio driver.
3. **Copy results.** The rumble row is the baseline: the same measurement chain, without audio.

ds5-native's yardstick: 30 ms or less is the goal, under 60 ms is real progress. Its USB measurement was 92 to 96 ms.

### 2. Bench (hold the controller)

1. **Play** each event with **Grips: Haptics**, then **Rumble**. Tune each effect's levels in **Tuning** until both are at their best: the comparison is only fair if each is at its best.
2. **Blind A/B** each event at least three times. Vote before looking at the answer.
3. **Is the delay felt?** The shift and collision thumps are the ones most likely to feel late. Note whether either feels disconnected from pressing the button (it can't be compared to anything on the bench; the live test is the real one).
4. **Stereo:** in Windows sound settings, set the controller to Stereo, restart the prototype, and note what the header and **Sound device** say in each mode. Set it back to Quadraphonic.

### 3. Live ACE

1. Set both ACE vibration sliders (**Vibrations**, **Rumble Effects**) to 0. Source **Live ACE**.
2. Drive the AMG GT2 over kerbs, through slides, shifting, and into a wall. Press **mute** to cycle haptics, rumble and off; a voice says which.
3. Try both **Kerb, road and slide from** settings: our effects, and ACE's waveforms as they are.
4. Watch the header: **Changed by themselves** (do the triggers hold while haptics stream?), **Other programs' writes** (does Steam write when ACE starts, and does haptics come back after **reclaimed**?).
5. Note whether ACE's controls or the PC's normal sound misbehave at any point.

The answer is haptics, rumble, or haptics for continuous textures only, with the reasons.
