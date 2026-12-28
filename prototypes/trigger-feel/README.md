# Prototype: what the triggers should feel like

**Throwaway code.** It answers [issue #9](https://github.com/benhigham/ace-dualsense-feedback/issues/9): what should the brake and throttle triggers feel like? It was extended for [issue #15](https://github.com/benhigham/ace-dualsense-feedback/issues/15): what trigger events feel like without the unofficial force mode `0x01`, and whether the controller reports that mode. And for [issue #18](https://github.com/benhigham/ace-dualsense-feedback/issues/18): what the rev limiter feels like on the throttle trigger. And for [issue #101](https://github.com/benhigham/ace-dualsense-feedback/issues/101): how to make the trigger effects subtler. Only [`src/feel.rs`](src/feel.rs), the feel model, is meant to outlive it.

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

## Issue #101: how should the trigger effects feel as the levels change?

Session 1, on subtler effects, is done: see [the findings](FINDINGS.md#issue-101-subtler-trigger-effects). The program now opens on session 2, which has two blind trials. The page hides the values, and the letters are shuffled the first time the program runs. `trigger-feel-trial-2.json` keeps the order.

| Trial | Versions | What it asks |
| --- | --- | --- |
| **1. Light resistance** | Light A to E | Do the effects need to change when the resistance is lighter? |
| **2. Near full press** | Top A to D | Does letting go further near full press keep ABS and wheel lock clear? |

**On the bench:**

1. Close the app, DSX and Race Element. Start `trigger-feel.exe` and leave it on **Bench: no game**.
2. In **1. Light resistance**, choose **ABS**. Hold the brake at about 60%, then press it fully, as firmly as in a race. Choose how each felt.
3. Press **mute** for the next version. A voice says its name. Go round again to compare close ones.
4. Do the same for **TC**, **Wheel lock** and **Wheelspin**. If it gets long, only try the best three from ABS. The **Limiter** starts at 90%, so only judge it fully pressed.
5. Note which version suits Light resistance best, and which is best if you want it subtle.
6. In **2. Near full press**, judge **ABS** and **Wheel lock** at about 90% and fully pressed. Note any that feel crunchy, or that you'd want as a Strong setting.

**In ACE,** before revealing anything:

7. Set both of ACE's vibration sliders to 0. Choose **Live ACE**, and tick only your best two or three of one trial under **Mute cycles**.
8. Drive a car with ABS and TC, and change version with mute. Then do the other trial's.

**Then** choose **Copy both trials' results** and paste them into issue #101. They say what each letter was.

## Issue #15: without the force mode

### Readback (source **Probe: raw modes**)

The page's **What the controller reports** card always shows input bytes 48 (effect) and 42/43 (status and zone), a log of every change, and how far each trigger moved in the last half second (**wobble**).

1. **Run the readback sequence** hands off. It sends 17 modes to both triggers, 2.5 s each, and names each one aloud. **Copy the sequence results.**
2. Run it again holding both triggers lightly, about a third of the way down. Say aloud or note, per step, whether you feel weight, nothing, or vibration, and whether the previous step's weight stays. **Copy** again.
3. The questions: does `0x01` read as effect 0 or 1? After held weight, does unknown mode `0x07` leave effect 1 (ignored) or drop to 0? Does the status nibble change under load during `0x01`? Does "force mode pulsing" show wobble that the other steps don't?

The probe never sends `0xFC`-`0xFE`, which corrupt the trigger state.

### Fallback feel (source **Bench**)

Five presets make events with official modes only. Each keeps the chosen preset's curves, rates and fades; only the beat changes. Mute cycles them with **Held weight, pulsed events** as the reference (tick others under **Mute cycles**).

| Preset | How each beat is made |
| --- | --- |
| Fallback: vibration | The trigger switches to vibration (`0x26`) at the event's rate for as long as it lasts |
| Fallback: gaps of off | The held curve, switched Off (`0x05`) for 15 ms at the end of each beat |
| Fallback: vibration bursts | The held curve, replaced by a 20 ms burst of 60 Hz vibration in each beat |
| Fallback: power pulses | The held curve, with the trigger strength reduction (byte 37) raised to 8 of 10 for half of each beat. One field for both triggers |
| Fallback: ABS in the grips | ABS buzzes the grips at 16 Hz and the brake keeps its weight; the others as "vibration" |

1. **ABS first.** Tick ABS only. Cycle with mute. Which keeps weight under the finger? Which feels closest to the reference pulse?
2. Tune the winners: **Gap in each beat**, **Burst vibration**, **Reduction between catches**.
3. **Lock, TC and wheelspin.** The same comparison, one at a time.
4. **Live ACE** for whichever survive the bench.

## Issue #18: the rev limiter

The limiter is a fifth event on the throttle trigger, with TC and wheelspin. It is felt from rpm against the car's redline (`currentMaxRpm`), only while the throttle is pressed, and never in an electric car. To compare them, tick only the limiter presets under **Mute cycles**. Each is **Held weight, pulsed events** with only the limiter changed.

**What ACE does at the limiter** (from the 0.10.1 recordings): rpm bounces just under the redline, from about 100 below to 40 above, at a rate that depends on the car: about 16 Hz in the i30 N, about 35 Hz in the AMG GT2. ACE's own limiter flag comes on 300 below the redline, well before the engine cuts.

| Preset | The limiter feels like |
| --- | --- |
| Limiter: pulse 28 Hz | Gamepad Assist's: pulses of weight at 28 Hz, catching at 0.78. Felt from 180 rpm below the redline, full from 35 below |
| Limiter: slow pulse 10 Hz | A slower, heavier pulse, in case 28 Hz is too close to TC (25 Hz) and wheelspin (20 Hz) |
| Limiter: follows the engine cut | The weight catches each time the engine cuts (rpm within 30 of the redline), so the rate is the car's own |
| Limiter: bursts on the engine cut | Added after the first bench run. Official modes only: the held weight stays, and a 60 Hz vibration burst plays each time the engine cuts, for at least 15 ms |
| Limiter fallback: vibration | Without the force mode: vibration, as for lock and wheelspin |
| Limiter fallback: bursts | Without the force mode: vibration bursts over the held weight, as for ABS and TC |

**Bench:** past **throttle travel** (90%), the engine climbs into the limiter at the set rpm a second and bounces off it at the set rate. Below that point, rpm follows the throttle and stays well under the redline.

1. **Shape.** TC and wheelspin off. Press the throttle fully and hold. Cycle the three force-mode presets with mute. Which says "you're on the limiter, shift"? Is it pleasant to hold for a second or two? Try the bounce at 16 and at 35 Hz with **follows the engine cut**.
2. **Fading in.** Lower **Climbs at** to 1,000 (a high gear) and raise it to 6,000 (first gear). Does the limiter arrive at the right moment, or too early or late? Tune **Limiter felt from** and **full at**.
3. **Telling it apart.** Tick TC, then wheelspin, at a lower travel than the limiter. Can you tell the limiter from them? Compare both settings of **Two events on one trigger**: the stronger one wins, or traction first.
4. **Without the force mode.** Cycle to the two fallbacks. Which feels closer to the pulse?
5. **Live ACE.** Set both ACE vibration sliders to 0. Drive a petrol car into the limiter in several gears, and once with TC off in first gear for wheelspin on the limiter. **Rpm**, **Below redline** and **Engine cutting** in the telemetry card show what the app sees.
