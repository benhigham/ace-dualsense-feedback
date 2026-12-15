# Findings: what the triggers should feel like

For [issue #9](https://github.com/benhigham/ace-dualsense-feedback/issues/9). **In progress:** these are bench results only. Live ACE hasn't been tried yet.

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
- **Where the subtlety comes from:** a catch rises to a fixed force. Once the resting weight is above that force, the catch adds nothing and the pulse only lets go. In Gamepad Assist that happens only in the last few percent of the wall. In "Held weight, pulsed events" (catch 0.85) it spread over the last tenth of the brake travel, and felt like a step back.

## Held curve steps

- **The held curve's steps are felt as events.** The controller holds 10 zones of 8 strengths each. Crossing into a new zone feels as if something has happened to the car. The hardware can't make it smoother. Only the app-updated force, with 255 steps, gives a smooth gradient.

## Weight falling away

- **Not felt at full press.** In a full-throttle launch in ACE, wheelspin set to "weight falls away" was felt as nothing; set to "pulses of weight" it was felt. The app did send the drop (throttle force 153 down to 73 of 255). The trigger is against its end stop, so less weight can't move the finger further. A pulse is felt because the weight returns on each beat and pushes the finger back up.
- **So falling away only suits events where the pedal is part-way down,** such as wheel lock under braking.

## Launches

- **The start of a launch gets no wheelspin feedback.** Slip effects fade out below 20 km/h and are silent below 10 km/h, because slip values blow up at low speed. That's where the tyres screech most. Whether ACE's slip is usable that slow is untested.

## Still to settle

Weight in normal driving (held curve against app force), wheel lock, TC and wheelspin on their own and together, fades, and everything in live ACE.
