# What existing feedback apps do, and what to carry over

Research for [#4](https://github.com/benhigham/ace-dualsense-feedback/issues/4), read on 13 December 2026. Source links are pinned to the commit that was read.

## The short answer

1. **Give both triggers weight all the time, and treat events as changes to that weight.** This is the main difference between DualSense Gamepad Assist and Race Element. Gamepad Assist always applies a force that follows pedal position, then pulses that force for an event. Race Element sends "no effect" until slip passes a threshold.
2. **Race Element feels weightless because its resting state is no resistance.** It feels on/off because vibration arrives at a fixed, near-maximum amplitude, with no fade and no hysteresis.
3. **The positive-slip lead is probably not the cause in ACE.** Race Element does only react to positive values, but for ACE it fills its "slip ratio" from a different field, `WheelSlip`, which is probably unsigned. Only a recording ([#7](https://github.com/benhigham/ace-dualsense-feedback/issues/7)) can settle that.
4. **Borrow the shaping ideas from the two Adudumax projects:** fast attack and slower release, events that grow from zero, a short minimum hold for traction control, one owner per trigger at a time, and everything off when telemetry goes stale.
5. **Neither Adudumax project is a model for haptics.** The ACC app only sets two rumble strengths. Gamepad Assist's main grip feel comes from haptics built into its host mod, which an external app can't use. Only HorizonHaptics generates its own waveforms.
6. **Gran Turismo 7's documented signature is ABS on L2,** plus resistance that is cancelled when the wheels lock. Polyphony and Sony have published no forces, curves or frequencies that I could find.

The [candidate v1 effect list](#candidate-v1-effect-list) is at the end.

### How sure this is

- **Confirmed** means it was read directly in the linked source.
- **Inferred** marks my reasoning from the source. Nothing was built, run or felt on a controller.
- **Player report** marks forum posts and guides, which are opinions about feel.
- Comments in a project's source, such as field descriptions, show what its author believes. They don't prove that ACE fills the field.

### Projects and licences

| Project | Made for | Commit read | Licence |
| --- | --- | --- | --- |
| [ACC DualSense Feedback](https://github.com/Adudumax/ACC-DualSense-Feedback) | Assetto Corsa Competizione | `0c84c19` | [MIT](https://github.com/Adudumax/ACC-DualSense-Feedback/blob/0c84c1901842fa1b864a3445226ddd64f991ffad/LICENSE) |
| [DualSense Gamepad Assist](https://github.com/Adudumax/DualSense-Gamepad-Assist) | The 2014 Assetto Corsa, inside Custom Shaders Patch (CSP) | `0c5690d` | None for the repo as a whole. It includes the [MIT licence of the project it builds on](https://github.com/Adudumax/DualSense-Gamepad-Assist/blob/0c5690d2e33f8e3dc69135b19a90fee07fbeab24/licenses/UPSTREAM-MIT-LICENSE.txt) |
| [Race Element](https://github.com/RiddleTime/Race-Element) | Many sims, including ACE, through DSX | `a54c041` | [GPL-3.0](https://github.com/RiddleTime/Race-Element/blob/a54c041223d8ddd7f5cf1ff79573df129ab515c7/LICENSE.txt) |
| [HorizonHaptics](https://github.com/haritha99ch/HorizonHaptics) | Forza Horizon 6 | `b88cf1b` | [MIT](https://github.com/haritha99ch/HorizonHaptics/blob/b88cf1b8198fbdd4974f3d4b3f5dc6690ec42ccb/LICENSE), except [one Bluetooth file under MPL-2.0](https://github.com/haritha99ch/HorizonHaptics/blob/b88cf1b8198fbdd4974f3d4b3f5dc6690ec42ccb/dualsense/bt_haptics.py#L1-L8) |
| [RacingDSX](https://github.com/cosmii02/RacingDSX) | Forza and DiRT, through DSX | `ac82dd6` | [GPL-3.0](https://github.com/cosmii02/RacingDSX/blob/ac82dd650fdceebdb53088a91add9dbba5f3a1ac/LICENSE) |

This repo is MIT, so this document describes behaviour and numbers only. Don't copy code from Race Element, RacingDSX or Gamepad Assist.

## Background: what a trigger can do

The DualSense runs one effect per trigger at a time. The projects use these modes:

| Mode | What it does | Used by |
| --- | --- | --- |
| `0x01` | One resistance level from a start point | Gamepad Assist (through CSP, inferred), HorizonHaptics |
| `0x21` | Resistance with a separate strength in each of ten zones | ACC app, HorizonHaptics |
| `0x26` | Vibration with a separate amplitude in each of ten zones, and one frequency | ACC app, HorizonHaptics |
| `0x06` | Simple vibration | HorizonHaptics |

The byte layouts are in [the ACC app's encoder](https://github.com/Adudumax/ACC-DualSense-Feedback/blob/0c84c1901842fa1b864a3445226ddd64f991ffad/src/ACCDualSenseFeedback/Hardware/DualSense/TriggerEffect.cs#L8-L72). [#3](https://github.com/benhigham/ace-dualsense-feedback/issues/3) covers them properly.

The important limit is that **resistance and vibration don't layer**. The ACC app's author says the same of its ABS effect: it is [vibration that varies by position, not force plus vibration](https://github.com/Adudumax/ACC-DualSense-Feedback/blob/0c84c1901842fa1b864a3445226ddd64f991ffad/docs/L2-SUPPORT-TEST.md#L11). So there are two ways to keep some weight during an event:

- **Pulse the resistance.** Stay in a resistance mode and have the app move the force up and down. Gamepad Assist does this.
- **Shape the vibration.** Switch to `0x26` with amplitudes that rise towards the end of the travel. The ACC app does this for ABS.

## Race Element: why it feels weightless and on/off

ACE uses Race Element's shared DSX overlay, which [lists ACE as supported](https://github.com/RiddleTime/Race-Element/blob/a54c041223d8ddd7f5cf1ff79573df129ab515c7/Race%20Element.HUD.Common/Overlays/Driving/DSX/DsxOverlay.cs#L17). Only Richard Burns Rally has its own logic; [every other game, ACE included, gets the generic version](https://github.com/RiddleTime/Race-Element/blob/a54c041223d8ddd7f5cf1ff79573df129ab515c7/Race%20Element.HUD.Common/Overlays/Driving/DSX/TriggerHaptics.cs#L10-L20).

### Every effect

| Event | Input | Output | Shape |
| --- | --- | --- | --- |
| [Braking slip](https://github.com/RiddleTime/Race-Element/blob/a54c041223d8ddd7f5cf1ff79573df129ab515c7/Race%20Element.HUD.Common/Overlays/Driving/DSX/TriggerHaptics.cs#L22-L60) | Brake above 3%, and front or rear "slip ratio" above 0.25 | L2 vibration | Amplitude fixed at 8 of 8. Frequency rises with slip, from 3 to 85 Hz |
| [Throttle slip](https://github.com/RiddleTime/Race-Element/blob/a54c041223d8ddd7f5cf1ff79573df129ab515c7/Race%20Element.HUD.Common/Overlays/Driving/DSX/TriggerHaptics.cs#L62-L98) | Throttle above 3%, and front slip above 0.35 or rear above 0.25 | R2 vibration | Amplitude fixed at 7 of 8. Frequency rises with slip, from 6 to 96 Hz |
| [Lightbar](https://github.com/RiddleTime/Race-Element/blob/a54c041223d8ddd7f5cf1ff79573df129ab515c7/Race%20Element.HUD.Common/Overlays/Driving/DSX/DsxOverlay.cs#L59-L75) | None | Static orange | Set once at start |

The numbers are the [default settings](https://github.com/RiddleTime/Race-Element/blob/a54c041223d8ddd7f5cf1ff79573df129ab515c7/Race%20Element.HUD.Common/Overlays/Driving/DSX/DsxConfiguration.cs#L27-L90). There is no ABS, traction control, shift, redline, kerb, road or impact effect for ACE. The mapper does supply [ABS and traction control activity](https://github.com/RiddleTime/Race-Element/blob/a54c041223d8ddd7f5cf1ff79573df129ab515c7/Race%20Element.Data/Games/AssettoCorsaEvo/DataMapper/LocalCarMapper.cs#L38-L41) for ACE, but the DSX overlay never reads it.

### Why there is no weight

Confirmed: when slip is below the threshold, the overlay sends DSX's `Normal` mode for [L2](https://github.com/RiddleTime/Race-Element/blob/a54c041223d8ddd7f5cf1ff79573df129ab515c7/Race%20Element.HUD.Common/Overlays/Driving/DSX/TriggerHaptics.cs#L57) and [R2](https://github.com/RiddleTime/Race-Element/blob/a54c041223d8ddd7f5cf1ff79573df129ab515c7/Race%20Element.HUD.Common/Overlays/Driving/DSX/TriggerHaptics.cs#L95). That is the normal state for almost all driving, so there is nothing to push against.

### Why it is on/off

- **It starts near full strength.** Amplitude doesn't depend on slip. At the threshold the only thing that is small is the frequency: by my calculation about 5 to 7 Hz on L2 when the fronts slip, and 8 to 15 Hz on R2.
- **Nothing is smoothed.** The overlay [runs 200 times a second](https://github.com/RiddleTime/Race-Element/blob/a54c041223d8ddd7f5cf1ff79573df129ab515c7/Race%20Element.HUD.Common/Overlays/Driving/DSX/DsxOverlay.cs#L43) and [sends a fresh decision each time](https://github.com/RiddleTime/Race-Element/blob/a54c041223d8ddd7f5cf1ff79573df129ab515c7/Race%20Element.HUD.Common/Overlays/Driving/DSX/DsxJob.cs#L40-L61). There is no attack, release, hold or hysteresis, so slip hovering around 0.25 can flip between nothing and full vibration (inferred).
- **The resistance it does send probably does nothing.** It adds a resistance instruction and then a vibration instruction [for the same trigger in the same packet](https://github.com/RiddleTime/Race-Element/blob/a54c041223d8ddd7f5cf1ff79573df129ab515c7/Race%20Element.HUD.Common/Overlays/Driving/DSX/TriggerHaptics.cs#L47-L52). Near the threshold that resistance also rounds down to 0 or 1 of 8. I did not check how DSX handles the pair, so "the last one wins" is inferred.
- **Cornering may set it off.** If `WheelSlip` combines sideways and lengthways slip, cornering with a little pedal could trigger it (inferred). The ACC app's author warns that in ACC the field of the same name [can stay high in normal rolling and must never create an effect alone](https://github.com/Adudumax/ACC-DualSense-Feedback/blob/0c84c1901842fa1b864a3445226ddd64f991ffad/src/ACCDualSenseFeedback/Haptics/CompetitionFeedbackEngine.cs#L1023-L1025).

There are no competing effects to rank: each trigger has one. The overlay also doesn't check for pause. It only resets [when the game stops](https://github.com/RiddleTime/Race-Element/blob/a54c041223d8ddd7f5cf1ff79573df129ab515c7/Race%20Element.HUD.Common/Overlays/Driving/DSX/DsxJob.cs#L15-L23), although the mapper does [supply the pause state](https://github.com/RiddleTime/Race-Element/blob/a54c041223d8ddd7f5cf1ff79573df129ab515c7/Race%20Element.Data/Games/AssettoCorsaEvo/DataMapper/LocalCarMapper.cs#L64-L66).

### Is slip ratio mapped for ACE?

Yes, but from a surprising source. Race Element's common "slip ratio" is filled from the physics page's [`WheelSlip` field](https://github.com/RiddleTime/Race-Element/blob/a54c041223d8ddd7f5cf1ff79573df129ab515c7/Race%20Element.Data/Games/AssettoCorsaEvo/DataMapper/LocalCarMapper.cs#L29). The same page has a [separate `SlipRatio` field, described as longitudinal slip per tyre](https://github.com/RiddleTime/Race-Element/blob/a54c041223d8ddd7f5cf1ff79573df129ab515c7/Race%20Element.Data/Games/AssettoCorsaEvo/SharedMemory/AcEvoSharedMemory.cs#L566-L567), which is not used.

That changes the positive-slip lead:

- **Confirmed:** the generic logic takes the larger of left and right and compares it with a positive threshold, so a negative value never fires.
- **Confirmed:** some other mappers remove the sign first, such as [RaceRoom](https://github.com/RiddleTime/Race-Element/blob/a54c041223d8ddd7f5cf1ff79573df129ab515c7/Race%20Element.Data/Games/RaceRoom/DataMapper/R3ELocalCarMapper.cs#L95-L103).
- **Inferred:** ACE's `WheelSlip` is probably an unsigned magnitude, so braking effects do fire. If it is signed, or if Race Element switched to the real `SlipRatio`, the brake effect would miss lock-ups, where slip ratio is normally negative.

Either way, weightlessness doesn't need the sign to explain it. The missing resting resistance is enough.

### The separate ACC overlay

Race Element also has an [ACC-only DSX overlay](https://github.com/RiddleTime/Race-Element/blob/a54c041223d8ddd7f5cf1ff79573df129ab515c7/Race_Element.HUD.ACC/Overlays/Driving/DSX/TriggerHaptics.cs#L18-L128), which ACE doesn't use. It has more effects: ABS at 85 Hz, traction control at 90 Hz, rear wheelspin, and an optional L2 load that follows brake pressure. It shows why an explicit priority matters: when traction control is inactive, it adds `Normal` after the wheelspin instruction, which probably cancels it (inferred).

## DualSense Gamepad Assist: what it does differently

This is the feel to aim for on the triggers. It runs inside the 2014 game as a CSP script. The EN source was read. [`extras.lua`](https://github.com/Adudumax/DualSense-Gamepad-Assist/blob/0c5690d2e33f8e3dc69135b19a90fee07fbeab24/source/EN/DualSense%20Gamepad%20Assist/extension/lua/joypad-assist/DualSense%20Gamepad%20Assist/extras.lua) has no feedback in it, only clutch and shifting help. No lightbar code was found.

### How it gives triggers weight

The force comes from [pedal position, not telemetry](https://github.com/Adudumax/DualSense-Gamepad-Assist/blob/0c5690d2e33f8e3dc69135b19a90fee07fbeab24/source/EN/DualSense%20Gamepad%20Assist/extension/lua/joypad-assist/DualSense%20Gamepad%20Assist/dualsense_feedback.lua#L90-L107). It has a small dead zone, a floor that fades in, a near-linear rise, then a firmer "wall" near the end. These are my calculations from the [default settings](https://github.com/Adudumax/DualSense-Gamepad-Assist/blob/0c5690d2e33f8e3dc69135b19a90fee07fbeab24/source/EN/DualSense%20Gamepad%20Assist/extension/lua/joypad-assist/DualSense%20Gamepad%20Assist/assist.lua#L238-L262), on a scale of 0 to 1:

| Pedal | L2 force | R2 force |
| --- | --- | --- |
| 25% | 0.09 | 0.04 |
| 50% | 0.20 | 0.07 |
| 75% | 0.32 | 0.11 |
| 88% | 0.38 | 0.13 |
| 95% | 0.62 | 0.14 |
| 100% | 0.78 | 0.19 |

So the brake is roughly two to four times heavier than the throttle, and its force doubles over the last 12% of travel.

It always uses [one resistance level from the top of the travel](https://github.com/Adudumax/DualSense-Gamepad-Assist/blob/0c5690d2e33f8e3dc69135b19a90fee07fbeab24/source/EN/DualSense%20Gamepad%20Assist/extension/lua/joypad-assist/DualSense%20Gamepad%20Assist/dualsense_feedback.lua#L162-L169) and never a vibration mode. What feels like vibration is the app moving that force.

### Trigger effects

| Event | Input | Output | Shape |
| --- | --- | --- | --- |
| [ABS or front lock-up](https://github.com/Adudumax/DualSense-Gamepad-Assist/blob/0c5690d2e33f8e3dc69135b19a90fee07fbeab24/source/EN/DualSense%20Gamepad%20Assist/extension/lua/joypad-assist/DualSense%20Gamepad%20Assist/dualsense_feedback.lua#L556-L568) | ABS active, or brake above 28% with front slip | L2 pulse at 16 Hz | Peak about 0.63 for 38% of each cycle, then release to about 8% of the resting force |
| [Upshift](https://github.com/Adudumax/DualSense-Gamepad-Assist/blob/0c5690d2e33f8e3dc69135b19a90fee07fbeab24/source/EN/DualSense%20Gamepad%20Assist/extension/lua/joypad-assist/DualSense%20Gamepad%20Assist/dualsense_feedback.lua#L584-L589) | Gear change, throttle above 8% | R2 kick, 130 ms | [Hard kick, near-total drop, half-strength rebound, recovery](https://github.com/Adudumax/DualSense-Gamepad-Assist/blob/0c5690d2e33f8e3dc69135b19a90fee07fbeab24/source/EN/DualSense%20Gamepad%20Assist/extension/lua/joypad-assist/DualSense%20Gamepad%20Assist/dualsense_feedback.lua#L142-L152) |
| [Downshift](https://github.com/Adudumax/DualSense-Gamepad-Assist/blob/0c5690d2e33f8e3dc69135b19a90fee07fbeab24/source/EN/DualSense%20Gamepad%20Assist/extension/lua/joypad-assist/DualSense%20Gamepad%20Assist/dualsense_feedback.lua#L584-L589) | Gear change, throttle above 8% | R2 blip, 130 ms | Same shape at about 30% of the strength. Never kicks L2 |
| [Wheelspin](https://github.com/Adudumax/DualSense-Gamepad-Assist/blob/0c5690d2e33f8e3dc69135b19a90fee07fbeab24/source/EN/DualSense%20Gamepad%20Assist/extension/lua/joypad-assist/DualSense%20Gamepad%20Assist/dualsense_feedback.lua#L590-L600) | Driven-wheel slip, throttle above 18% | R2 pulse at 20 Hz | Peak up to about 0.56, growing with slip |
| [Rev limiter](https://github.com/Adudumax/DualSense-Gamepad-Assist/blob/0c5690d2e33f8e3dc69135b19a90fee07fbeab24/source/EN/DualSense%20Gamepad%20Assist/extension/lua/joypad-assist/DualSense%20Gamepad%20Assist/dualsense_feedback.lua#L601-L617) | Rpm against the car's limiter | R2 pulse at 28 Hz | Ramps in from 180 to 35 rpm below the limiter, peak 0.78 |

- **Starting and stopping:** slip [grows from zero above its threshold](https://github.com/Adudumax/DualSense-Gamepad-Assist/blob/0c5690d2e33f8e3dc69135b19a90fee07fbeab24/source/EN/DualSense%20Gamepad%20Assist/extension/lua/joypad-assist/DualSense%20Gamepad%20Assist/dualsense_feedback.lua#L326-L333), is scaled by wheel load, and uses absolute values, so the sign never matters. Each pulse has a [sharp peak, a short decay and a release back towards the resting force](https://github.com/Adudumax/DualSense-Gamepad-Assist/blob/0c5690d2e33f8e3dc69135b19a90fee07fbeab24/source/EN/DualSense%20Gamepad%20Assist/extension/lua/joypad-assist/DualSense%20Gamepad%20Assist/dualsense_feedback.lua#L119-L140).
- **Priority on R2:** [shift, then wheelspin, then limiter, then resting weight](https://github.com/Adudumax/DualSense-Gamepad-Assist/blob/0c5690d2e33f8e3dc69135b19a90fee07fbeab24/source/EN/DualSense%20Gamepad%20Assist/extension/lua/joypad-assist/DualSense%20Gamepad%20Assist/dualsense_feedback.lua#L584-L618). Only one plays. L2 has one event, so nothing competes.
- **Reset:** triggers are [cleared on release](https://github.com/Adudumax/DualSense-Gamepad-Assist/blob/0c5690d2e33f8e3dc69135b19a90fee07fbeab24/source/EN/DualSense%20Gamepad%20Assist/extension/lua/joypad-assist/DualSense%20Gamepad%20Assist/dualsense_feedback.lua#L664-L669).

### Grip effects

There are two separate layers.

**Haptics from the host mod.** CSP already plays haptics for bodywork, engine, gears, limiter, skids, wheels and collisions. The script only [adjusts their strength and pitch](https://github.com/Adudumax/DualSense-Gamepad-Assist/blob/0c5690d2e33f8e3dc69135b19a90fee07fbeab24/source/EN/DualSense%20Gamepad%20Assist/extension/lua/joypad-assist/DualSense%20Gamepad%20Assist/dualsense_feedback.lua#L220-L279), [ten times a second](https://github.com/Adudumax/DualSense-Gamepad-Assist/blob/0c5690d2e33f8e3dc69135b19a90fee07fbeab24/source/EN/DualSense%20Gamepad%20Assist/extension/lua/joypad-assist/DualSense%20Gamepad%20Assist/dualsense_feedback.lua#L293-L323). It quietens the engine by up to 64% over kerbs and 58% in skids. **Our companion app can't reach these**, so we would have to create the equivalent waveforms.

**[Rumble](https://github.com/Adudumax/DualSense-Gamepad-Assist/blob/0c5690d2e33f8e3dc69135b19a90fee07fbeab24/source/EN/DualSense%20Gamepad%20Assist/extension/lua/joypad-assist/DualSense%20Gamepad%20Assist/dualsense_feedback.lua#L392-L521) that it makes itself:**

| Event | Input | Shape |
| --- | --- | --- |
| Engine | Rpm | 18 to 58 Hz, very quiet |
| [Kerb](https://github.com/Adudumax/DualSense-Gamepad-Assist/blob/0c5690d2e33f8e3dc69135b19a90fee07fbeab24/source/EN/DualSense%20Gamepad%20Assist/extension/lua/joypad-assist/DualSense%20Gamepad%20Assist/dualsense_feedback.lua#L335-L390) | Surface vibration per side, change in wheel load, vertical body movement | 31 Hz, left or right, 10% leak to the other side |
| Road | Vertical body movement | 43 Hz |
| Dirt | Surface dirt per wheel | 25 Hz, left or right |
| Front slip | Front wheel slip | 86 Hz, stronger on the right motor |
| Rear slip | Rear wheel slip | 57 Hz, stronger on the left motor |
| ABS | ABS active, brake | 16 Hz, scaled by brake |
| Shift | Gear change | Full for the first quarter of 130 ms, then fades |
| Collision | Collision depth, speed above 8 km/h | 160 ms straight fade |

Road, slip and kerb layers are partly summed. ABS, shift and collision replace them if stronger. The engine only fills what is left.

### Side by side with Race Element

| | Race Element in ACE | Gamepad Assist |
| --- | --- | --- |
| Normal driving | No effect | Force follows the pedal |
| Event strength | Fixed, near maximum | Grows from zero |
| Event method | Switches to a vibration mode | Pulses the resting force |
| Resting weight between pulses | None | Force drops, then returns |
| ABS | Guessed from slip | Uses the ABS signal, with slip as a backup |
| Sign of slip | Positive only | Ignored |
| Competing effects | One effect per trigger | Fixed priority |

## ACC DualSense Feedback

This is the closest match to our app: an external companion app, talking to the controller directly, for a game related to ACE.

### How it gives triggers weight

It sends a ten-zone resistance curve, and the controller itself applies the right zone as the trigger moves. The weight never waits for the app.

- **[L2](https://github.com/Adudumax/ACC-DualSense-Feedback/blob/0c84c1901842fa1b864a3445226ddd64f991ffad/src/ACCDualSenseFeedback/Haptics/BrakePedalFeedback.cs#L10):** 3, 4, 4, 5, 6, 6, 7, 7, 8, 8 out of 8.
- **[R2](https://github.com/Adudumax/ACC-DualSense-Feedback/blob/0c84c1901842fa1b864a3445226ddd64f991ffad/src/ACCDualSenseFeedback/Haptics/CompetitionFeedbackEngine.cs#L12-L13):** 2, 2, 2, 3, 3, 3, 4, 4, 5, 5 out of 8.

### Trigger effects

| Event | Input | Output | Shape |
| --- | --- | --- | --- |
| [ABS](https://github.com/Adudumax/ACC-DualSense-Feedback/blob/0c84c1901842fa1b864a3445226ddd64f991ffad/src/ACCDualSenseFeedback/Haptics/BrakePedalFeedback.cs#L16-L48) | ABS strength and ABS vibration, brake, speed | L2 at 15 Hz | Amplitude 2 to 5, rising to 8 in the later zones. Attack 32 ms, release 105 ms |
| [Lock-up without ABS](https://github.com/Adudumax/ACC-DualSense-Feedback/blob/0c84c1901842fa1b864a3445226ddd64f991ffad/src/ACCDualSenseFeedback/Haptics/CompetitionFeedbackEngine.cs#L194-L205) | Slip ratio per wheel, brake, speed | L2 at 8 Hz | Amplitude 2 to 6. Attack 50 ms, release 135 ms |
| [Upshift](https://github.com/Adudumax/ACC-DualSense-Feedback/blob/0c84c1901842fa1b864a3445226ddd64f991ffad/src/ACCDualSenseFeedback/Haptics/CompetitionFeedbackEngine.cs#L159-L165) | Gear increase, speed above 8 km/h, throttle above 18% | R2 at 28 Hz | Amplitude 2 to 5 for 115 ms. Attack 10 ms, release 52 ms |
| [Traction control](https://github.com/Adudumax/ACC-DualSense-Feedback/blob/0c84c1901842fa1b864a3445226ddd64f991ffad/src/ACCDualSenseFeedback/Haptics/TractionFeedbackState.cs#L12-L97) | The `Tc` intervention value | R2 at 40 Hz | Amplitude 1 to 4. Held for at least 100 ms, bridges 24 ms gaps |
| Wheelspin | Rear slip ratio, throttle, wheel speed | R2 at 7 Hz | Amplitude 2 to 5. Attack 18 ms, release 100 ms |
| Redline | [Shift point per car](https://github.com/Adudumax/ACC-DualSense-Feedback/blob/0c84c1901842fa1b864a3445226ddd64f991ffad/src/ACCDualSenseFeedback/Haptics/AccShiftCue.cs#L49-L51), throttle | R2 at 18 Hz | Amplitude 2 to 4. Attack 52 ms, release 110 ms. 80 rpm of hysteresis |

- **Starting and stopping:** [every event has its own attack and release](https://github.com/Adudumax/ACC-DualSense-Feedback/blob/0c84c1901842fa1b864a3445226ddd64f991ffad/src/ACCDualSenseFeedback/Haptics/CompetitionFeedbackEngine.cs#L167-L173). Amplitude [eases in, and below a small level the resting curve returns](https://github.com/Adudumax/ACC-DualSense-Feedback/blob/0c84c1901842fa1b864a3445226ddd64f991ffad/src/ACCDualSenseFeedback/Haptics/CompetitionFeedbackEngine.cs#L470-L497).
- **Priority on L2:** the stronger of ABS and lock-up, then resting weight. If the car has ABS, the [lock-up effect is turned off](https://github.com/Adudumax/ACC-DualSense-Feedback/blob/0c84c1901842fa1b864a3445226ddd64f991ffad/src/ACCDualSenseFeedback/Haptics/CompetitionFeedbackEngine.cs#L143-L146).
- **[Priority on R2](https://github.com/Adudumax/ACC-DualSense-Feedback/blob/0c84c1901842fa1b864a3445226ddd64f991ffad/src/ACCDualSenseFeedback/Haptics/CompetitionFeedbackEngine.cs#L207-L234):** shift, traction control, wheelspin (unless redline is clearly stronger), redline, resting weight. A shift also clears any traction effect in progress.

### Grip effects

All of this is rumble: the app outputs [two motor strengths](https://github.com/Adudumax/ACC-DualSense-Feedback/blob/0c84c1901842fa1b864a3445226ddd64f991ffad/src/ACCDualSenseFeedback/Haptics/FeedbackFrame.cs#L5-L12) and varies them quickly to suggest texture.

- **Kerbs and rough ground:** [quick 48 Hz for the front, slow 13 Hz for the rear](https://github.com/Adudumax/ACC-DualSense-Feedback/blob/0c84c1901842fa1b864a3445226ddd64f991ffad/src/ACCDualSenseFeedback/Haptics/CompetitionFeedbackEngine.cs#L238-L264), with [left and right worked out from suspension and other signals](https://github.com/Adudumax/ACC-DualSense-Feedback/blob/0c84c1901842fa1b864a3445226ddd64f991ffad/src/ACCDualSenseFeedback/Haptics/CompetitionFeedbackEngine.cs#L829-L977).
- **Loss of grip:** 76 Hz front, 16 Hz rear, from slip ratio and slip angle. A [separate rear-slide effect](https://github.com/Adudumax/ACC-DualSense-Feedback/blob/0c84c1901842fa1b864a3445226ddd64f991ffad/src/ACCDualSenseFeedback/Haptics/RearDragFeedbackState.cs) adds a 36 Hz drag.
- **ABS, lock-up and shift:** [light centred pulses that back up the triggers](https://github.com/Adudumax/ACC-DualSense-Feedback/blob/0c84c1901842fa1b864a3445226ddd64f991ffad/src/ACCDualSenseFeedback/Haptics/CompetitionFeedbackEngine.cs#L371-L406).
- **Impacts:** a [180 ms crack, thud and small rebound](https://github.com/Adudumax/ACC-DualSense-Feedback/blob/0c84c1901842fa1b864a3445226ddd64f991ffad/src/ACCDualSenseFeedback/Haptics/CompetitionFeedbackEngine.cs#L731-L793) that briefly turns everything else down. They are [detected from damage, G-force and speed change together](https://github.com/Adudumax/ACC-DualSense-Feedback/blob/0c84c1901842fa1b864a3445226ddd64f991ffad/src/ACCDualSenseFeedback/Haptics/CompetitionFeedbackEngine.cs#L499-L599).
- **Engine:** [the quietest layer, faded out under any other effect](https://github.com/Adudumax/ACC-DualSense-Feedback/blob/0c84c1901842fa1b864a3445226ddd64f991ffad/src/ACCDualSenseFeedback/Haptics/CompetitionFeedbackEngine.cs#L408-L429).
- **The game's own rumble** is mixed in. That depends on the [ViGEmBus virtual controller driver](https://github.com/Adudumax/ACC-DualSense-Feedback/blob/0c84c1901842fa1b864a3445226ddd64f991ffad/README.md#L50-L54), which our map wants to avoid.

### Lightbar, tuning and safety

- **[Lightbar](https://github.com/Adudumax/ACC-DualSense-Feedback/blob/0c84c1901842fa1b864a3445226ddd64f991ffad/src/ACCDualSenseFeedback/Lighting/RpmLightEngine.cs#L40-L92):** green to red with rpm, a 3 Hz flash at the shift point, white in reverse, yellow flash under ABS or lock-up, slow blue at idle. The player lights fill from 60% rpm.
- **[Tuning](https://github.com/Adudumax/ACC-DualSense-Feedback/blob/0c84c1901842fa1b864a3445226ddd64f991ffad/src/ACCDualSenseFeedback/Haptics/FeedbackTuning.cs#L11-L110):** one strength from 0 to 100 per effect, where 50 is the default and 0 turns off only that effect. This matches our "strength control per effect".
- **Different cars:** slip thresholds [adapt to each car's normal slip](https://github.com/Adudumax/ACC-DualSense-Feedback/blob/0c84c1901842fa1b864a3445226ddd64f991ffad/src/ACCDualSenseFeedback/Haptics/CompetitionFeedbackEngine.cs#L1037-L1124).
- **Safety:** everything turns off when telemetry is [more than 120 ms old](https://github.com/Adudumax/ACC-DualSense-Feedback/blob/0c84c1901842fa1b864a3445226ddd64f991ffad/src/ACCDualSenseFeedback/Runtime/FeedbackRuntime.cs#L14), and [on exit or error](https://github.com/Adudumax/ACC-DualSense-Feedback/blob/0c84c1901842fa1b864a3445226ddd64f991ffad/src/ACCDualSenseFeedback/Runtime/FeedbackRuntime.cs#L378-L387). Reports are written only on change, plus a [50 Hz repeat](https://github.com/Adudumax/ACC-DualSense-Feedback/blob/0c84c1901842fa1b864a3445226ddd64f991ffad/src/ACCDualSenseFeedback/Runtime/FeedbackRuntime.cs#L319-L325).

### ACC field warnings to check in ACE

The ACC author found fields that don't behave as named. ACE may differ, so [#7](https://github.com/benhigham/ace-dualsense-feedback/issues/7) should check each one:

- A strong kerb [peaks around 0.10 in `KerbVibration`, not 1.0](https://github.com/Adudumax/ACC-DualSense-Feedback/blob/0c84c1901842fa1b864a3445226ddd64f991ffad/src/ACCDualSenseFeedback/Haptics/CompetitionFeedbackEngine.cs#L945-L949). Wheel load, tyre dirt and tyres-out read zero.
- The [`TcInAction` flag is unused; the `Tc` value is the real event](https://github.com/Adudumax/ACC-DualSense-Feedback/blob/0c84c1901842fa1b864a3445226ddd64f991ffad/src/ACCDualSenseFeedback/Telemetry/AccSharedMemoryReader.cs#L90-L96).

## HorizonHaptics

### Triggers

| Event | Input | Output | Shape |
| --- | --- | --- | --- |
| [Brake weight](https://github.com/haritha99ch/HorizonHaptics/blob/b88cf1b8198fbdd4974f3d4b3f5dc6690ec42ccb/GameParsers/parser.py#L442-L447) | Brake input | L2 resistance | 0 to about 5 of 8, the same in all zones, smoothed |
| [Throttle weight](https://github.com/haritha99ch/HorizonHaptics/blob/b88cf1b8198fbdd4974f3d4b3f5dc6690ec42ccb/GameParsers/parser.py#L381-L386) | G-force, turbo boost | R2 resistance | 0 to about 2 of 8 |
| Handbrake | Handbrake | L2 firm | Constant |
| [ABS or lock-up](https://github.com/haritha99ch/HorizonHaptics/blob/b88cf1b8198fbdd4974f3d4b3f5dc6690ec42ccb/GameParsers/parser.py#L423-L440) | Combined slip, brake above 39% | L2 at 10 to 28 Hz | Lower zones vibrate; top three are meant to stay firm. Normal weight stays until the frequency reaches 10 Hz |
| [Wheelspin](https://github.com/haritha99ch/HorizonHaptics/blob/b88cf1b8198fbdd4974f3d4b3f5dc6690ec42ccb/GameParsers/parser.py#L365-L379) | Combined slip, throttle | R2 up to about 38 Hz | Frequency grows with slip |
| Gear shift | Gear change | Both, 20 Hz for 60 ms | Fixed |
| Collision | Speed lost to a breakable object | Both, 40 Hz for 150 ms | Fixed |
| Road and kerb | Surface rumble, rumble strip | Either | Only when the trigger is otherwise idle |

- **[Priority](https://github.com/haritha99ch/HorizonHaptics/blob/b88cf1b8198fbdd4974f3d4b3f5dc6690ec42ccb/GameParsers/parser.py#L18-L19):** collision, shift, then handbrake, ABS or wheelspin, then resistance, then surface.
- **Blending:** it [keeps separate smoothing for each mode](https://github.com/haritha99ch/HorizonHaptics/blob/b88cf1b8198fbdd4974f3d4b3f5dc6690ec42ccb/GameParsers/parser.py#L70-L76), so values from one don't leak into another.
- **ABS and wheelspin vibration are off by default.** Both triggers start in [resistance-only mode](https://github.com/haritha99ch/HorizonHaptics/blob/b88cf1b8198fbdd4974f3d4b3f5dc6690ec42ccb/Config/brake_settings.py#L7), although the [README says the brake starts in vibration mode](https://github.com/haritha99ch/HorizonHaptics/blob/b88cf1b8198fbdd4974f3d4b3f5dc6690ec42ccb/README.md#L140).
- **The firm top zones probably aren't firm.** They are sent as [maximum amplitude in the vibration mode](https://github.com/haritha99ch/HorizonHaptics/blob/b88cf1b8198fbdd4974f3d4b3f5dc6690ec42ccb/dualsense/triggers.py#L59-L64), so they should vibrate hardest, not hold still (inferred).
- **The ABS frequency may also be in the wrong place.** It goes in byte 7 of the effect. The ACC app and a [community encoder](https://gist.github.com/Nielk1/6d54cc2c00d2201ccb8c2720ad7538db/f73a299fdc52f43be84d39e62734192ad82bb393) both use byte 9. Use theirs as the reference in [#3](https://github.com/benhigham/ace-dualsense-feedback/issues/3).

### Haptics

This is the only project here that generates its own waveforms, so it matters for [#10](https://github.com/benhigham/ace-dualsense-feedback/issues/10). Over USB, the controller appears as a four-channel sound device, and [channels 3 and 4 drive the grips](https://github.com/haritha99ch/HorizonHaptics/blob/b88cf1b8198fbdd4974f3d4b3f5dc6690ec42ccb/dualsense/audio.py#L161-L165).

| Sensation | Input | Waveform |
| --- | --- | --- |
| [Collisions](https://github.com/haritha99ch/HorizonHaptics/blob/b88cf1b8198fbdd4974f3d4b3f5dc6690ec42ccb/GameParsers/parser.py#L121-L148) | Sudden change in G-force | 65 Hz sine, weighted to one side |
| Suspension thud | Fast suspension compression, per side | 65 Hz sine |
| Gear shift, ABS, tyre slip | Gear, brake and slip | 65 Hz sine |
| Road texture, puddles | Surface rumble, speed, puddle depth | Noise plus a 200 Hz tone |
| [Engine](https://github.com/haritha99ch/HorizonHaptics/blob/b88cf1b8198fbdd4974f3d4b3f5dc6690ec42ccb/GameParsers/parser.py#L207-L218) | Rpm, throttle | 40 to 120 Hz sawtooth |

Two things to avoid:

- **Latency.** It asks for [2,048 samples at a time at 48 kHz with "high" latency](https://github.com/haritha99ch/HorizonHaptics/blob/b88cf1b8198fbdd4974f3d4b3f5dc6690ec42ccb/dualsense/audio.py#L113-L123). That is about 43 ms per block.
- **Possible clicks.** The engine wave is [recalculated from time and frequency](https://github.com/haritha99ch/HorizonHaptics/blob/b88cf1b8198fbdd4974f3d4b3f5dc6690ec42ccb/dualsense/audio.py#L38-L39), so a change in rpm can make it jump (inferred). Keep a running phase instead.

The lightbar is an [rpm display from green through yellow to red, then a flash from 93%](https://github.com/haritha99ch/HorizonHaptics/blob/b88cf1b8198fbdd4974f3d4b3f5dc6690ec42ccb/GameParsers/parser.py#L224-L274). It is [off by default](https://github.com/haritha99ch/HorizonHaptics/blob/b88cf1b8198fbdd4974f3d4b3f5dc6690ec42ccb/Config/tachometer_settings.py#L6). The player lights show the gear. Everything stops when [packets stop arriving](https://github.com/haritha99ch/HorizonHaptics/blob/b88cf1b8198fbdd4974f3d4b3f5dc6690ec42ccb/worker.py#L101-L111).

## RacingDSX

| Event | Input | Output | Shape |
| --- | --- | --- | --- |
| [Brake weight](https://github.com/cosmii02/RacingDSX/blob/ac82dd650fdceebdb53088a91add9dbba5f3a1ac/GameParsers/Parser.cs#L140-L149) | Brake input | L2 resistance | 0 to 7, smoothed |
| [Brake slip](https://github.com/cosmii02/RacingDSX/blob/ac82dd650fdceebdb53088a91add9dbba5f3a1ac/GameParsers/Parser.cs#L115-L138) | Combined slip above 0.05, brake above 39% | L2 vibration | 16 to 20 Hz |
| [Throttle weight and wheelspin](https://github.com/cosmii02/RacingDSX/blob/ac82dd650fdceebdb53088a91add9dbba5f3a1ac/GameParsers/Parser.cs#L159-L215) | G-force, slip, throttle | R2 resistance, then vibration | Resistance 0 to 3; vibration up to 55 Hz |
| [Lightbar](https://github.com/cosmii02/RacingDSX/blob/ac82dd650fdceebdb53088a91add9dbba5f3a1ac/GameParsers/Parser.cs#L60-L96) | Rpm | Green to red | Solid red near the limit |

A slip event replaces resting weight on the same trigger. There are no shift, collision or kerb effects.

Two useful mistakes:

- **The brake goes limp before it vibrates.** Once slip passes 0.05, weight is replaced by vibration. But until the calculated frequency passes 15 Hz, it sends [zero resistance](https://github.com/cosmii02/RacingDSX/blob/ac82dd650fdceebdb53088a91add9dbba5f3a1ac/GameParsers/Parser.cs#L126-L129). With the [defaults](https://github.com/cosmii02/RacingDSX/blob/ac82dd650fdceebdb53088a91add9dbba5f3a1ac/Config/BrakeSettings.cs#L11-L25) that needs slip of about 4.0. HorizonHaptics avoids this by keeping normal weight until then. An event should never remove weight before it has something to replace it with.
- **Rounding too early loses weight.** It [rounds down inside the smoothing step](https://github.com/cosmii02/RacingDSX/blob/ac82dd650fdceebdb53088a91add9dbba5f3a1ac/GameParsers/Parser.cs#L244-L251). By my calculation, a target of 7 settles at 5 when rising, and targets of 1 or 2 stay at 0. Smooth in decimals and round once at the end.

## Gran Turismo 7

### What Polyphony and Sony say

- **ABS is the headline use.** Kazunori Yamauchi said the most effective use of the trigger is [representing ABS while braking](https://blog.playstation.com/2020/08/20/presenting-playstations-first-global-ad-spot-showcasing-key-immersive-features-for-the-ps5-console-generation/). He said it helps players understand the relationship "between the braking force they want and the tire's grip".
- **ABS feels like catch and release.** Sony's [GT7 feature](https://www.playstation.com/en-us/editorial/how-gran-turismo-7-harnesses-the-power-of-ps5/) describes a "telltale rhythmic catch-and-release", when the car has ABS or it is turned on.
- **Lock-up removes resistance.** In the same feature, Yamauchi says that when the brakes lock, "the resistance on the trigger is cancelled".
- **Haptics carry kerbs and tyres.** The same feature says kerbs are felt on the side that touched, and tyres build to a buzz past their limit.
- **Sound and touch are designed together.** The blog post describes them being handled "in a continuous, integrated manner".

[Operation Sports](https://www.operationsports.com/gran-turismo-7-behind-the-scenes-video-haptic-feedback/), reporting on a Yamauchi video I didn't watch, says understeer has its own kind of vibration.

I found no official statement on GT7's resting resistance, force curves, frequencies or what R2 does.

### What players and guides say

- GT7 has separate accelerator and brake settings that [change how much resistance each trigger has](https://simracingsetup.com/gran-turismo/gran-turismo-7-controller-settings-guide/).
- One player says the weak accelerator setting has [no resistance until the tyres start to slip](https://www.gtplanet.net/forum/threads/dualsense-tip.407069/), and the default has resistance all the time. Another at first felt almost nothing on weak, but found the throttle much easier to control.
- In [another thread](https://www.gtplanet.net/forum/threads/gt7-underutilises-the-dualsense.424678/), one player says the triggers are only stiff. Others report feeling wheelspin, locking and scrubbing, and one gets hand cramp from the brake.

The lessons I take from this are inferred: keep the throttle light, allow the brake to be turned down, and keep the two strengths separate.

### One conflict to settle by feel

HorizonHaptics calls [a firm wall during ABS and lock-up "GT7-style"](https://github.com/haritha99ch/HorizonHaptics/blob/b88cf1b8198fbdd4974f3d4b3f5dc6690ec42ccb/GameParsers/parser.py#L397-L404). Yamauchi says resistance is cancelled on lock-up. Both can be true if ABS pulses and a full lock-up releases. That gives a clear contrast to try in [#9](https://github.com/benhigham/ace-dualsense-feedback/issues/9): **ABS means rhythm, lock-up means the weight falls away.**

## What to carry over

**Do:**

- Keep weight on both triggers at all times while driving, with the brake clearly heavier.
- Grow every event from zero, with a fast attack and a slower release.
- Use ACE's own ABS and traction control signals first, and slip only as a backup.
- Use the size of slip, not its sign, unless direction matters.
- Let one event own a trigger at a time, in a fixed order.
- Give each event its own rhythm. Both Adudumax projects separate events by frequency and pulse shape, not only strength.
- Turn other haptics down under impacts, and keep the engine quietest.
- Turn everything off on pause, replay, stale telemetry and exit.

**Don't:**

- Start vibration at a fixed high amplitude.
- Fall back to no resistance while driving.
- Drop weight before the replacement effect is strong enough to feel.
- Trust a field by its name until it has been recorded.

**Suggested priority** (a proposal, combining the two Adudumax orders):

- **L2:** ABS or lock-up, then weight.
- **R2:** shift, traction control, wheelspin, redline, then weight.
- **Haptics:** impact, kerb and loss of grip, ABS and shift, road, engine.

## Open questions

- Is ACE's `WheelSlip` signed, and does it mix sideways and lengthways slip? Are `SlipRatio`, `KerbVibration`, `AbsInAction`, `TcInAction` and the per-tyre lock flag filled in at all? ([#2](https://github.com/benhigham/ace-dualsense-feedback/issues/2), [#7](https://github.com/benhigham/ace-dualsense-feedback/issues/7))
- Which feels better: a resistance curve held in the controller, or force the app updates from pedal position? The first never waits for the app. The second is what Gamepad Assist does. They can be combined: a held curve for weight, and app-driven pulses for events. ([#9](https://github.com/benhigham/ace-dualsense-feedback/issues/9))
- Can trigger resistance be rewritten fast enough over USB for a clean 16 to 28 Hz pulse, and does each write restart the effect? ([#3](https://github.com/benhigham/ace-dualsense-feedback/issues/3))
- Can the app read trigger position from the controller while ACE uses it? ACE's pedal values may be late or filtered. ([#8](https://github.com/benhigham/ace-dualsense-feedback/issues/8))
- Should a lock-up release the weight, as GT7 does, or pulse slowly, as the ACC app does? ([#9](https://github.com/benhigham/ace-dualsense-feedback/issues/9))
- Can ACE's upshift and limiter flags replace a shift-point table per car? ([#7](https://github.com/benhigham/ace-dualsense-feedback/issues/7))

## Candidate v1 effect list

Field names come from Race Element's reading of ACE's [physics](https://github.com/RiddleTime/Race-Element/blob/a54c041223d8ddd7f5cf1ff79573df129ab515c7/Race%20Element.Data/Games/AssettoCorsaEvo/SharedMemory/AcEvoSharedMemory.cs#L433-L604) and [graphics](https://github.com/RiddleTime/Race-Element/blob/a54c041223d8ddd7f5cf1ff79573df129ab515c7/Race%20Element.Data/Games/AssettoCorsaEvo/SharedMemory/AcEvoSharedMemory.cs#L612-L680) data. **None has been confirmed in a recording**, so [#2](https://github.com/benhigham/ace-dualsense-feedback/issues/2) and [#7](https://github.com/benhigham/ace-dualsense-feedback/issues/7) may change this table. Numbers are starting points taken from the projects above.

| Event | Telemetry needed | Output | Shaping idea | Source of the idea |
| --- | --- | --- | --- | --- |
| Brake weight | `Brake`, or trigger position | L2 | Always on. Rises steadily, with a firm end from about 88% | Gamepad Assist, ACC app |
| Throttle weight | `Gas`, or trigger position | R2 | Always on. Much lighter than the brake: about a third of its weight in Gamepad Assist, 60% in the ACC app | Gamepad Assist, ACC app; GT7 players |
| ABS working | `AbsInAction`, `Abs` or `AbsVibrations`; `Brake`; speed | L2, light haptic pulse | 15 to 16 Hz. Attack about 30 ms, release about 100 ms. Weight returns between pulses | GT7, Gamepad Assist, ACC app |
| Lock-up without ABS | `SlipRatio`, `WheelAngularSpeed` or tyre `Lock`; `Brake`; speed | L2, light haptic pulse | Try weight falling away against a slow, heavy 8 Hz pulse | GT7 (release), ACC app (pulse) |
| Traction control | `Tc` or `TcInAction`; `Gas` | R2 | Fine 40 Hz. Hold at least 100 ms so short cuts can be felt | ACC app |
| Wheelspin | Driven-wheel `SlipRatio`; `WheelAngularSpeed`; `Gas` | R2 | Grows from zero. Coarser than traction control: try 7 and 20 Hz | Gamepad Assist, ACC app |
| Gear shift | Gear, `Gas`, speed | R2, haptics | Upshift: kick, drop and rebound in 115 to 130 ms. Downshift: about 30% strength | Gamepad Assist, ACC app |
| Redline and limiter | Rpm, `CurrentMaxRpm`, `IsChangeUpRpm`, `IsRpmLimiterOn`, `Gas` | R2 | 18 to 28 Hz. Ramps in near the limit, with about 80 rpm of hysteresis | Gamepad Assist, ACC app |
| Rpm display | Rpm, `CurrentMaxRpm`, `IsChangeUpRpm` | Lightbar | Green to red, then a 3 Hz flash at the shift point. ABS and reverse colours optional | ACC app, HorizonHaptics |
| Kerbs | `KerbVibration`; `SuspensionTravel` or `WheelLoad` for the side | Haptics, left or right | Fast attack, little leak to the other side | GT7, ACC app, Gamepad Assist |
| Road texture | `RoadVibrations`, `SuspensionTravel`, speed | Haptics | Quiet, grows with speed, turned down under events | HorizonHaptics, Gamepad Assist |
| Front or rear grip loss | `SlipRatio`, `SlipAngle`, `SlipVibrations`, speed | Haptics | Front: quick, fine buzz. Rear: slower and heavier. Builds before the limit | GT7, ACC app, Gamepad Assist |
| Impact | `AccG`, `LocalVelocity`, `CarDamage` | Haptics | Short crack then thud, about 180 ms. Turns everything else down | ACC app, HorizonHaptics |
| Engine | Rpm, `Gas`, `IsEngineRunning` | Haptics | Quietest layer. Fades out under anything else | All three with grip effects |
| Not driving | Session status, packet id | All outputs | Off on pause, replay, exit, or after about 120 ms without new telemetry | ACC app |

If v1 needs to be smaller, start with both weights, ABS, gear shift, the rpm display and "not driving". They cover the largest gaps in Race Element and follow the build order in the map: triggers, then lightbar, then haptics.
