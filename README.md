# ACE DualSense Feedback

DualSense adaptive triggers and telemetry-driven haptic feedback for Assetto Corsa Evo.

It's at an early stage: it reads live telemetry from ACE, or plays recordings of real drives, and shows the status in a small window and a tray icon. It doesn't drive a controller yet.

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

The live telemetry tests run only on Windows, against a fake ACE. Close the real one first. CI runs them too.

**Follow ACE live (Windows):**

```sh
cargo run
```

Start it before or after ACE. A small window shows the status. Closing it hides it, and the app keeps running: the tray icon shows the status, and its menu opens the window again or quits. If there's no tray icon, closing the window quits. The terminal also shows each change of state with its time.

**Check how well the loop kept time:** after each drive, including when you pause, it also prints a line like this:

```text
Drive lasted 600.0 s: 149988 steps, longest gap 5.1 ms, 0 late, 199940 physics frames read
```

Steps should be about 4 ms apart. A step is late if it comes 8 ms or more after the one before, so at least one was missed. ACE writes about 333 physics frames a second.

**Record a drive for a bug report:** turn on "Record a drive" in the window, drive, then choose "Save recording". It saves the last 2 minutes to `%AppData%\ACE DualSense Feedback` (`~/.local/share/ACE DualSense Feedback` on Linux), where the app's settings are too. The driver's name and all car IDs are blanked before anything is kept, and it won't save if the player's car ID is anywhere else. The app won't save telemetry it doesn't recognise, because the name could be somewhere else in it. For the same reason, on an ACE version it hasn't been tested with, you have to drive for a moment before you can save.

**Play a recording:**

```sh
cargo run -- --play recordings/amg-collision-light-20261214-183145.acetrec --to capture --speed max
```

This prints each change of state with its time. `--to capture` keeps the controller frames in memory instead of sending them to a controller. `--speed 1` plays in real time and shows the status in the window (and in the tray, on Windows), and the app ends when the recording does. You can record during playback too. On Linux there's no tray icon, so closing the window quits. `--speed max` has no window. The [recordings' release](https://github.com/benhigham/ace-dualsense-feedback/releases/tag/recordings-ace-0.10.1) says what each one covers.

Each [CI run](https://github.com/benhigham/ace-dualsense-feedback/actions/workflows/ci.yml) keeps a Windows build of the app as a download.
