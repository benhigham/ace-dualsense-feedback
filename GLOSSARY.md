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
ABS, traction control (TC) or stability control (ESC): a car system that may be fitted or not, switched on or off, and set to a level.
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

**Weight**:
The resistance an **adaptive trigger** always holds while driving, shaped by a curve along its travel.
_Avoid_: Load, force, stiffness

**Pulse**:
An **effect** that repeatedly catches and lets go of a trigger's **weight**, so the weight stays under the finger.
_Avoid_: Vibration (the trigger's official vibration mode, which leaves it slack)

**Weight drop**:
An **effect** in which a trigger loses some or all of its **weight** for as long as the **event** lasts, as if the tyre had let go.
_Avoid_: Slack, falls away, release

**Shift lights**:
The **lightbar**'s display of engine speed against the car's redline, flashing at the **shift point** and on the **limiter**.
_Avoid_: RPM lights, rev lights

**Shift point**:
The rpm at which a car wants the next gear. It differs by car, and the app learns it from **ACE**'s shift-up flag, which skips one gear in every petrol car.
_Avoid_: Redline, limiter

**Limiter**:
The engine cutting power at the redline, so rpm bounces just under `currentMaxRpm`, many times a second. Each drop is an **engine cut**. The app finds it from rpm, never from ACE's limiter flag, which comes on 300 rpm early.
_Avoid_: Rev limiter flag (ACE's field), redline (the rpm itself)

**Engine build**:
The quiet grip **effect** that starts at high revs and grows towards the redline, so the driver feels a gear change coming before the **shift lights** and the **limiter** make it urgent.
_Avoid_: Engine layer, engine hum, engine note

**Grip limit**:
The slip angle at which the car's tyres grip most. It differs by car, and slides are measured against it.
_Avoid_: Threshold, peak slip, traction limit

**Front slide**:
The front tyres nearing or passing the **grip limit**, so the car turns less than the driver asks (understeer).
_Avoid_: Scrub, slide (on its own)

**Rear slide**:
The rear tyres nearing or passing the **grip limit**, so the back of the car steps out (oversteer).
_Avoid_: Drift, slide (on its own)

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
A complete composition of how the feedback feels on every **output**, like a car setup for the controller. No preset is the reference the others are measured from.
_Avoid_: Profile (suggests per-car), setup (the car's), config

**Style**:
The way an **effect** expresses its **event**, such as **pulse**, vibration or **weight drop**. Some effects offer a choice.
_Avoid_: Mode, type

**Gain**:
The player's own overall level for one part of the feedback, applied on top of whichever **preset** is loaded, like a sim's force feedback gain.
_Avoid_: Strength, master, volume

**App settings**:
Choices that suit the player's PC and controller rather than how the feedback feels, such as **haptics** or **rumble**. They stay the same when the **preset** changes.
_Avoid_: Setup (the car's), preferences

**Scenario**:
A few seconds of driving, trimmed and cleaned from a **recording**, that a player can feel without **ACE** to judge how a **preset**'s **effects** work together.
_Avoid_: Demo, recording (the untouched original)

**Driving**:
The state in which **ACE** is live and its **telemetry** is fresh and trusted, so every **effect** runs.
_Avoid_: Live (ACE's live status also covers **Resuming**), in session

**Resuming**:
The state just after a pause ends, when **ACE** says it's live but the **telemetry** is still fading back in. Only **weight** is held.
_Avoid_: Unpausing, blending

**Idle**:
The state whenever the player isn't **Driving** or **Resuming**: paused, in a menu, watching a **replay**, or with **ACE** closed. No **effects** run, unless the player is testing one or playing a **scenario**.
_Avoid_: Not driving, stopped, paused

**Unrecognised telemetry**:
**Telemetry** that fails the **companion app**'s checks, usually because an **ACE** update changed its layout. It keeps the app **Idle** until ACE restarts.
_Avoid_: Corrupt, invalid, broken telemetry
