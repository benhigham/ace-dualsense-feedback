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

- **Gamepad Assist's events are subtler at full press,** and the maintainer prefers that. The ACC-style vibration grows with travel and keeps hammering at 100%.
- **The reasoning:** at 100% throttle the driver means it, and wants to know about wheelspin, but doesn't need an aggressive reminder.

## Still to settle

Weight in normal driving (held curve against app force), wheel lock, TC and wheelspin on their own and together, fades, and everything in live ACE.
