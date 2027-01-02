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

# Issue #15: without the force mode

For [issue #15](https://github.com/benhigham/ace-dualsense-feedback/issues/15). **Resolved.** Same controller (firmware 0630, USB), bench only. Raw results: the readback sequence run twice (hands off, then triggers held lightly) and notes on each fallback preset.

## What the controller reports

| Sent | Effect (byte 48) | Felt, trigger held |
| --- | --- | --- |
| Off `0x05` | 0 | No weight |
| Zero `0x00` | 0 | No weight |
| Held weight `0x21` | 1 | Weight |
| Force mode `0x01` | **0** | Weight |
| Force mode pulsing `0x01` | **0** | Weight, pulsing |
| Unknown `0x07` | **0**, from 1 after held weight | No weight: the previous weight is gone |
| Vibration `0x26` | 3 | Vibration |

- **`0x01` reads as off**, as documented. Nothing in byte 48 says it is running.
- **An unknown mode is treated as Off, not ignored.** After held weight, `0x07` drops the effect to 0 and the weight goes. So "`0x01` running" and "`0x01` not understood" read the same. The research's "stays at 1, so ignored" outcome doesn't happen.
- **The status nibble (bytes 42/43) says nothing useful.** It read 1 for Off, held weight, `0x01` and `0x07` alike, hands off or held. Hands off, it read 0 after vibration until the next held weight.
- **Wobble is the only positive signal.** With a finger on the trigger, `0x01` pulsing at 8 Hz (strength 0.6, letting go to a fifth) moved it 12-15 of 255 in half a second. Held weight or still `0x01`: 1-2. Vibration also wobbles (27-35), so wobble proves the trigger is moving, not which mode moved it. Hands off, nothing wobbles.
- **A firmware that dropped `0x01` would probably behave like `0x07`** (inferred): each event would make the trigger go slack. That would be felt, not silent.

## Official-only fallbacks

| Preset | Felt |
| --- | --- |
| Vibration (`0x26` for the event) | No weight, more aggressive movement than pulsed weight |
| Gaps of Off (15 ms per beat) | Like vibration on the brake. Not felt on the throttle: the weight drops away, though the controller is heard working. Wheelspin only came through above 90% |
| Vibration bursts (20 ms of 60 Hz per beat) | **Keeps the weight.** Closest to pulsed weight, but subtler: it taps the finger "like knocking on a door rather than pushing on it" |
| Power pulses (byte 37, 8 of 10, half of each beat) | **Nothing felt** on any event |
| ABS in the grips | Viable for ABS and doesn't interrupt the trigger travel, but would get muddied with surface feedback in the grips (kerbs, grass, gravel) |

Per event:

- **ABS:** bursts. Vibration is too aggressive.
- **TC:** bursts. Vibration was OK but slightly too aggressive, since the weight drops away.
- **Wheel lock:** vibration, with bursts close. Vibration gives a better sense of the wall and a more dramatic arrival at lock; bursts keep the weight, which makes modulating easier.
- **Wheelspin:** vibration. Bursts feel good as an escalation of TC but may be too subtle; vibration gives a better gradient and a more dramatic weight drop.

This matches issue #9: vibration suits events to avoid, and pulses or weight-keeping beats suit events that help.

## Chosen

- **Fallback, per event:** ABS and TC as vibration bursts over the held curve; wheel lock and wheelspin as vibration. No grips, no gaps of Off, no power pulses.
- **No automatic switch.** Default to `0x01` pulses. The readback can only prove the path (a `0x21` reads 1 and our timestamp comes back), not the mode. A setting chooses pulses or official only, and a guided trigger test (hold the trigger; the app pulses and looks for wobble) is the only proof. It offers the switch if no wobble is seen.

## Still open

- **Fallback values are untuned:** bursts are 20 ms of 60 Hz at full strength; vibration is 0.9 flat along the travel. Not driven in ACE.
- **The trigger test's threshold:** measured only at 8 Hz with a deep let-go. Noise was 1-2 with weight, but up to 11 with no weight while the hand settled.

# Issue #18: the rev limiter

For [issue #18](https://github.com/benhigham/ace-dualsense-feedback/issues/18). **Resolved.** Same controller (firmware 0630, USB), on the bench, then in live ACE in a variety of petrol cars.

## What ACE does at the limiter

From the 0.10.1 recordings, before any feel testing:

- **Rpm bounces just under the redline.** While the engine is held on the limiter, rpm moves between about 100 below `currentMaxRpm` and 40 above it. It never sits still.
- **Each car has its own rate:** about 16 cuts a second in the i30 N, about 35 in the AMG GT2.
- **ACE's limiter flag is too early to use.** It comes on 300 rpm below the redline, before the engine cuts.

## Shape

- **"Follows the engine cut" is preferred:** the weight catches each time the engine cuts (rpm within 30 of the redline), so the rate is the car's own. It worked at both 16 Hz and 35 Hz on the bench, and across a variety of cars in ACE. The page's **Engine cutting** matched what was seen in the game.
- **The defaults fade in well:** felt from 180 rpm below the redline, full from 35 below, with a 30 ms fade in and 100 ms fade out.
- **Like every pulse, it's subtler at full throttle** (see "At full press"). The maintainer accepted that because it keeps the weight.

## Alongside TC and wheelspin

- **The limiter could be told apart, and "the stronger one wins" works best** (the same rule as the other events).
- **Vibration bursts cut through TC and wheelspin best.** They feel more urgent and different from the traction pulses, and can be felt even at 100%. But they take too much weight out of the trigger, because each burst replaces the held weight with vibration.

## Without the force mode

- **Bursts beat plain vibration "by a long way".** Bursts on the engine cut (official modes only: the held weight, with a 60 Hz burst at full strength on each cut, lasting at least 15 ms) were close enough to the first choice that it was hard to pick.

## Chosen

- **Primary:** pulses that follow the engine cut, using the unofficial force mode. Catch 0.78, weight let go 0.8, fade in 30 ms, fade out 100 ms.
- **Fallback:** a vibration burst on each engine cut, over the held weight. 60 Hz, full strength, at least 15 ms.
- **Players choose between them.** It was hard to pick a favourite, so the limiter's style is a setting.
- **Where it starts:** felt from 180 rpm below `currentMaxRpm`, full from 35 below. An "engine cut" is rpm within 30 of `currentMaxRpm`. Only while the throttle is pressed, and never in an electric car (`engine_type` 1).
- **The lightbar's limiter flash starts at the engine cut too,** so the trigger and the lightbar agree.

## Still open

- **Burst values at fast rates:** at 35 Hz the cut lasts about 12 ms, shorter than one cycle of 60 Hz. The 15 ms minimum covers it on the bench; not tuned further.
- **Google Drive flagged the cross-compiled `trigger-feel.exe` as a virus.** It was unsigned, with no version details. It's almost certainly a false positive, but v1's exe may meet the same thing.

# Issue #101: subtler trigger effects

For [issue #101](https://github.com/benhigham/ace-dualsense-feedback/issues/101). Same controller, on the bench, then the best two in live ACE.

## Session 1: a good Subtle

Seven blind versions of every effect, at Standard resistance. The ratings are in [the maintainer's comment](https://github.com/benhigham/ace-dualsense-feedback/issues/101#issuecomment-8139615643).

| Version | Result |
| --- | --- |
| Gentle push: a quarter of the push, lets go fully | **Chosen as Subtle.** The pick for wheel lock and TC, and preferred in ACE |
| Standard | Kept as Standard. Too aggressive in ACE for a subtle setting |
| Shorter gaps: lets go for half as long | Good part-way, but "crunchy" near full press on ABS and TC |
| Shorter pushes: half as long | Clear, but "tappy" on wheel lock |
| Softer 75%, softer 50%, and the mix (75% as strong, pushes 75% as long) | Strange or muddy, so not tried further |

- **An effect has to let go as far as Standard does.** Every version that did was usable, and every one that let go less was rejected. How hard it pushes matters much less.
- **The size of the swing isn't what counts.** With TC part-way, softer 75% goes from 51 to 129 and the gentle push from 37 to 105. The gentle push swings less, but was the pick.
- **At full press, the gentle push is the same as Standard,** except on the limiter, because the resistance there is already at or above the pulse force.
- **ABS trails off from about 85% of the travel.** The resistance passes the pulse force at about 88%, so only the letting go is left.
- **The limiter's versions couldn't be told apart.** Three of them are identical, because it has no duty cycle.
- **Single ratings are rough.** TC was rated weak in one version and clear in another at full press, where both send the same forces.

## Session 2: Light resistance, and near full press

Two blind trials, on the bench and then in ACE. The ratings are in [the maintainer's comment](https://github.com/benhigham/ace-dualsense-feedback/issues/101#issuecomment-8213812979).

| Light resistance with | Result |
| --- | --- |
| The Light preset's pushes, letting go as far as Standard | **Chosen.** The favourite in ACE |
| Subtle's effects: a quarter of Standard's push | **Chosen as Light's Subtle, except for TC,** which was muddy |
| Standard's effects | Mostly clear or too much, so it's where Light's Strong starts |
| The Light preset as it was, letting go less | ABS and TC muddy and wheel lock weak at full press. Only wheelspin was liked |
| A quarter of the push, letting go further than Standard | ABS too much. Others got stronger towards full press |

| ABS and wheel lock at Standard resistance | Result |
| --- | --- |
| Lets go 92% at full press, rising from the wall | **Chosen for both.** The favourite in ACE, and "more integrated" than the others |
| Lets go completely at full press, rising from the wall | Quite good, and the bench pick for wheel lock |
| Balanced as it was | Fades towards 90%, with problems above that |
| Lets go 95% everywhere | Too strong |

- **The effects do need to change with the resistance,** but only in how hard they push.
- **There's a slight dip at 80-85% of the travel.** It was noted on one version, but three of them are identical there. The push has nearly run out by the wall, and the letting go only deepens after it.
- **No Firm resistance.** The ratings leaned towards too much, and the brake has no force left to add at the end.

## Session 3: Strong, and a Subtle for TC at Light resistance

Two blind trials, on the bench and then in ACE. The ratings are in [the maintainer's comment](https://github.com/benhigham/ace-dualsense-feedback/issues/101#issuecomment-8309399885).

| Strong, at Standard resistance | Result |
| --- | --- |
| Lets go further | **Chosen.** The clear favourite in ACE |
| Harder pushes and lets go further | The bench pick for wheel lock, TC and wheelspin, and smoother than the one above |
| Both, half as much | Clear, but not the favourite of any effect |
| Harder pushes | Weak for ABS at full press, and for TC and the limiter. TC and wheelspin fade out above 90-95% |
| Standard | TC and the limiter were weak next to the others |

| TC at Light resistance | Result |
| --- | --- |
| Half of the push, lets go 70% | **Chosen as Subtle.** The clear favourite in ACE |
| Light's Standard from session 2, and three quarters of its push | Clear, but "holds a fair bit of resistance in the trigger" |
| The full push, for 70% as long | Clear |
| Session 2's muddy one again | Subtle but clear this time |

- **Letting go is what's felt, in all three sessions.** So softer pushes make an effect subtler, and letting go further makes it stronger. Harder pushes do little.
- **Bench ratings drift.** The same TC was muddy in session 2 and subtle but clear in session 3.
- **TC's Standard at Light resistance now lets go 70% too.** At 60% it would let go less than its own Subtle.

## Still open

- **Not felt yet,** and to be checked in the app: at Light resistance, TC at Standard and every effect at Strong. Also Subtle with the new depth near full press.
- **TC at Standard resistance** was weak at full press in sessions 1 and 3. Letting go 70% there too is the obvious thing to try if it's still weak in the app.
