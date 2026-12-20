# ACE DualSense Feedback

DualSense adaptive triggers and telemetry-driven haptic feedback for Assetto Corsa Evo.

It's at an early stage: it plays recordings of real drives, but doesn't read live telemetry or drive a controller yet.

## Development

You need [rustup](https://rustup.rs), which installs the right version of Rust by itself. Playback works on Linux too, so you can do most work without Windows, ACE or a controller.

**Build:**

```sh
cargo build
```

**Test:** the tests play 24 recordings of real drives, so fetch them first (about 960 MB, on Windows use Git Bash). Running it again only downloads what's missing or damaged.

```sh
scripts/fetch-recordings.sh
cargo test
```

**Play a recording:**

```sh
cargo run -- --play recordings/amg-collision-light-20261214-183145.acetrec --to capture --speed max
```

This prints each change of state with its time. `--to capture` keeps the controller frames in memory instead of sending them to a controller, and `--speed 1` plays in real time. The [recordings' release](https://github.com/benhigham/ace-dualsense-feedback/releases/tag/recordings-ace-0.10.1) says what each one covers.

Each [CI run](https://github.com/benhigham/ace-dualsense-feedback/actions/workflows/ci.yml) keeps a Windows build of the app as a download.
