# Findings: what the triggers should feel like

For [issue #9](https://github.com/benhigham/ace-dualsense-feedback/issues/9). **Resolved.** Tuned on the bench, then checked in live ACE.

**Setup:** the maintainer's DualSense on USB (firmware 0630, per issue #8), on the Windows PC, using the bench mode with no game.

## Pulsing the weight

- **Changing a held curve can't be felt by a still finger.** The app rewrote the ten-zone resistance (mode `0x21`) about 32 times a second. The controller ticked and buzzed audibly, but the trigger only felt different while it was moving.
- **The app-updated force does move the trigger.** The "Like Gamepad Assist" preset (unofficial mode `0x01`, 255 steps) visibly moved the trigger up and down under a still finger. It felt very familiar; the maintainer has used Gamepad Assist more than any other DualSense feedback.
- **So pulses need the app-updated force.** The prototype now hands a held curve over to it while a pulse or fall-away event owns the trigger.

## Vibration (mode `0x26`)

- **It is felt with a still finger.**
- **At full amplitude it pushes back, but taps rather than holds.** At lower amplitudes the finger moves with the vibration and there is little resistance.
- **It feels harsher than pulsed weight.** The motor sounds aggressive and the vibration feels sharp, "binary". The Gamepad Assist pulse feels "rounded off", like a wave.
- **Swapping weight for vibration takes the weight away.** When the ACC-style preset swaps to vibration, the trigger loses resistance, so the finger goes past the limit. The vibration says the limit has been passed, but by then the trigger is already too deep, and bringing it back needs an overcorrection. It feels like Gran Turismo 7. What it does to the car needs testing in ACE.

## At full press

- **Gamepad Assist's pulses are subtler at 100%, and that is fine as it is.** The ACC-style vibration grows with travel and keeps hammering at 100%. The reason the maintainer gave: at full throttle the driver means it, and wants to know about wheelspin without an aggressive reminder.
- **Don't fade events over the last part of the travel.** Any change belongs at 100% only, and is fine tuning for much later.
- **Where the subtlety comes from:** a catch rises to a fixed force. Once the resting weight is above that force, the catch adds nothing and the pulse only lets go. In Gamepad Assist that happens only in the last few percent of the wall. In "Held weight, pulsed events" (ABS catch 0.8) it spreads over the last eighth of the brake travel, and felt like a step back.

## Held curve steps

- **The held curve's steps are felt as events.** The controller holds 10 zones of 8 strengths each. Crossing into a new zone feels as if something has happened to the car. The hardware can't make it smoother. Only the app-updated force, with 255 steps, gives a smooth gradient.

## Weight falling away

- **Not felt at full press.** In a full-throttle launch in ACE, wheelspin set to "weight falls away" was felt as nothing; set to "pulses of weight" it was felt. The app did send the drop (throttle force 153 down to 73 of 255). The trigger is against its end stop, so less weight can't move the finger further. A pulse is felt because the weight returns on each beat and pushes the finger back up.
- **So falling away could only suit events where the pedal is part-way down,** such as wheel lock under braking. In ACE it wasn't felt well enough there either (see "Wheel lock"), so no event uses it.

## Launches

- **The start of a launch gets no wheelspin feedback.** Slip effects fade out below 20 km/h and are silent below 10 km/h, because slip values blow up at low speed. That's where the tyres screech most. Whether ACE's slip is usable that slow is untested.

## Weight in normal driving

- **The held curve is preferred.** It felt smoother than the app-updated force and gave a better amount of resistance. (Earlier, with pulses handed over in 8 steps, the held curve's steps were felt as events; see above.)
- **The same curve numbers feel very different in each mode.** The app-updated force is much stiffer. A curve tuned for one mode doesn't carry over to the other.
- **The ACC app's curves felt best on their own, but not with events.** With ABS, TC, lock and wheelspin all running, the curves of "Held weight, pulsed events" felt the most cohesive.

## Pulses need 255 steps

- **Pulses and falling away only work with the 255-step app force** (unofficial mode `0x01`). Handed over as 8-step held zones (`0x21`), they aren't felt. So pulsed events depend on the unofficial mode.

## ABS

- **Pulses of weight keep the weight; vibration and falling away don't.**
- **16 Hz in "Held weight, pulsed events" feels right:** noticeable but smooth, without interrupting the pressure much. 12 Hz also felt good. The Gamepad Assist preset's pulse is a little too prominent.

## Resistance with vibration

- **Vibration along the travel leaves the trigger essentially slack,** even with full strength at full press. Some resistance is felt within the vibration, no more.
- **Vibration suits events to avoid** (wheel lock, wheelspin) better than ones that help (ABS, TC). A mix felt interesting: pulses for ABS and TC, vibration for lock and wheelspin. When ABS turned into lock, the resistance went out of the trigger but the pulse went on; the same for TC into wheelspin. "Held weight, pulsed events" was still more cohesive overall.

## Wheel lock

- **An 8 Hz pulse.** On the bench, weight falling away fitted the idea of weight as grip, and a slow pulse seemed more practical for finding the limit. In ACE, the weight falling away couldn't be felt well enough to be meaningful feedback, so lock pulses too.

## TC and wheelspin

- **"The stronger one wins"** beats priority when both are on. The preset's TC and wheelspin settings feel great.

## Starting and stopping

- **The preset's fades feel rounded off,** with no snapping.

## Chosen: "Held weight, pulsed events"

Weight as a curve held in the controller; events as pulses of the app's 255-step force; the stronger event wins. The one change from the preset: wheel lock pulses at 8 Hz instead of the weight falling away. Values (forces 0 to 1 of the trigger's maximum, positions 0 to 1 of travel):

| | Start | Before wall | Wall at | End |
| --- | --- | --- | --- | --- |
| Brake | 0.35 | 0.75 | 0.85 | 1.0 |
| Throttle | 0.2 | 0.45 | 0.9 | 0.6 |

| Event | Style | Rate | Catch force | Weight let go | Share caught | Fade in | Fade out | Keep going |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| ABS | Pulse | 16 Hz | 0.8 | 0.8 | 0.4 | 30 ms | 100 ms | |
| Wheel lock | Pulse | 8 Hz | 0.8 | 0.85 | 0.4 | 50 ms | 135 ms | |
| TC | Pulse | 25 Hz | 0.55 | 0.6 | 0.5 | 10 ms | 60 ms | 100 ms |
| Wheelspin | Pulse | 20 Hz | 0.6 | 0.7 | 0.4 | 18 ms | 100 ms | |

Lock is felt from a braking slip of 0.3 and is full at 0.8; wheelspin from 0.2, full at 0.6. Slip effects fade out between 10 and 20 km/h.

## Still open

- **Wheel lock's other values** (catch, let go, share caught) are the preset's; only the style and rate were chosen in ACE.
- **Pulses depend on the unofficial mode `0x01`,** which Sony could change.
- **Launches:** whether slip below 10 km/h is usable.
- **Full press:** the ABS pulse eases from about 88% of the brake travel, because the weight there passes the catch force (see "At full press"). Any change goes at 100% only, much later.
