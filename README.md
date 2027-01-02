# ACE DualSense Feedback

DualSense adaptive triggers and telemetry-driven haptic feedback for Assetto Corsa Evo.

It's at an early stage: it drives a DualSense connected via USB while ACE runs, or plays recordings of real drives, and shows the status in a small window and a tray icon. You choose there how the feedback feels. Only the triggers work so far: their resistance, ABS, wheel lock, TC, wheelspin and the limiter.

## Development

You need [rustup](https://rustup.rs), which installs the right version of Rust by itself. Live telemetry only works on Windows. Playback works on Linux too, so you can do most work without Windows, ACE or a controller.

**Build:**

```sh
cargo build
```

**Test:** the tests play 24 recordings of real drives, so fetch them first (about 960 MB, on Windows use Git Bash). Running it again only downloads what's missing or damaged.

```sh
scripts/fetch-recordings.sh
cargo test
```

The live tests run only on Windows, against a fake ACE and a fake controller. Close the real ACE first. CI runs them too.

**Drive with ACE (Windows):** connect a DualSense or DualSense Edge via USB, then:

```sh
cargo run
```

This runs the same program that players open, so it has no terminal of its own, but it prints in yours. Start it before or after ACE. A small window shows the status. Closing it hides it, and the app keeps running: the tray icon shows the status, and its menu opens the window again or quits. To have no tray icon, and have closing the window quit, choose the gear to open the app settings, and turn off "Keep running in the tray when I close the window". If there's no tray icon, closing the window always quits. The terminal also shows each change of state with its time. If the window can't open, a message box says why and the app ends.

**Choose how it feels:** the window has three levels. Brake and throttle resistance, Light or Standard, are how hard each trigger pushes back all the time. Light is easier on the hands. Trigger effects, from Off to Strong, are how noticeable ABS, wheel lock, TC, wheelspin and the limiter are, and they're matched to the resistance. A choice applies at once, also while you drive, and is remembered in `settings.json`, in the same folder as the log. If that file is damaged, the app goes back to Standard for what was lost, and the window says so.

Only one copy runs for each signed-in Windows user, so that two never fight over the controller. Opening the app again brings up the window of the copy that's running, even from the tray, and the new copy ends. The same goes for playback with `--to usb`. Playback with `--to capture` can run beside another copy, because it never uses a controller. Playback with `--to usb --speed max` has no window to bring up, so a copy opened meanwhile starts once it ends.

The app has the controller only while ACE runs. The triggers follow the car while you drive, and are off when you pause. When ACE closes, the app turns them off and then leaves the controller alone, so other games can use it. It lets go when you quit too, on Ctrl+C, and when Windows sleeps, shuts down or signs you out. After waking, it carries on by itself. You can connect or unplug it at any time. Without a controller, the status still works.

`cargo run` waits for the app. If you start the `.exe` from a terminal yourself, its output still goes there, but the terminal doesn't wait for a windowed program, so the prompt can come back before the output does. To make it wait, run it like this:

```powershell
# PowerShell
.\ace-dualsense-feedback.exe --play drive.acetrec | Out-Host
```

```bat
:: Command Prompt
start /b /wait "" ace-dualsense-feedback.exe --play drive.acetrec
```

Output sent to a file or another program works as usual. Closing the terminal still ends an app that was started from it, and so can Ctrl+C.

**If the app dies:** a trigger stays stiff until something turns it off, so a second copy of the app runs beside it, `ace-dualsense-feedback.exe --watchdog <pid>`. The app has one whenever it may use a controller, including for playback with `--to usb`. The watchdog waits for the app to end. If the app still had the controller, the watchdog releases it, and otherwise it writes nothing. Then it ends too. It has no window, tray icon or log. The app tells it which controller it has through a pipe, and Windows closes that when the app ends, so the process ID only shows which app a watchdog belongs to. Task Manager can end a program together with everything it started, so the app starts the watchdog through another copy, `--launch-watchdog <pid>`, which ends at once. If it can't start, the app says so in the terminal and the log, and carries on without it. If a trigger ever does stay stiff, unplug the controller and plug it back in.

**Find the log (Windows):** without `--play`, the app also keeps a log in `%AppData%\ACE DualSense Feedback\log.txt`. It has the app's version, when it started, each change of state, the timing after each drive, and any errors. You can attach it to a problem report: it has no names, car IDs or file paths in it. It holds at most 1 MB, and then becomes `log-old.txt`, replacing the last one.

**Check how well the loop kept time:** the app takes a step each time the controller reports, or on a timer if there isn't one. After each drive, including when you pause, it also prints and logs a line like this:

```text
Drive lasted 600.0 s: 149988 steps, longest gap 5.1 ms, 0 late, 199940 physics frames read
```

Steps should be about 4 ms apart. A step is late if it comes 8 ms or more after the one before, so at least one was missed. ACE writes about 333 physics frames a second.

**Record a drive for a bug report:** choose the gear in the window to open the app settings, and turn on "Record a drive". Drive, then choose "Save recording" there. It saves the last 2 minutes to `%AppData%\ACE DualSense Feedback` (`~/.local/share/ACE DualSense Feedback` on Linux), where the app's settings are too. The driver's name and all car IDs are blanked before anything is kept, and it won't save if the player's car ID is anywhere else. The app won't save telemetry it doesn't recognise, because the name could be somewhere else in it. For the same reason, on an ACE version it hasn't been tested with, you have to drive for a moment before you can save.

**Change a preset's values:** the built-in presets are JSON files in [`crates/app/presets`](crates/app/presets), which are built into the app. Each has its own resistance for Light and Standard, and its own pulses for every combination of a resistance step and an effects step. To leave an effect out, set its `on` to `false`, and it stays off at every step. Values that are missing from a preset file come from Balanced at the same steps. If you change Balanced at Standard, change the core's defaults to match. A test checks that they're the same.

**Play a recording:**

```sh
cargo run -- --play recordings/amg-collision-light-20261214-183145.acetrec --to capture --speed max
```

This prints each change of state with its time. `--to capture` keeps the controller frames in memory instead of sending them to a controller. `--speed 1` plays in real time and shows the status in the window (and in the tray, on Windows), and the app ends when the recording does. You can record during playback too. On Linux there's no tray icon, so closing the window quits. `--speed max` has no window. The [recordings' release](https://github.com/benhigham/ace-dualsense-feedback/releases/tag/recordings-ace-0.10.1) says what each one covers.

**Feel a recording (Windows):** connect a DualSense or DualSense Edge via USB, then:

```sh
cargo run -- --play recordings/amg-collision-light-20261214-183145.acetrec --to usb
```

Both triggers have resistance for as long as the recording is Driving or Resuming. It eases in and off over 0.3 s. The brake trigger pulses when ABS works or a wheel locks, and the throttle trigger when TC works or the wheels spin, each with its own rhythm. Pulses follow how far you press the trigger rather than the recording. If there are several controllers, it uses the first one it finds. The app releases the triggers when the recording ends, when you quit, and on Ctrl+C. To stop early, quit from the tray icon's menu, or close the window if there's no icon. It also releases them when Windows sleeps, and the rest of the recording then plays without the controller.

Each [CI run](https://github.com/benhigham/ace-dualsense-feedback/actions/workflows/ci.yml) keeps a Windows build of the app as a download.
