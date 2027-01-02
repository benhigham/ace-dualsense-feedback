# ACE DualSense Feedback

Turns live driving data from Assetto Corsa EVO into physical and visual feedback on a DualSense controller.

## Language

**ACE**:
Assetto Corsa EVO, the only game this project supports.
_Avoid_: AC, AC Evo, Assetto Corsa (the 2014 original is a different game)

**Companion app**:
The program this project delivers. It runs alongside **ACE** and never modifies the game's files.
_Avoid_: Mod, plugin

**Telemetry**:
The live car and session data that **ACE** publishes while driving.
_Avoid_: Game data, shared memory

**Recording**:
A saved file of **telemetry** from one drive.
_Avoid_: Capture, log, replay

**Playback**:
Feeding a **recording** into the **companion app** as if **ACE** were running.
_Avoid_: Replay, simulation

**Replay**:
**ACE**'s own feature for watching a past drive in the game. Not the **playback** of a **recording**.
_Avoid_: Playback

**Event**:
Something happening to the car that the driver should feel, such as ABS working, a wheel locking, a kerb or a gear change.
_Avoid_: Effect, trigger (as a verb)

**Effect**:
The feedback that conveys an **event** or the car's state on one **output**.
_Avoid_: Event, feature

**Output**:
One of the four places an **effect** can appear: the **brake trigger**, the **throttle trigger**, the **lightbar** or the grips.
_Avoid_: Channel, device

**Connection**:
How the **companion app** reaches the controller: direct USB in v1, perhaps DSX later. Each connection can produce some **effects** and not others, so the app picks fallbacks to suit it.
_Avoid_: Backend, driver, device

**Aid**:
ABS, traction control (TC) or stability control (ESC): a car system that may be fitted or not, switched on or off, and adjusted.
_Avoid_: Assist (ACE uses that word for driving help such as auto-braking)

**Adaptive trigger**:
The motorised L2 or R2 trigger on a DualSense, whose resistance and vibration can be controlled.
_Avoid_: Haptic trigger, impulse trigger

**Brake trigger**:
The left **adaptive trigger** (L2), which controls the brake.
_Avoid_: L2 (outside hardware detail)

**Throttle trigger**:
The right **adaptive trigger** (R2), which controls the throttle.
_Avoid_: R2 (outside hardware detail), gas trigger

**Resistance**:
How hard an **adaptive trigger** pushes back all the time while driving, shaped by a curve along its travel.
_Avoid_: Weight (the old term, still used in closed tickets and prototypes; drivers take it to mean the car's), load, stiffness

**Wall**:
The point in an **adaptive trigger**'s travel where its **resistance** gets firmer.
_Avoid_: Stop, bite point

**Pulse**:
An **effect** that repeatedly pushes back harder and then lets go, so the trigger keeps its **resistance** under the finger.
_Avoid_: Vibration (the trigger's official vibration mode, which leaves it loose)

**Burst**:
An **effect** made of short vibrations with the trigger's **resistance** still there between them.
_Avoid_: Buzz, rattle

**Force mode**:
The trigger mode that makes a **pulse** possible. Sony doesn't document it, so the app has to work without it.
_Avoid_: Unofficial mode, detailed pulses

**Resistance drop**:
An **effect** in which a trigger loses some or all of its **resistance** for as long as the **event** lasts, as if the tyre had let go.
_Avoid_: Weight drop (the old term), slack, falls away, release (the end of any effect)

**Shift lights**:
The **lightbar**'s display of engine speed against the car's redline, flashing at the **shift point** and on the **limiter**.
_Avoid_: RPM lights, rev lights

**Shift point**:
The rpm at which a car wants the next gear. It differs by car, and the app learns it from **ACE**'s shift-up flag, which skips one gear in every petrol car.
_Avoid_: Redline, limiter

**Limiter**:
The engine cutting power at the redline, so rpm bounces just under `currentMaxRpm`, many times a second. An **engine cut** is each time rpm comes within 30 of `currentMaxRpm`, or goes above it. The app finds it from rpm, never from ACE's limiter flag, which comes on 300 rpm early.
_Avoid_: Rev limiter flag (ACE's field), redline (the rpm itself)

**Wheel lock**:
A wheel turning much slower than the car is moving under braking, up to stopping completely. It can happen in any car, with or without ABS, and is felt on the **brake trigger**.
_Avoid_: Lock-up, skid, ABS (the **aid** that prevents it)

**Wheelspin**:
A wheel turning much faster than the car is moving on the throttle, including from a standstill. It can happen in any car, with or without TC, and is felt on the **throttle trigger**.
_Avoid_: Traction loss, burnout, TC (the **aid** that limits it)

**Engine build**:
The quiet grip **effect** that starts at high revs and grows towards the redline, so the driver feels a gear change coming before the **shift lights** and the **limiter** make it urgent.
_Avoid_: Engine layer, engine hum, engine note

**Grip limit**:
The slip angle at which the car's tyres grip most. It differs by car, and slides are measured against it.
_Avoid_: Threshold, peak slip, traction limit

**Understeer**:
The front tyres nearing or passing the **grip limit**, so the car turns less than the driver asks. It can happen at the same time as **oversteer**.
_Avoid_: Front slide (the old term), scrub

**Oversteer**:
The rear tyres nearing or passing the **grip limit**, so the back of the car steps out.
_Avoid_: Rear slide (the old term), drift

**Off track**:
Wheels on grass or gravel, which **ACE**'s **telemetry** can't tell apart, so they share one **effect**. Kerbs and paved run-off are not off track.
_Avoid_: Grass, rough ground, track limits (a rule, not a surface)

**Lightbar**:
The colour light around the DualSense touchpad.
_Avoid_: LED, RPM lights

**Haptics**:
Detailed waveforms played through the left and right actuators in the DualSense grips, so different sensations can have different textures. **Adaptive triggers** are separate.
_Avoid_: Vibration, rumble

**Rumble**:
The simpler grip feedback that sets only two motor strengths. The fallback when **haptics** can't be used.
_Avoid_: Haptics, vibration

**Preset**:
A complete composition of how the feedback feels on every **output**, like a car setup for the controller, with its own tuned values for every step of each **level**. No preset is the reference the others are measured from.
_Avoid_: Profile (suggests per-car), setup (the car's), config

**Style**:
The way an **effect** expresses its **event**, such as **pulse**, **burst**, vibration or **resistance drop**. Some effects offer a choice.
_Avoid_: Mode, type

**Level**:
The player's own choice of how strong one part of the feedback is, from a few named steps that each **preset** tunes. It stays the same when the preset changes. There are five: brake resistance, throttle resistance, trigger effects, **haptics** (or **rumble**) and **shift lights**.
_Avoid_: Gain (the old term, for a percentage that scaled the preset's values), strength, master, volume

**Feel**:
One set of values for every **output**: what a **preset** gives for the steps that the player has chosen.
_Avoid_: Composition, tuning

**Custom**:
What a **level** is set to once the player has changed any of the values behind it. Each **preset** has its own, and only the player ever changes it.
_Avoid_: Modified, advanced, manual

**App settings**:
Choices that suit the player's PC and controller rather than how the feedback feels, such as **haptics** or **rumble**. They stay the same when the **preset** changes.
_Avoid_: Setup (the car's), preferences

**Scenario**:
A few seconds of driving, trimmed and cleaned from a **recording**, that a player can feel without **ACE** to judge how a **preset**'s **effects** work together.
_Avoid_: Demo, recording (the untouched original)

**Test drive**:
The part of the app where a player feels a **scenario** and sees every **output** respond.
_Avoid_: Try it, simulation, playback (of a whole **recording**)

**Driving**:
The state in which **ACE** is live and its **telemetry** is fresh and trusted, so every **effect** runs.
_Avoid_: Live (ACE's live status also covers **Resuming**), in session

**Resuming**:
The state when **ACE** says it's live but its **telemetry** isn't fresh, mostly just after a pause ends, while the values fade back in. It also covers short stalls, and lasts at most 3 seconds. Only **resistance** is held.
_Avoid_: Unpausing, blending

**Idle**:
The state whenever the player isn't **Driving** or **Resuming**: paused, in a menu, watching a **replay**, or with **ACE** closed or hung. **Resistance** eases off as it starts, and no **effects** run, unless the player is testing one or playing a **scenario**.
_Avoid_: Not driving, stopped, paused

**Unrecognised telemetry**:
**Telemetry** that fails the **companion app**'s checks, usually because an **ACE** update changed its layout. It keeps the app **Idle** until ACE restarts.
_Avoid_: Corrupt, invalid, broken telemetry
