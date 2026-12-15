# Prototype: sharing the controller with ACE

**Throwaway code.** Results: [FINDINGS.md](FINDINGS.md). It answers [issue #8](https://github.com/benhigham/ace-dualsense-feedback/issues/8): can our app write to a USB DualSense while ACE uses it through Steam Input, with no virtual controller?

## Build

```sh
cargo xwin build --release --target x86_64-pc-windows-msvc
```

Copy `target/x86_64-pc-windows-msvc/release/controller-sharing.exe` to the Windows PC. It needs nothing else. Add `--sim` to try it with a simulated controller; those results say nothing about the real one.

## Before every run

Close DSX and Race Element. Connect the DualSense by USB.

## Stage 1: no driving

1. Exit Steam fully (tray icon, Exit). Start the program and run **1, Desk test**. Quit with `q`.
2. Start Steam, wait until it's idle, then do the same again.

**Result, 14 December 2026** (controller firmware 0630, Steam closed): [results/stage-1-desk.log](results/stage-1-desk.log).

## Stage 2: in ACE, with Steam Input on

3. **2, Hold test.** Start it *before* ACE. Launch ACE, drive a lap with kerbs and ABS, open the Steam overlay, alt-tab, and quit ACE. Press mute to mark anything odd, then come back and press Enter.
4. **3, Rumble test,** with ACE's two vibration sliders turned up as usual.
5. **3, Rumble test again,** after pressing `v` once and setting both ACE sliders to 0.
6. **5, Crash.** Once the triggers are stuck, start the program again and choose **4, Observe**. Try these in order until the triggers go loose: keep driving, quit ACE, quit Steam, unplug the controller.
7. **6, Crash with a watchdog.** The triggers should go loose by themselves.
8. Choose **2**, then close the window with the X. The triggers should go loose.

Logs go to `controller-sharing-logs` next to where it was started. `events.log` is the readable one; `hid.csv` and `ace.csv` are for checking input lag.
