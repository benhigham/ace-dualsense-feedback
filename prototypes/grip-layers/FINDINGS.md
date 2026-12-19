# Findings: engine layer, and separate front and rear slides

For [issue #19](https://github.com/benhigham/ace-dualsense-feedback/issues/19). **Resolved: both are in v1.** The engine is felt only as it builds towards the redline, very quietly. Front and rear slides replace the single slide effect.

**Setup:** the maintainer's DualSense on USB and the Windows PC, 19 December 2026. Felt on made-up events and recorded drives, then driving ACE.

## Engine

- **Build to the redline won,** at a level of 0.03 (it started at 0.16). It is silent below 75% of the redline, then grows.
- **It doesn't repeat the shift lights or the limiter pulse.** It comes before them: "it's nice to feel the rhythm of the car before it's urgent that we shift gears", the same way the edge of grip is felt before going over it.
- **Having an engine beat having none** in all six blind comparisons, one vote each. Those compared the always-on hum with no engine. Build was then chosen over hum and growl without a blind comparison.
- **It gives way** to kerbs, slides, shifts and hits by 80%. Electric cars get none.

## Slides

- **Front and rear were told apart 11 times out of 11,** blind, over road texture.
- **Separate beat single** in all five blind comparisons on recorded drives, one vote each.
- **It helps while driving:** "it helps you sync up to everything you're seeing and hearing".
- **Front:** a thin, fast buzz (170 Hz, chattering at 32 Hz). **Rear:** slow, heavy lurches (58 Hz, at 9 Hz). Both kept their starting values.

## Telling front from rear in ACE's telemetry

From the [real recordings](https://github.com/benhigham/ace-dualsense-feedback/releases/tag/recordings-ace-0.10.1), all five cars:

- **The signal is each axle's `slipAngle`,** taking the smaller of its two wheels. It is close to 0 on straights. Slip ratio isn't used: the triggers carry wheelspin and locking.
- **The grip limit differs by car:** about 4.5° (AMG), 5.5° (i30 N, RS 3 and Caterham) and 7.5° (Junior).
- **On a gamepad the fronts rarely go far past it,** probably because ACE limits the steering. So the front effect has to start below the limit: from 80%, full at 115%. Rear slides go much further: from 80%, full at 200%.
- **The app can learn the limit,** with no per-car data. It tracks the front slip angle that is passed 8% of the time in corners above 0.5 g, leaving out oversteer. Starting from 5.5° it settled within about 0.6° of each car's value after a minute of cornering. Over longer drives it wandered by up to about 1.2° either way. Driving ACE, it read 4.6°.
- **The single effect misses mild understeer.** Over 22 s of a normal AMG lap it was felt for 0.8 s, and the front slide for 5.8 s.

## Settings the maintainer ended on

Master 0.80, engine 0.03, front slide 0.45, rear slide 0.80, kerb 1.00 (was 0.80), road 0.50 (was 0.25), shift 0.90, collision 1.00. Kerbs and road went up "to make them more pronounced". With these, everything was "layering nicely".

## Left open

- **Grass and gravel don't feel aggressive enough.**
- **Learning the limit:** tested on one player's driving, on a gamepad. A slow driver, or a wheel, may teach it the wrong value. Whether to remember it for each car is undecided.
- **The rumble versions** of front (light motor) and rear (heavy motor) weren't tried. There is no engine in rumble.
