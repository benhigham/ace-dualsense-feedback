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

**Adaptive trigger**:
The motorised L2 or R2 trigger on a DualSense, whose resistance and vibration can be controlled.
_Avoid_: Haptic trigger, impulse trigger

**Lightbar**:
The colour light around the DualSense touchpad.
_Avoid_: LED, RPM lights

**Haptics**:
Detailed waveforms played through the left and right actuators in the DualSense grips, so different sensations can have different textures. **Adaptive triggers** are separate.
_Avoid_: Vibration, rumble

**Rumble**:
The simpler grip feedback that sets only two motor strengths. The fallback if **haptics** prove not worth it.
_Avoid_: Haptics, vibration
