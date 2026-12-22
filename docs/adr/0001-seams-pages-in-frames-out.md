# Raw pages in, controller frames out, core with no I/O

The app splits into three parts: telemetry sources, a core with no I/O, and connections. Sources hand over ACE's raw shared-memory pages, plus the packet counter, a timestamp and whether the ACE process is alive. The core is stepped with an explicit time, `step(now, pages, positions, capabilities, settings)`, and returns one controller frame: a state for every output (a trigger's resistance curve, force, vibration or off; the lightbar colour; rumble strengths; the haptics scene). The positions are how far each trigger is pressed, because the force of a pulse or a resistance drop depends on it. They come from the connection, which reads the controller's input reports. ACE's own pedal values aren't the same, because ACE applies a curve and a dead zone, so they only stand in when a recording is played without a controller. Alongside the frame, `step` returns the status, such as Driving or Idle, because the window shows it. A connection (direct USB in v1) turns frames into bytes and declares what it can do: the unofficial force mode, haptics, rumble. The core picks fallbacks to match. We chose this so that playback of a recording, tests on Linux without the game or controller, Linux/Proton later and a DSX connection later all reuse the same core without a rewrite.

## Considered Options

- **Parsed telemetry across the input seam.** Rejected: recordings hold raw pages, so raw pages let playback exercise the parsing, the version and size checks and the Unrecognised path exactly as live ACE does. Linux/Proton only needs something that produces pages.
- **Driving events across the output seam** ("ABS at 0.7"). Rejected: every connection would reimplement the feel. Pulses are computed in the core instead, and the connection receives "force 0.62 now" on each frame.
- **Raw report bytes across the output seam.** Rejected: that would shut out DSX, which takes triggers, lights and rumble at a higher level and can't play our haptic waveforms.

## Consequences

- **DSX fits behind the same seam** as a connection without the force mode or haptics. It doesn't hold back direct USB, because the fallbacks it needs (vibration in place of pulses, rumble in place of haptics) exist anyway.
- **Device rules live in the connection:** write the held curve only on change, rewrite the force on every report, refresh rumble before it times out, carry the full grip state in every report, and check the timestamp echo for other writers. Releasing the controller is a standalone function, so a watchdog process can call it without the core.
- **Report encoding and the haptics synthesiser are platform-free,** so they're tested on Linux next to the core. Only shared memory, the process watch, HID, WASAPI and the tray icon are Windows-only. The window builds on Linux too, so it can be worked on with playback.
- **The core sees only the latest pages at each step,** live or in playback, so no effect may depend on a single physics frame.
