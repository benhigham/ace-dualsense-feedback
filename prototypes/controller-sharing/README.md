# Prototype: sharing the controller with ACE

**Throwaway code.** It answers [issue #8](https://github.com/benhigham/ace-dualsense-feedback/issues/8): can our app write to a USB DualSense while ACE uses it through Steam Input, with no virtual controller?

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

## Stage 2: in ACE, with Steam Input on

3. **2, Hold test.** Start it *before* ACE. Launch ACE, drive a lap with kerbs and ABS, open the Steam overlay, alt-tab, and quit ACE. Press mute to mark anything odd, then come back and press Enter.
4. **3, Rumble test.** Follow the steps on screen. If the desk test showed that plain trigger reports stop rumble but another version doesn't, press `v` to choose that version and run it again.
5. **5, Crash.** Once the triggers are stuck, start the program again and choose **4, Observe**. Try these in order until the triggers go loose: keep driving, quit ACE, quit Steam, unplug the controller.
6. **6, Crash with a watchdog.** The triggers should go loose by themselves.
7. Choose **2**, then close the window with the X. The triggers should go loose.

Logs go to `controller-sharing-logs` next to where it was started. `events.log` is the readable one; `hid.csv` and `ace.csv` are for checking input lag.

## Report versions

| Version | Byte 1 | Byte 39 | Why |
| --- | --- | --- | --- |
| Triggers only | `0C` | `00` | What we want to send |
| Triggers, improved rumble bit | `0C` | `04` | May keep rumble going, without marking the motor fields in byte 1 |
| Triggers, rumble bit 0 | `0D` | `00` | May keep rumble going on the older path |
