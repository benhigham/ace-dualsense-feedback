# Findings: sharing the controller with ACE

Answers [issue #8](https://github.com/benhigham/ace-dualsense-feedback/issues/8), 15 December 2026.

**Setup:** ACE 0.10.1 on Windows 11, DualSense firmware 0630 over USB, Steam Input on, DSX and Race Element closed. XboxService, GameInputRedistService, HidHide and ViGEmBus were running throughout. Raw logs are in [results](results).

## Short answer

Our app can share the real controller with ACE: no virtual pad, no driver. The triggers are ours alone. The grips are not: any report we send stops the rumble Steam is playing for ACE. With ACE's **Vibrations** and **Rumble Effects** sliders at 0, Steam sends nothing, and the grips are ours too.

## Triggers

- **They hold.** A trigger effect written once stayed active in 100% of input reports for 228 s and 140 s, through ACE starting, driving, the Steam overlay, alt-tabbing and quitting.
- **Nothing else wrote trigger effects.** Steam, the Xbox services and Game Bar never reset them. The firmware 06.41 report blaming Windows' Xbox services didn't reproduce here.
- **About 15 ms** from sending an effect to the controller reporting it active (median 14.9 ms, worst 15.8 ms, 60 writes).

## Lightbar

Steam set it blue once, as ACE launched, and never wrote again. Setting our colour again after that should stick, but this is **untested**.

## Rumble

| Measurement | Result |
| --- | --- |
| A report from us without rumble flags | Stops rumble at once. True of trigger-only, lightbar-only and empty reports, and of the `0C/04` and `0D/00` variants. SDL and DSZ were right; HorizonHaptics was wrong |
| Rumble sent once and never refreshed | Stops by itself after about 5.5 s |
| Steam, while ACE rumbles at 100% | Resends rumble about every 52 ms (19 a second) |
| Gap after one of our writes | 16 to 72 ms until Steam's next write. Not noticed at one write a second |
| 60 or 250 of our writes a second | ACE's rumble gone completely |
| ACE sliders at 0 | Steam wrote nothing during the test. Our own rumble, sent with every trigger update, stayed steady at every rate |
| Steam, idle overnight with no game | One write in about 15.5 hours |

**Decision:** the app owns the grips. Players set both ACE vibration sliders to 0, and every report the app sends carries its own grip state. Rumble must be refreshed at least every few seconds or it stops.

Eight writes from another program appeared about 7 s after the second rumble test, with the sliders still at 0. Their cause is **unknown**.

## Input

- **No input reports lost:** 250 a second with no gaps, whether we wrote nothing or 250 times a second.
- **ACE sees the pedals as fast as we do.** Its `gas` and `brake` reached full and zero within one input report of the controller's own values (median 2 ms earlier than our reader saw them, 300 transitions). Writing at any rate made no difference.
- **ACE applies a curve and a dead zone,** at its default settings: a trigger 26% down gave 5% brake, 73% gave 60%. The app can read the real position from the controller.
- The maintainer noticed no missed or delayed input.

## Spotting another writer

- **Signature:** the controller echoes the timestamp field of the last output report. Writing our own tag there spots every foreign write that follows ours. It caught 5 of 5 simulated replacements, and about 232 of Steam's writes in 12 s. The last tag survives our program restarting.
- **Active effect:** input byte 48 reported each mode correctly (weight 1, click 2, vibration 3), and caught 3 of 3 effects replaced by another writer.

## Exit and crashes

| How the program ended | Triggers |
| --- | --- |
| Quit from the menu | Released |
| Window closed with the X | Released by the console close handler |
| Killed, no cleanup | Stayed stiff through driving, quitting ACE and quitting Steam. Only unplugging the controller released them |
| Killed, with a watchdog process | The watchdog released them 92 ms after the kill |

The watchdog is a copy of the program started with `--watchdog`, which waits for the main process to end and then sends trigger-off.
