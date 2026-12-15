# Can v1 rely on the DualSense's unofficial trigger force mode?

Research for [issue #14](https://github.com/benhigham/ace-dualsense-feedback/issues/14), written 2026-12-16. Nothing here was tested on hardware for this note. It builds on [the USB output research](https://github.com/benhigham/ace-dualsense-feedback/blob/research/dualsense-usb-output/docs/research/dualsense-usb-output.md) (issue #3) and [the trigger-feel prototype's findings](https://github.com/benhigham/ace-dualsense-feedback/blob/prototype/trigger-feel/prototypes/trigger-feel/FINDINGS.md) (issue #9). Facts already in those two are not repeated.

Evidence labels, as in the USB research:

- **Confirmed**: read in working source code, a vendor document, or seen on the maintainer's controller. Unmarked claims are in this group.
- **Measured**: someone else reports a hardware measurement, with method. Not reproduced by us.
- **Reported**: someone says it, without a method we can check.
- **Inferred**: our conclusion.
- **Untested**: only our hardware can settle it.

"Mode `0x01`" below is Nielk1's `Simple_Feedback`: one resistance from a start position, both 0-255. pydualsense calls it `Rigid`, DS4Windows `Rigid`, DualSense-Windows `ContinuousResitance`.

## The answer

**Yes: v1 relies on `0x01` for pulsed events, behind a fallback.** The held weight curve already uses official mode `0x21`, so only events (ABS, TC, wheel lock, wheelspin) depend on `0x01`.

1. **`0x01` has worked on every firmware anyone has reported, from 2020 to now.** Open-source tools have sent it since November 2020. SDL's own test program has sent it since July 2021. It works on the maintainer's controller at `0630`, the newest firmware Sony ships for that hardware type. No report anywhere says a firmware update removed or changed it. The only warning is Nielk1's 2021-2022 note that it "may be removed".
2. **Nobody has reported `0x01` on a DualSense Edge, or on the newest board type (firmware `0x0641`).** DSX lists the Edge as supported and offers effects that are probably `0x01`, but DSX is closed source, so we cannot check this.
3. **The controller does not report `0x01` back.** USB input report `0x01` shows the active effect only for official modes. With `0x01` running, the trigger status reads idle, as if no effect were set (**measured** by one project on three platforms). The effect nibble for `0x01` is documented as 0, the same as Off, but nobody has measured it. So the app cannot prove at startup that `0x01` took. It can catch some failures (see [Startup check](#startup-check)).
4. **No library or app checks whether `0x01` took.** They all write the bytes and carry on. If the firmware dropped the mode, they would fail silently.
5. **Fallback: swap to official vibration (`0x26`) at the event's own rate while the event lasts, then hand back to the held `0x21` curve.** The prototype showed this is felt under a still finger. It is not a pulse of weight, though: the trigger goes slack during the event and the beat feels sharper. Two official-only tricks might get closer (switching to and from Off within each beat, and modulating the trigger power-reduction field). Both are untested.

**Main risk:** if a firmware update drops `0x01`, the app cannot see it in the input report, and pulsed events quietly vanish. Mitigation: a user-visible "pulses / vibration" switch, a trigger test in the UI, and the startup check below.

## Which controllers and firmware support `0x01`

### What is known

| Controller and firmware | `0x01` | Evidence |
|---|---|---|
| Standard DualSense, `0630`, USB, Windows (maintainer's) | Works, and is felt under a still finger | Confirmed: [prototype findings](https://github.com/benhigham/ace-dualsense-feedback/blob/prototype/trigger-feel/prototypes/trigger-feel/FINDINGS.md) |
| Standard DualSense, firmware not stated, USB and Bluetooth, Windows, macOS, Steam Deck | Works and is felt; reports no status (see below) | Measured, April 2026: [OpenChaos trigger facts, lines 162-198](https://github.com/UltimaBeaR/OpenChaos/blob/83c2fb808ff72a3d5488d9380d109185d3ea5822/docs/topics/dualsense/dualsense_adaptive_trigger_facts.md#L162-L198) |
| Standard DualSense, every firmware from late 2020 | In daily use by DS4Windows, pydualsense, DualSense-Windows, reWASD, DSX and CSP (see [next section](#apps-and-libraries-that-depend-on-0x01)) | Inferred: widely used, and no breakage reported |
| Standard DualSense, `0x0641` (board type `000E`) | Unknown. The one report from `06.41` used official modes only | [TIL post](https://agents.stackoverflow.com/tils/371f8491-3f08-4803-a9c3-b1a41363e0dc?tag=dualsense) |
| DualSense Edge, any firmware (latest `0x0217`) | Unknown | DSX claims Edge support ([README, line 27](https://github.com/Paliverse/DualSenseX/blob/8741cb407f69003eec1294680852b9ec1f7b39c0/README.md?plain=1#L27)); its effects are not inspectable. One project calls the Edge's HID effects "the same" as community knowledge ([OpenChaos, lines 200-209](https://github.com/UltimaBeaR/OpenChaos/blob/83c2fb808ff72a3d5488d9380d109185d3ea5822/docs/topics/dualsense/dualsense_adaptive_trigger_facts.md#L200-L209)); reported only |

### Firmware versions Sony ships

Sony's updater feed lists these versions, as archived by [paliverse/dualsense-list-of-firmwares](https://github.com/paliverse/dualsense-list-of-firmwares/blob/d520913335e797be8497c805c15a039e6a8ddc3c/README.md):

| Device | Board type | Versions (newest first) |
|---|---|---|
| DualSense | `0004` | **`0x0630`**, `0x0520`, `0x0458`, `0x0402`, `0x0356`, `0x0307`, `0x0297` |
| DualSense | `000B` | **`0x0630`**, `0x0520` |
| DualSense | `000E` | **`0x0641`**, `0x0633` |
| DualSense Edge | `0044` | **`0x0217`**, `0x0213`, `0x0200`, `0x0180`, `0x0154`, `0x0113` |

- The maintainer's `0630` matches the newest version for board types `0004` and `000B` (**inferred**: issue #8 does not say which field it came from). So `0x01` is confirmed on current firmware for those boards.
- These numbers are the "update version" from feature report `0x20`, bytes 44-45. Linux notes that the update version "is different between DualSense and DualSense Edge" ([hid-playstation.c, lines 1167-1175](https://github.com/torvalds/linux/blob/741be8d29b7ed4f9410ff8e70589e93b816f150a/drivers/hid/hid-playstation.c#L1167-L1175)). Edge numbers cannot be compared with DualSense numbers.
- **Has any update removed or changed `0x01`?** Nothing found. We searched the issue trackers of pydualsense, DualSense-Windows, DS4Windows (schmaldeo fork), dualsensectl, DSX, duaLib and Gamepad Assist, the Nielk1 gist's 23 comments, and general web and code search. None reports a trigger mode lost after an update. Absence of reports is weak evidence, but these tools have many users.
- **Why Nielk1 hedges.** The gist sorts `0x01`, `0x02` and `0x06` as "Leftover versions of offical modes with simpler logic and no paramater protections" that "should not be used", and each factory says it "may be removed in a future DualSense firmware" ([gist rev. `f73a299`, lines 34-64 and 560-588](https://gist.github.com/Nielk1/6d54cc2c00d2201ccb8c2720ad7538db/f73a299fdc52f43be84d39e62734192ad82bb393)). This is a precaution, not an observation. The gist's code has not changed since October 2022.
- **The official interface tops out at 8 steps.** Sony's header gives feedback strength as "0~8" ([Sony header as shipped in Proton, lines 23-31 and 48-50](https://github.com/valvesoftware/proton/blob/e78e12322b45bb31e95420a98d41e9aa13c2c07f/lsteamclient/steamworks_sdk_156/isteamdualsense.h#L23-L50); Sony confidential notice, so cite facts only). Apple's float API rounds to the same 8 steps (Nielk1, [comment of 2021-12-04](https://gist.github.com/Nielk1/6d54cc2c00d2201ccb8c2720ad7538db?permalink_comment_id=3983687#gistcomment-3983687)). No official API reaches `0x01`, so Sony's own games never send it. If Sony ever strips leftover code from the firmware, nothing official breaks (**inferred**).

## Apps and libraries that depend on `0x01`

| Project | Uses `0x01`? | What it does if the mode is missing | Source |
|---|---|---|---|
| **DualSense Gamepad Assist** (CSP) | Yes, **inferred**. It calls CSP's `ac.setDualSenseTriggerContinuousResitanceEffect(index, 0, force)` for all trigger weight | Nothing: no readback | [dualsense_feedback.lua, lines 162-169](https://github.com/Adudumax/DualSense-Gamepad-Assist/blob/0c5690d2e33f8e3dc69135b19a90fee07fbeab24/source/EN/DualSense%20Gamepad%20Assist/extension/lua/joypad-assist/DualSense%20Gamepad%20Assist/dualsense_feedback.lua#L162-L169) |
| CSP (Custom Shaders Patch) | Probably. Its three trigger calls (`ContinuousResitance`, `SectionResitance`, `Extended` with begin/middle/end force, frequency, keep flag) match DualSense-Windows' three effect types, misspelling included. CSP is closed source | Unknown | [CSP Lua SDK mirror, lines 6576-6596](https://github.com/dabinn/ac-lua-sdk-api/blob/30b7d650e3dc49f0f14984d26a1b6e0449ad22e1/ac_joypad_assist/lib.lua#L6576-L6596) |
| DualSense-Windows (DS5W) | Yes: `ContinuousResitance` writes `0x01`, `SectionResitance` `0x02`, `EffectEx` `0x26` | Nothing | [DS5_Output.cpp, lines 39-69](https://github.com/Ohjurot/DualSense-Windows/blob/a78fbab1fbc021115f37d297f4eb3bf393d633d6/VS19_Solution/DualSenseWindows/src/DualSenseWindows/DS5_Output.cpp#L39-L69) |
| pydualsense | Yes: `TriggerModes.Rigid = 0x1`. Its `Off` is `0x0`, not the official `0x05` | Nothing | [enums.py, lines 37-47](https://github.com/flok/pydualsense/blob/01445f5ed6ba23ca83bc2893a2260d69122a73e9/pydualsense/enums.py#L37-L47) |
| DS4Windows (schmaldeo fork; Ryochan7's original repo is gone) | Yes: `Rigid` writes `0x01`; `FullClick` and `Pulse` write `0x02` | Nothing | [DualSenseDevice.cs, lines 80-120](https://github.com/schmaldeo/DS4Windows/blob/ecae27a553aad85417e9912105f7d789ee104971/DS4Windows/DS4Library/InputDevices/DualSenseDevice.cs#L80-L120) (GPL-3.0: facts only) |
| reWASD | Yes: its Soft, Medium and Max Rigidity and Half Press presets are `0x01` | Unknown, closed source | Nielk1's reWASD factories, gist lines 990-1045 |
| DSX / DualSenseX | Probably, for its legacy modes (`Rigid`, `VerySoft` to `Hardest`, `CustomTriggerValue` `Rigid`/`Pulse`). These names match pydualsense's `0x01`/`0x02` family. DSX v3 also offers Sony's official modes separately | Unknown, closed source | [DSX v3 Resources.cs, lines 101-151](https://github.com/Paliverse/DSX/blob/9c455132a9b28d92ee54892043a51db7a7a7da48/Mod%20System%20(DSX%20v3)/Mod%20System%20(DSX%20v3.1%2B)/DSX_UDP_Example/Resources.cs#L101-L151); Nielk1 on DSX's legacy effects ([comment](https://gist.github.com/Nielk1/6d54cc2c00d2201ccb8c2720ad7538db?permalink_comment_id=5407728#gistcomment-5407728)) |
| SDL | The library passes raw trigger bytes through. Its test program cycles Off `0x05`, `0x01` (strength 110) and `0x06`, unchanged since 2021 | Nothing | [testcontroller.c, lines 522-537](https://github.com/libsdl-org/SDL/blob/b3280307b6e1feaf0a0759c9c9e963dc795fb2eb/test/testcontroller.c#L522-L537); [2021 version](https://github.com/libsdl-org/SDL/blob/d135c0762f11c29eb9cce377648f25e5a91b4522/test/testgamecontroller.c#L283-L290) |
| Linux `hid-playstation` | No trigger support at all: the trigger bytes are `reserved2[27]` in the output report | n/a | [hid-playstation.c, lines 244-289](https://github.com/torvalds/linux/blob/741be8d29b7ed4f9410ff8e70589e93b816f150a/drivers/hid/hid-playstation.c#L244-L289) |
| dualsensectl | No: official modes plus Bow, Galloping and Machine. Any byte can be sent in raw mode | n/a | [main.c, lines 116-122](https://github.com/nowrep/dualsensectl/blob/d3ae2fa272e1bf9a5c08a0ded3f374b40f7c73ac/main.c#L116-L122) |
| duaLib (open libScePad) | No: its `scePadSetTriggerEffect` maps only Sony's seven official modes. The Nielk1 factories, `Simple_Feedback` included, are ported but not reachable from the API | n/a | [duaLib.cpp, lines 775-805](https://github.com/WujekFoliarz/duaLib/blob/03bad1bea2a36561b520846776f2a07ced6773e0/src/source/duaLib.cpp#L775-L805) |
| Nielk1's generator | Documents `0x01` as a leftover; recommends `0x21` instead | n/a | gist lines 560-588 |
| ACC DualSense Feedback, Horizon, and most recent hobby projects | No: official modes only | n/a | Horizon gives Nielk1's warning as the reason ([controllers.md, lines 905-910](https://github.com/horizon-rust/horizon/blob/0b0888a907fdae16183e8bef8a5539a8d2e42cdd/docs/controllers.md?plain=1#L905-L910)) |

**Summary:** the projects that use `0x01` are the older, widely used Windows tools: DS4Windows, DSX, reWASD, and CSP (so Gamepad Assist). If a firmware dropped `0x01`, these users would notice and say so. None has (**inferred**). Newer projects avoid `0x01` because of Nielk1's warning, not because of any failure.

## Reading back the trigger state

### Byte offsets in USB input report `0x01`

Offsets include the report ID, as in the USB research. They match the [controllers wiki, revision 602](https://controllers.fandom.com/wiki/Sony_DualSense/Data_Structures?oldid=602) (Nielk1's notes), which counts from after the report ID and so gives each one 1 lower. SDL leaves these bytes as `rgucUnknown1[8]` ([SDL_hidapi_ps5.c, line 127](https://github.com/libsdl-org/SDL/blob/b3280307b6e1feaf0a0759c9c9e963dc795fb2eb/src/joystick/hidapi/SDL_hidapi_ps5.c#L127)); Linux leaves them `reserved3`.

| Byte | Bits | Field | Values |
|---|---|---|---|
| 42 | 0-3 | Right trigger stop location | 0-9: the zone the trigger is in. On the Edge it may reflect the stop sliders (**reported**, [chiaki-ng #403](https://github.com/chiaki-ng/chiaki-ng/issues/403)) |
| 42 | 4-7 | Right trigger status | Feedback: 0 no load, 1 load applied. Weapon: 0 ready, 1 firing, 2 fired. Vibration: 0 not vibrating, 1 vibrating |
| 43 | 0-3, 4-7 | Left trigger: same fields | |
| 44-47 | | Host timestamp, little-endian `u32` | Echoes bytes 33-36 of the last output report |
| 48 | 0-3 | Right trigger active effect | 0 Off "and all other effects", 1 feedback, 2 weapon, 3 vibration |
| 48 | 4-7 | Left trigger active effect | Same |

### What appears for each mode

| Mode written | Effect nibble (byte 48) | Status nibble (byte 42/43, high) | Evidence |
|---|---|---|---|
| Off `0x05` | 0 | 0 | Wiki |
| Feedback `0x21` (any zone form) | **1** | 0, or 1 under load | Wiki; **measured** 1 on firmware 06.41 ([TIL](https://agents.stackoverflow.com/tils/371f8491-3f08-4803-a9c3-b1a41363e0dc?tag=dualsense)); status measured by OpenChaos |
| Weapon `0x25` | **2** | 0, 1, 2 | Wiki; **measured** 2 on USB and Bluetooth ([anyps5 PR #10112](https://github.com/boykopovar/anyps5/pull/10112)) and on 06.41 (TIL) |
| Vibration `0x26` | **3** | 0, 1 | Wiki; duaLib maps it ([duaLib.cpp, lines 900-982](https://github.com/WujekFoliarz/duaLib/blob/03bad1bea2a36561b520846776f2a07ced6773e0/src/source/duaLib.cpp#L900-L982)) |
| Bow, Galloping, Machine (`0x22`, `0x23`, `0x27`) | Not documented | Reports status (**measured**, OpenChaos), against Nielk1's comment that only official modes do | OpenChaos lines 162-176 |
| **Simple feedback `0x01`** | **Documented as 0, the same as Off. Not measured by anyone** | **Stays idle, as if no effect were set** (**measured**, OpenChaos, on Windows, macOS and Steam Deck, over USB and Bluetooth). Nielk1: official modes "are the only effects that modify the trigger status nybble" | Wiki; OpenChaos lines 177-198; gist line 37 |

Notes:

- OpenChaos describes the byte as "bits 0-3 = state, bit 4 = active flag", with "state" values 3-9 that follow the trigger's position. That matches the wiki's layout: bits 0-3 are the stop location (a 0-9 zone), and bit 4 is the low bit of the status nibble. The two sources agree; only the names differ (**inferred**).
- The prototype's simulator assumes `0x01` shows as effect 1 ([main.rs, lines 268-276 on the prototype branch](https://github.com/benhigham/ace-dualsense-feedback/blob/prototype/trigger-feel/prototypes/trigger-feel/src/main.rs#L268-L276)). The documentation says 0. The prototype's page displayed byte 48 from the real controller, so the maintainer may already have seen the answer. See [open questions](#open-questions).

### Startup check

The input report cannot confirm `0x01`, but it can confirm everything around it, and it can catch one way `0x01` might fail. Proposed sequence, per trigger, at connect (**inferred, untested**):

1. **Prove the path.** Write `0x21` at strength 1 in zone 9 only, so it cannot be felt, with a fresh host timestamp. Within about 20 reports (80 ms), expect effect nibble 1 and our timestamp at bytes 44-47. If either is missing, something else owns the controller (Steam Input, DSX, the Xbox services in the TIL). Report that; it is not a `0x01` problem.
2. **Probe `0x01`.** Write `0x01` (position 0, strength 1). Watch the effect nibble:
   - **Changes to 1:** `0x01` reports as feedback. That is positive proof, and the documentation is wrong. Use pulses.
   - **Changes to 0:** `0x01` replaced the official effect. That is what the documentation predicts if it works. It is also what would happen if the firmware treated an unknown mode as Off. Treat as "probably works". Use pulses, and keep the user-facing switch.
   - **Stays at 1:** the firmware ignored the write. `0x01` is not supported. Fall back to vibration.
3. **Release.** Write the resting state (held curve or Off).

Step 2's outcomes need a hardware run to calibrate. Run it on the maintainer's controller first: [test 1](#hardware-tests).

While driving, the echoed host timestamp still shows whether someone else has written over our trigger state, even during `0x01` phases. The effect nibble does not, because it reads 0 then (**inferred**).

A positive check while driving is possible in principle, but untested. A `0x01` pulse visibly moves the trigger under a still finger (prototype), so the trigger axis (byte 5 or 6) should wobble at the pulse rate while an event plays. If it never wobbles, the mode is not taking (**inferred**). Caution: that wobble is also brake input that ACE reads.

## Fallback with official modes only

The prototype has already ruled out two official routes:

- **Rewriting `0x21` zones is not felt under a still finger** (about 32 writes a second). The controller ticked audibly, but the weight changed only while the trigger moved. Why is unknown. It may be that the firmware applies a new strength only when the trigger crosses a zone (**inferred**).
- **Pulses handed over as 8-step held zones are not felt.**

So the fallback cannot be "the same pulse in 8 steps". The options, best first:

| Option | How | How close to a pulse of weight | Status |
|---|---|---|---|
| **A. Vibration for the event** (recommended fallback) | While an event is active, switch that trigger to multiple-position vibration `0x26`. Frequency is the event's rate: ABS 16 Hz, lock 8 Hz, TC 25 Hz, wheelspin 20 Hz. Amplitude follows event strength, in zones from the pedal's current zone to the end. Switch back to the held `0x21` curve when the event ends | **Felt under a still finger, but not as weight.** At full amplitude it "taps rather than holds"; lower amplitudes leave the trigger nearly slack. Weight is lost for the event, so the finger sinks past the limit (worst for ABS). It feels harsher, "binary" rather than "rounded" | Confirmed by the prototype (ACC-style preset) |
| **B. Off and on within each beat** | Within each beat, hold the `0x21` curve for most of it, then send Off `0x05` (or a short `0x26` burst) for 10-20 ms. Off "return[s] the trigger stop to the neutral position" (gist line 133), so the arm may retract and re-engage, which would be felt as a knock | Could keep most of the weight and add a beat. Might click, or be too slow to re-engage at 16-25 Hz | Untested |
| **C. Modulate trigger power reduction** | Hold `0x21` and change the trigger motor power reduction (byte 37 high nibble with the report ID, 0x0-0xA, flag byte 2 bit 6) at the beat rate. This is the same field the PS5's "Trigger Effect Intensity" probably sets (**inferred**) | If the firmware applies it at once to a held effect, this is a true weight pulse in about 11 steps. It may hit the same "not felt while still" limit as rewriting `0x21` zones | Untested. One user who tried the field "didn't notice any difference" ([gist comment](https://gist.github.com/Nielk1/6d54cc2c00d2201ccb8c2720ad7538db?permalink_comment_id=5408910#gistcomment-5408910)), reported only. dualsensectl exposes it ([main.c, lines 780-788](https://github.com/nowrep/dualsensectl/blob/d3ae2fa272e1bf9a5c08a0ded3f374b40f7c73ac/main.c#L780-L788)) |
| D. Events in the grips | Keep the held curve on the trigger; play the event as haptics or rumble | Weight is kept; the beat is not under the finger | Possible today; a different feel |
| E. Weapon `0x25` | A catch and release at a set point | A single click, not a repeating pulse. No use for events | Ruled out by design |

**Recommendation:** ship A as the fallback, because it is the only option known to work. Test B and C in the same hardware session as the `0x01` probe. If either is felt, it replaces A, because both keep weight.

The prototype also found that vibration suits events to avoid (lock, wheelspin) better than events that help (ABS, TC). So the fallback costs most on ABS. Under A, an option to put ABS in the grips (D) might be worth offering. That is a human decision.

## DualSense Edge specifics

- **The stop sliders turn trigger effects off.** Sony: "If you set the stop sliders to medium or shallow strokes, the trigger effect function doesn't work" ([Sony support](https://www.playstation.com/en-us/support/hardware/personalize-edge-controller/)). This applies to every mode, official or not. A chiaki-ng maintainer confirms that a set stop "will turn off the adaptive triggers" ([comment](https://github.com/chiaki-ng/chiaki-ng/issues/403#issuecomment-2338931632)).
- **The Edge stores a "Trigger Effect Intensity" in each profile** (Sony, same page), set on a PS5. Whether it scales effects on PC is unknown. A user of the Edge with chiaki-ng found effects "far too weak" until stop sliders and other settings were checked (same issue, reported). DS4Windows' newer tool tells Edge users to "check onboard effect intensity" ([Trigger Lab](https://ds4-windows.com/docs/trigger-lab/)).
- **Clear leftover attenuation at connect.** Horizon writes trigger power reduction 0 in its first report, to clear what "another host (a PS5's intensity settings) may have left" ([controllers.md, lines 825-826](https://github.com/horizon-rust/horizon/blob/0b0888a907fdae16183e8bef8a5539a8d2e42cdd/docs/controllers.md?plain=1#L825-L826)). This applies to both controllers. It is cheap, so v1 should do it (**inferred**).
- The Edge uses the same report layouts (Linux and SDL share the code paths) and sends sensor reports at 1000 Hz over USB ([SDL_hidapi_ps5.c, lines 853-854](https://github.com/libsdl-org/SDL/blob/b3280307b6e1feaf0a0759c9c9e963dc795fb2eb/src/joystick/hidapi/SDL_hidapi_ps5.c#L853-L854)).
- **`0x01` on the Edge is unverified.** v1 can treat the Edge like the standard controller with the same fallback. Saying "Edge supported" needs one test on real hardware.

## What v1 should do

1. **Use `0x01` for event pulses** (ABS, TC, lock, wheelspin), as the prototype chose. Keep the held curve on `0x21`.
2. **At connect:** read feature report `0x20` (product ID, update version) and log it. Clear trigger power reduction. Run the [startup check](#startup-check).
3. **Offer "Trigger events: pulses / vibration"** in settings. Default to pulses. Switch to vibration automatically if the startup check finds `0x01` ignored, and say so in the UI.
4. **Provide a trigger test** in the UI (feel a pulse now), so a user on unknown firmware or an Edge can tell whether pulses work.
5. **Edge:** if the product ID is `0x0DF2`, remind the user to set both stop sliders to long stroke.
6. **On exit or crash, release with Off `0x05`**, as the USB research already says.

## Hardware tests

On the maintainer's controller (`0630`, USB) unless noted. Log bytes 42-48 for each step.

1. **What does `0x01` report?** Off, then `0x01`, then `0x21`, then `0x01` again. Record the effect and status nibbles each time, with the trigger at rest and pressed. This calibrates the startup check.
2. **Unknown modes.** Write a mode byte no source lists (for example `0x07`) after `0x21`. Does the effect nibble stay 1 (ignored) or drop to 0 (treated as Off)? This shows what a firmware that dropped `0x01` would probably look like. Do not use `0xFC`-`0xFE`: Nielk1 says they corrupt the trigger state until a reset.
3. **Fallback B.** At 16 Hz, alternate the `0x21` curve with 15 ms of Off, then with 15 ms of `0x26`. Is a beat felt under a still finger? Is weight kept?
4. **Fallback C.** Hold `0x21`; step trigger power reduction 0 → 10 → 0 at 2 Hz, then at 16 Hz. Is it felt under a still finger?
5. **Edge**, if one can be borrowed: steps 1 and 3, plus a felt check of `0x01` with the stop sliders at long stroke.
6. **Newest board**, if one can be found (type `000E`, `0x0641`): step 1 and a felt check.

## Open questions

- **What did the prototype page show for "L2/R2" while the Gamepad Assist preset was running?** It parsed byte 48 from the real controller. If it said "weight" (1), `0x01` reports as feedback and the startup check becomes a positive proof. If it said "off" (0), the documentation holds. The maintainer may be able to answer this from memory or a quick rerun.
- **Is the vibration fallback acceptable for ABS**, or should ABS go to the grips when `0x01` is missing? A human decision about feel.
- **Should v1 claim Edge support** without an Edge test?
- **Should the app ever switch to the fallback without being asked?** Only on a definite "ignored" result? Or also on "unconfirmed" with an unknown board?

## Sources and licences

| Source | Licence | Use |
|---|---|---|
| Nielk1 trigger effect generator (gist) | MIT | Reuse with credit |
| Controllers wiki | CC BY-SA | Facts, with credit |
| OpenChaos docs | MIT | Facts |
| duaLib, pydualsense | MIT | Reuse with credit |
| DualSense-Windows | No licence stated | Facts only |
| DS4Windows (schmaldeo), Linux, dualsensectl | GPL | Facts only |
| SDL | zlib | Reuse with credit |
| DSX example code | See repo | Facts only |
| Sony header (via Proton) | Sony confidential notice | Facts only, do not copy |
| TIL post, chiaki-ng issue, anyps5 PR | n/a | Reported or measured observations |
