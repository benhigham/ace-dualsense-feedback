# Is Rust viable for the whole app?

Research for [issue #5](https://github.com/benhigham/ace-dualsense-feedback/issues/5). Versions and dates were checked on 2026-12-13.

## Recommendation

**Yes. Build the whole app in Rust.** Every need has a maintained crate or a direct Win32 call, and existing Rust projects already do each part. Nothing found pushes the project to another language.

The riskiest gap is not a Rust gap. **Full haptics over USB may be too slow.** The only project found that measured it reports about 90 ms from "play" to motion over USB, on both Windows and Linux, against 30 ms over Bluetooth ([ds5-native limitations][ds5-limits]). A C# app would use the same Windows audio path. Prototype this first; it feeds [#10](https://github.com/benhigham/ace-dualsense-feedback/issues/10). Adaptive triggers, the lightbar and rumble use HID reports, not the audio stream, so this delay doesn't apply to them.

| Need | Suggested choice | Confidence |
| --- | --- | --- |
| Shared memory | `windows-sys`, plus our own small reader | High |
| DualSense output reports | `hidapi` with its pure-Rust backends | High |
| Four-channel audio | `wasapi` on Windows | High for the API, **low for latency** |
| Window and tray | `eframe` and `tray-icon` | Medium: hidden-window behaviour needs a check |
| Loop timing | `std::thread::sleep` to a deadline; `spin_sleep` if needed | Medium: not measured behind a full-screen game |
| Building from Linux | Native tests; `x86_64-pc-windows-gnu` or `cargo-xwin` locally; Windows CI for releases | High |
| Portable release | One static `.exe`, unsigned at first, then SignPath | High |
| Linux/Proton later | Run the Windows build inside the game's prefix | Medium |

**How to read this:** "Confirmed" means the cited documentation, source or a local check says so. "Inferred" is my conclusion. Nothing here was run on Windows, with ACE, or with a controller. Measurements quoted from other projects are theirs.

## Needs

### 1. Reading Windows named shared memory

**Use [`windows-sys`][windows-sys]** (0.101.0, 2026-11-30, Microsoft) to call `OpenFileMappingW` and `MapViewOfFile`.

Confirmed:

- Three Rust projects have code to read ACE's segments this way: [`kerb`][kerb-shm] (MIT, updated 2026-12-12), [`acevo-shared-memory`][acevo] (MIT, updated 2026-05-06) and [laptrace's bridge][laptrace-bridge] (GPL-3.0, so study only).
- The kerb reader is about 100 lines, and opens `Local\acevo_pmf_physics`, `_graphics` and `_static` ([source][kerb-evo]).
- laptrace retries its copy if the first field changes while reading, so it avoids half-written data. kerb copies once without that check.

Inferred:

- Write our own reader. It's small, we need raw bytes for recording and replay, and layouts can change with game updates. The two MIT crates are useful cross-checks.
- Don't treat any of these layouts as proven. laptrace says its ACE layout is [not yet checked against a live session][laptrace-linux]. [#2](https://github.com/benhigham/ace-dualsense-feedback/issues/2) and [#7](https://github.com/benhigham/ace-dualsense-feedback/issues/7) settle that.
- `windows-sys` jumped from 0.61 to 0.101 on 2026-11-30, and much of the ecosystem is still on 0.61. Several versions in one build is normal and harmless for plain functions, but avoid passing `windows` types between crates.

### 2. Writing DualSense output reports over USB

**Use [`hidapi`][hidapi]** (2.6.7, 2026-08-27, MIT, about 3 million recent downloads) with default features off and `windows-native` and `linux-native` on.

Confirmed:

- Those features talk to the operating system's HID interface directly, [without the C library][hidapi-lib]. The build script then [skips compiling any C for Windows][hidapi-build].
- The Windows backend [opens the device with read and write sharing][hidapi-share], so it doesn't lock the game out by itself.
- `dsz`, a Rust DualSense app for Windows, and `ds5-native` both write DualSense reports using the same Windows HID class driver. No extra driver is needed ([ds5-native source][ds5-hid]).

Inferred:

- Build the report bytes ourselves, or adapt them from MIT code. They are a fixed layout and easy to test on Linux. [#3](https://github.com/benhigham/ace-dualsense-feedback/issues/3) covers the layout.
- Skip raw-USB access through `nusb`. On Windows it [needs the WinUSB driver](https://docs.rs/nusb/latest/nusb/#windows), which conflicts with "no driver install".
- Sharing the handle doesn't decide who wins when ACE, Steam Input and our app all write. That's [#8](https://github.com/benhigham/ace-dualsense-feedback/issues/8), and it's the same in any language.

**DualSense crates:**

| Crate | State | Suggested use |
| --- | --- | --- |
| [`ds5-native`][ds5] | 0.5.3, 2026-12-12; MIT or Apache-2.0. Covers USB triggers, lights and haptics. Its repository is two weeks old, with one author and 1 star | Reference and prototype tool. Too new to build on yet |
| [`dualsense-rs`](https://crates.io/crates/dualsense-rs) | Last release 2024-03 | Skip |
| [`dsz`][dsz] | MIT app, not a library; 105 stars. Its author tested it on one PC over Bluetooth | Reference |

### 3. Streaming four-channel audio with low latency

**Use [`wasapi`][wasapi]** (0.28.0, 2026-11-28, MIT). Keep it behind the output boundary.

Confirmed:

- Over USB the controller is a four-channel Windows sound device. Channels 3 and 4 drive the two grip actuators ([ds5-native source][ds5-wasapi], [dsz source][dsz-usb]). Both projects stream to it from Rust.
- `wasapi` supports shared and exclusive modes, event-driven buffering, and the [low-latency shared mode][wasapi-docs] (`IAudioClient3`).
- [`cpal`][cpal] (0.18.2, 2026-08-16) is the popular cross-platform choice. Its Windows backend contains no use of `IAudioClient3` or exclusive streams ([source][cpal-wasapi]), so it can't run the latency experiments we need.
- Windows uses 10 ms buffers by default. Smaller ones need `IAudioClient3` and driver support ([Microsoft][ms-lowlat]).

**The latency problem:**

- `ds5-native` measured a median of 92 ms on Windows over USB and 96 ms on Linux, using the controller's own motion sensor ([measurements][ds5-compat]).
- The delay was similar with and without the Windows audio engine, so its author suspects buffering inside the controller. Exclusive mode cut it to about 60 ms but broke up the output ([limitations][ds5-limits]).
- The author still has [an open issue][ds5-issue] to find the cause, and says the split between host and controller isn't established. `IAudioClient3` hasn't been tried.
- This is one project, one controller model and one firmware version. I found no independent confirmation.

Inferred: at 90 ms, continuous textures such as road and engine feel could still work, but kerb strikes, gear shifts and ABS pulses would feel late. A hybrid is possible: triggers and rumble for instant events, audio for textures.

**Other traps the reference code handles:**

- The Windows sound device must be set to four channels, or haptics fail ([ds5-native source][ds5-wasapi]). This affects "simple setup".
- A HID report that marks the motor fields, even at zero, switches the controller to rumble emulation and mutes the audio haptics ([dsz source][dsz-usb]). Rumble and full haptics can't simply be layered.
- `wasapi` publishes breaking versions often (0.23 to 0.28 since April), so pin the version.

### 4. A small settings window and tray icon

**Use [`eframe`/`egui`][eframe]** (0.38.0, 2026-12-01, MIT or Apache-2.0) and **[`tray-icon`][tray]** (0.28.0, 2026-12-03, MIT or Apache-2.0, from the Tauri project).

Confirmed:

- `dsz` ships an egui window and a tray icon in a single `.exe` of about 5.8 MB ([release][dsz-release]).
- Hiding an eframe window on Windows used to leave it [hidden forever or burning CPU][egui-fix]. That was fixed in 0.34 (March 2026). A [related issue][egui-open] is still open.
- `dsz` uses the older eframe 0.32 with [its own patch][dsz-patch] for hidden windows, and calls the Windows tray API directly.
- I compiled `eframe` 0.38, `tray-icon` 0.28 and `hidapi` 2.6.7 together on Linux. `tray-icon` needs its `ksni` feature to avoid a GTK dependency there.

Inferred:

- Keep the feedback loop on its own threads, never in the window's update function.
- If hiding still misbehaves, run the settings window as a second process and leave the tray process windowless.

Alternatives: `slint` (1.19.1) is good, but its licence is GPL, commercial, or a royalty-free licence with its own terms, which is awkward beside MIT. `native-windows-gui` has had no release since 2022. `iced` (0.14.0) last released a year ago.

### 5. Steady loop timing

**Use a dedicated thread that sleeps until the next deadline.** Add [`spin_sleep`][spin] (1.3.4, 2026-12-07) if measurements call for it.

Confirmed:

- Rust's standard sleep on Windows uses a [high-resolution timer][rust-sleep], [added in 2023][rust-sleep-pr]. Microsoft describes that timer as for cases where [delays of a few milliseconds are unacceptable][ms-timer].
- The older method, `timeBeginPeriod`, is a trap for this app. On Windows 11, its precision [isn't guaranteed once a window is hidden or fully covered][ms-tbp], which is our normal state behind a full-screen game.
- The audio stream doesn't rely on this loop. Windows signals when it needs data.
- laptrace polls at a nominal 2 ms from Rust, because the game's physics page updates at about 333 Hz ([source][laptrace-bridge]).

Inferred:

- 250 to 500 Hz is realistic. The controller sends about 250 input reports a second over USB ([ds5-native][ds5-compat]), so a much faster output loop is unlikely to help.
- Rust has no garbage collector pauses. That's a small advantage here, not a deciding one.

To check on the Windows PC: log loop intervals while ACE runs full screen, and look at the 99th percentile rather than the average.

### 6. Building and testing from Linux

| Job | Approach |
| --- | --- |
| Logic tests | `cargo test` natively on Linux. Keep telemetry parsing, effects and report building in a crate with no Windows code, fed by recorded telemetry |
| Quick Windows build for the test PC | `x86_64-pc-windows-gnu` with MinGW, or [`cargo-xwin`][xwin] (0.25.0, 2026-12-13) for the MSVC target |
| Release build | GitHub Actions on `windows-latest` with the MSVC target |

Confirmed:

- Both Windows targets are [Tier 1][rust-tiers], Rust's highest support level.
- `windows-gnu` officially supports cross-compiling, but its page warns that it [has no maintainers and could be demoted][rust-gnu].
- Cross-compiling to MSVC from Linux ["may be possible but is not supported"][rust-msvc] by Rust. `cargo-xwin` makes it work by downloading Microsoft's SDK, and [using it means accepting Microsoft's licence][xwin].
- laptrace does all of this: [tests on Linux and Windows][laptrace-ci], and a [MinGW cross-build from Linux][laptrace-release].
- A trial project with `hidapi`, `bytemuck`, and `wasapi` as a Windows-only dependency builds and passes its tests natively on Linux.

Not checked: I didn't cross-compile, because the development machine has neither a Windows Rust target nor MinGW. That needs `rustup` (or the distribution's equivalents) and MinGW or `clang`.

Wine can run the unit tests, but it can't stand in for the Windows PC on latency, controller sharing or timing.

### 7. A portable Windows release and code signing

Confirmed:

- One `.exe` is enough. Setting `crt-static` removes the need for the Visual C++ runtime, as [`dsz` does][dsz-static].
- `dsz` and the C# reference app both ship [unsigned][dsz], with a SmartScreen warning.
- **Signing doesn't remove that warning at first.** Reputation builds with downloads, and [EV certificates no longer skip it][ms-smartscreen]. Signing shows a publisher name and lets reputation carry over between versions. Unsigned files start from zero on every release.
- Smart App Control on Windows 11 can [block unsigned files outright][ms-smartscreen] unless they already have a good reputation.

| Option | Cost | Fit |
| --- | --- | --- |
| Unsigned | Free | Fine for the first releases, with clear instructions |
| [SignPath Foundation][signpath] | Free for open source | **Best fit.** Needs an existing release, a published signing policy, multi-factor login and manual approval of each release. The publisher shown is "SignPath Foundation". All components must be open source |
| [Azure Artifact Signing][ms-signing] | About $10 a month | Individuals must be [in the USA or Canada][ms-eligibility]. Organisations have a wider list |
| Certificate from a traditional authority | About $150 to $300 a year | Works anywhere, but needs a hardware token or cloud key storage |
| Microsoft Store (MSIX) | Free | No warnings, but not a portable download |

Inferred: release unsigned first, because SignPath requires a project to have been released already, then apply. Build releases in GitHub Actions from the start, since SignPath checks that files come from the source repository.

### 8. Leaving room for Linux and Proton

**Plan to run the Windows build inside the game's Proton environment.** Native Linux output stays possible as a later option.

Confirmed:

- laptrace documents this setup for ACE: a small Rust `.exe` runs in ACE's Proton prefix and forwards telemetry to a native Linux program ([guide][laptrace-linux]). As noted above, its ACE support still lists live checks to do.
- It starts through `PROTON_REMOTE_DEBUG_CMD`, which is present in [Valve's own Proton 11 script][proton-cmd], not only in GE-Proton.
- Proton has DualSense haptics support. Valve's 10.0-4 notes say haptics ["should now work in most games that support it"][proton-log]. GE-Proton has had many DualSense fixes since, many of them [for individual games][ge-log].
- The HID crate also works on Linux natively. `wasapi` is Windows-only, so a native version would need `cpal` or ALSA for audio.

Inferred:

- Two routes stay open: the whole app inside Proton, or a small bridge inside Proton with a native Linux app. The second matches the planned swappable input.
- Whether a *second* program in the prefix can drive the controller's triggers and haptics is unproven. Most Proton fixes target games, not companion apps.
- Avoiding kernel drivers, as already decided, is what keeps this possible.

## Comparison with C#

The closest reference project, [ACC DualSense Feedback][acc], is about 10,000 lines of C# using WPF, plus a small C++ DLL.

| | Rust | C# |
| --- | --- | --- |
| Shared memory and HID | Win32 calls through crates | Win32 calls through P/Invoke, with MIT code to reuse |
| Four-channel audio | `wasapi` | [NAudio](https://github.com/naudio/NAudio), mature and active. Same Windows path, so expect the same latency |
| Settings window | Adequate | **Better.** WPF is more mature |
| Building from Linux | Cross-compiles fully | WPF builds from Linux [aren't recommended for release][net-ewt]; Native AOT [can't cross-compile between systems][net-aot] |
| Portable size | About 6 MB ([`dsz`][dsz-release]) | About 67 MB ([reference app][acc-release]). WPF [can't be trimmed][net-trim] |
| Linux later | Core and HID code carry over | Core carries over; WPF doesn't |

The main thing Rust gives up is direct reuse of the reference app's C# code. The report layouts and effect logic can still be ported with credit under MIT. That app also targets .NET 8, which [left support on 2026-11-10][net-support], so it would need an upgrade anyway.

C# would be a reasonable fallback, but no need here requires it.

## Prototype first: USB haptic latency

**Question:** can full haptics over USB feel immediate enough to be worth building?

1. On the Windows PC, stream a 60 Hz burst to channels 3 and 4 and time the start of motion with the controller's accelerometer. `ds5-diag latency`, from the `ds5-native` repository, already does this and gives a quick baseline.
2. Compare normal shared mode, `IAudioClient3` at its smallest period, and exclusive mode.
3. Time classic rumble over HID the same way, as the fallback's baseline.
4. Feel the result next to a game with native DualSense haptics.

`ds5-native`'s own target is [30 ms or less, with under 60 ms counted as real progress][ds5-issue]. Those are sensible thresholds here too. If USB stays near 90 ms, limit audio haptics to continuous textures or use rumble.

While on the Windows PC, also check loop timing behind full-screen ACE, and hiding and restoring the window from the tray.

## Open questions

- Is "full haptics" still the goal if USB latency stays near 90 ms? This belongs to [#10](https://github.com/benhigham/ace-dualsense-feedback/issues/10).
- Should the app detect a stereo-only controller sound device and explain how to fix it, or just fall back to rumble?
- Is "SignPath Foundation" acceptable as the publisher name?

[acc]: https://github.com/Adudumax/ACC-DualSense-Feedback
[acc-release]: https://github.com/Adudumax/ACC-DualSense-Feedback/releases/tag/v1.2.1
[acevo]: https://github.com/dSyncro/acevo-shared-memory
[cpal]: https://crates.io/crates/cpal
[cpal-wasapi]: https://docs.rs/crate/cpal/0.18.2/source/src/host/wasapi/device.rs
[ds5]: https://github.com/iamkaf/ds5-native
[ds5-compat]: https://github.com/iamkaf/ds5-native/blob/ce587bb26db7a48f0cc6768bb66cd84ec214e673/docs/compatibility.md
[ds5-hid]: https://github.com/iamkaf/ds5-native/blob/ce587bb26db7a48f0cc6768bb66cd84ec214e673/crates/ds5-native/src/hid/windows.rs
[ds5-issue]: https://github.com/iamkaf/ds5-native/issues/5
[ds5-limits]: https://github.com/iamkaf/ds5-native/blob/ce587bb26db7a48f0cc6768bb66cd84ec214e673/docs/limitations.md#usb-haptics-latency-is-about-90-ms
[ds5-wasapi]: https://github.com/iamkaf/ds5-native/blob/ce587bb26db7a48f0cc6768bb66cd84ec214e673/crates/ds5-native/src/audio/wasapi.rs
[dsz]: https://github.com/MaximumFreak/dsz
[dsz-patch]: https://github.com/MaximumFreak/dsz/blob/6d60e23d0bdeaa38808ff74e4648463f4d6e3f64/vendor/eframe/src/native/run.rs
[dsz-release]: https://github.com/MaximumFreak/dsz/releases/tag/v0.4.28
[dsz-static]: https://github.com/MaximumFreak/dsz/blob/6d60e23d0bdeaa38808ff74e4648463f4d6e3f64/.cargo/config.toml
[dsz-usb]: https://github.com/MaximumFreak/dsz/blob/6d60e23d0bdeaa38808ff74e4648463f4d6e3f64/crates/dsz/src/haptics/usb.rs
[eframe]: https://crates.io/crates/eframe
[egui-fix]: https://github.com/emilk/egui/pull/7905
[egui-open]: https://github.com/emilk/egui/issues/3655
[ge-log]: https://github.com/GloriousEggroll/proton-ge-custom/releases
[hidapi]: https://crates.io/crates/hidapi
[hidapi-build]: https://github.com/ruabmbua/hidapi-rs/blob/8729463f8a96b6d4671b7ef114b5ead65ccd7469/build.rs#L174
[hidapi-lib]: https://github.com/ruabmbua/hidapi-rs/blob/8729463f8a96b6d4671b7ef114b5ead65ccd7469/src/lib.rs#L46-L50
[hidapi-share]: https://github.com/ruabmbua/hidapi-rs/blob/8729463f8a96b6d4671b7ef114b5ead65ccd7469/src/windows_native/mod.rs#L391
[kerb-evo]: https://github.com/mvoof/kerb/blob/d259305e92bbf3ce86d4b43009dfeb6aca9b1c91/src/ac_evo/connection.rs
[kerb-shm]: https://github.com/mvoof/kerb/blob/d259305e92bbf3ce86d4b43009dfeb6aca9b1c91/src/shm.rs
[laptrace-bridge]: https://github.com/plaramee1/laptrace/blob/9ba77758aca36c2e084188988966b9bbe87b277d/crates/bridge/src/main.rs
[laptrace-ci]: https://github.com/plaramee1/laptrace/blob/9ba77758aca36c2e084188988966b9bbe87b277d/.github/workflows/ci.yml
[laptrace-linux]: https://github.com/plaramee1/laptrace/blob/9ba77758aca36c2e084188988966b9bbe87b277d/docs/linux.md
[laptrace-release]: https://github.com/plaramee1/laptrace/blob/9ba77758aca36c2e084188988966b9bbe87b277d/.github/workflows/release.yml
[ms-eligibility]: https://learn.microsoft.com/en-us/azure/artifact-signing/quickstart
[ms-lowlat]: https://learn.microsoft.com/en-us/windows-hardware/drivers/audio/low-latency-audio
[ms-signing]: https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/code-signing-options
[ms-smartscreen]: https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/smartscreen-reputation
[ms-tbp]: https://learn.microsoft.com/en-us/windows/win32/api/timeapi/nf-timeapi-timebeginperiod
[ms-timer]: https://learn.microsoft.com/en-us/windows/win32/api/synchapi/nf-synchapi-createwaitabletimerexw
[net-aot]: https://learn.microsoft.com/en-us/dotnet/core/deploying/native-aot/cross-compile
[net-ewt]: https://learn.microsoft.com/en-us/dotnet/core/project-sdk/msbuild-props#enablewindowstargeting
[net-support]: https://dotnet.microsoft.com/en-us/platform/support/policy/dotnet-core
[net-trim]: https://learn.microsoft.com/en-us/dotnet/core/deploying/trimming/incompatibilities
[proton-cmd]: https://github.com/ValveSoftware/Proton/blob/proton_11.0/proton
[proton-log]: https://github.com/ValveSoftware/Proton/wiki/Changelog
[rust-gnu]: https://doc.rust-lang.org/rustc/platform-support/windows-gnu.html
[rust-msvc]: https://doc.rust-lang.org/rustc/platform-support/windows-msvc.html
[rust-sleep]: https://github.com/rust-lang/rust/blob/1.100.0/library/std/src/sys/thread/windows.rs
[rust-sleep-pr]: https://github.com/rust-lang/rust/pull/116461
[rust-tiers]: https://doc.rust-lang.org/rustc/platform-support.html
[signpath]: https://signpath.org/terms.html
[spin]: https://crates.io/crates/spin_sleep
[tray]: https://crates.io/crates/tray-icon
[wasapi]: https://crates.io/crates/wasapi
[wasapi-docs]: https://docs.rs/wasapi/0.28.0/wasapi/struct.AudioClient.html
[windows-sys]: https://crates.io/crates/windows-sys
[xwin]: https://github.com/rust-cross/cargo-xwin
