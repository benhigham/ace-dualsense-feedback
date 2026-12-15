# Prototype: what the triggers should feel like

**Throwaway code.** It answers [issue #9](https://github.com/benhigham/ace-dualsense-feedback/issues/9): what should the brake and throttle triggers feel like? Only [`src/feel.rs`](src/feel.rs), the feel model, is meant to outlive it.

## Build

```sh
cargo xwin build --release --target x86_64-pc-windows-msvc
```

Copy `target/x86_64-pc-windows-msvc/release/trigger-feel.exe` to the Windows PC. It needs nothing else. `cargo run -- --sim` runs it on Linux with a fake controller that presses both triggers up and down, so the page can be checked without hardware.

## Run

1. Close DSX and Race Element. Connect the DualSense by USB.
2. Start `trigger-feel.exe`. A page opens at http://127.0.0.1:8737. Every change on it applies at once.
3. Close the window to quit. The triggers are released, and a hidden watchdog releases them if the program crashes.

The page shows what each trigger is doing: the force in each of its ten zones, which event owns it, and the bytes sent. **Controller says** comes from the controller itself, so it confirms that an effect took. **Other programs' writes** should stay at 0.

**Presets:** four are built in, one per approach the ticket compares. Change anything, then **Save as**. The controller's **mute button** loads the next preset and a voice says its name, so presets can be compared mid-drive. Presets are kept in `trigger-feel-presets.json`, next to where the program was started.

| Preset | Weight | ABS | Lock | TC and wheelspin |
| --- | --- | --- | --- | --- |
| Held weight, pulsed events | Curve held in the controller | Weight pulsed at 16 Hz | Weight falls away | Weight pulsed at 25 and 20 Hz |
| Like the ACC app | Its curves, held | Vibration at 15 Hz, stronger deeper in the travel | Vibration at 8 Hz | Vibration at 40 and 7 Hz |
| Like Gamepad Assist | Force the app updates as the trigger moves, in 255 steps | Weight pulsed at 16 Hz | Same as ABS | Weight pulsed at 20 Hz |
| Weight with grip buzz | Held | Grips buzz; the trigger keeps its weight | Weight falls away | TC in the grips, wheelspin pulsed |

## Test plan

Start on **Bench: no game**. Pressing a trigger past a set point makes the event happen, with slip moving as it would in a car. Then confirm on **Live ACE**.

1. **Weight in normal driving.** Untick every bench event. Compare **How weight is made**: a held curve, the app's force in 8 steps, and in 255 steps. Do the steps or the delay show? Does the unofficial 255-step mode work on this firmware (**Controller says** should read "weight")? Tune both curves until the brake feels right and the throttle is clearly lighter.
2. **ABS.** Tick ABS only. Press mute to cycle the four presets. Which keeps weight under your finger? Does the 16 Hz pulse feel clean, or rough? Try 12 to 28 Hz, and different **Force at each catch** and **Weight let go**.
3. **Can resistance and vibration coexist?** Set ABS to **Vibration along the travel** with **Strength at full press** at 1. Do the deep zones still push back, or does the trigger go slack?
4. **Wheel lock.** Untick ABS and tick lock. Compare **Weight falls away** with a slow pulse (8 Hz) and with vibration.
5. **TC and wheelspin.** Tick both. Compare their styles, and try both settings of **Two events on one trigger**.
6. **Starting and stopping.** Press slowly through each bench point and back. Does each event grow and fade, or snap? Tune **Fade in** and **Fade out**. TC's **Keep going at least** bridges short gaps.
7. **Live ACE.** Set both ACE vibration sliders to 0. Drive the AMG GT2 with ABS on, then off, then TC off. Cycle presets with mute. Feedback stops when ACE pauses, enters a replay, or stops sending.

For the answer, note what you chose for each question and **Copy these settings** for the winning preset.

## Defaults and where they came from

Starting values are from the [existing-apps research](https://github.com/benhigham/ace-dualsense-feedback/blob/research/existing-feedback-apps/docs/research/existing-feedback-apps.md). Lock is felt from a braking slip of 0.3 and is full at 0.8. Wheelspin is felt from 0.2 and is full at 0.6. Those thresholds sit above what ABS (-0.10 to -0.13) and TC (0.08 to 0.16) hold, per the [recording findings](https://github.com/benhigham/ace-dualsense-feedback/blob/prototype/telemetry-recorder/recorder/FINDINGS.md#slip-abs-and-tc). Slip effects fade out between 10 and 20 km/h.
