# Driving the DualSense's triggers, lightbar and haptics over USB

Research for [issue #3](https://github.com/benhigham/ace-dualsense-feedback/issues/3), written 2026-12-13. Nothing here was tested on hardware. It comes from reading source code and documentation.

Claims are marked where the evidence is weaker:

- **Confirmed**: stated by a vendor, or read directly in working driver or app code. Unmarked claims are in this group.
- **Reported**: someone says they saw it on hardware, and we have not reproduced it.
- **Inferred**: our conclusion from the design or from several sources.
- **Untested**: only real hardware can settle it. See [What the hardware prototypes must test](#what-the-hardware-prototypes-must-test).

## The answer

1. **One HID report drives triggers, lightbar and rumble.** It is output report `0x02`: 48 meaningful bytes, with flag bits that say which fields to apply. Fields whose flag is clear are ignored, so each feature can be updated on its own.
2. **Trigger and light settings stay until something replaces them.** Write on change; do not stream them.
3. **Progressive brake weight is well supported.** Mode `0x21` takes a separate strength (0 to 8) for each of 10 zones along the trigger's travel.
4. **One trigger cannot hold weight and vibrate at once.** The hardware runs one effect per trigger. ABS needs one of three things: a swap to a vibration effect, weight pulsed by our own software, or the buzz in the grips. USB allows 250 writes a second, which is enough for a 16-28 Hz software pulse. How it feels is untested.
5. **Full haptics are ordinary audio.** The controller is a 4-channel, 16-bit, 48 kHz USB sound card. Channels 3 and 4 are the left and right actuators.
6. **Rumble and full haptics exclude each other.** They use the same actuators. Flag byte 1, bit 1 selects rumble and silences the audio haptics, even when the motor values are zero. A trigger-only report must use flags `0x0C`.
7. **Triggers should hold while audio streams.** The firmware 06.41 report does not show audio resetting them. Its evidence points to another Windows program writing to the controller. Several projects drive both together.
8. **Two writers overwrite each other.** There is no arbitration: the last write to a field wins. Reading input is not affected.
9. **A later DSX output is realistic for triggers, lightbar and rumble.** DSX accepts the same trigger modes. Its haptics API offers only preset waveforms or the game's own audio, so our own haptic signal could not go through it.

**Biggest open risk:** whether ACE's own rumble, or Steam Input, writes reports that silence our haptics or replace our triggers.

## The USB output report

Report ID `0x02` is followed by a 47-byte block ([Linux driver, lines 270-316](https://github.com/torvalds/linux/blob/09a36f3815fa2b8b490d085bd52abe1817fe9b25/drivers/hid/hid-playstation.c#L270-L316)).

**Length.** The meaningful content is 48 bytes including the ID. Linux sends 63, zero-padded ([line 86](https://github.com/torvalds/linux/blob/09a36f3815fa2b8b490d085bd52abe1817fe9b25/drivers/hid/hid-playstation.c#L86)). On Windows, send exactly the collection's `OutputReportByteLength` and zero the tail; do not hard-code it ([ACC DualSense Feedback, lines 8-38](https://github.com/Adudumax/ACC-DualSense-Feedback/blob/0c84c1901842fa1b864a3445226ddd64f991ffad/src/ACCDualSenseFeedback/Hardware/DualSense/DualSenseReportBuilder.cs#L8-L38)).

**Call.** Microsoft recommends `WriteFile` for continuous output reports, rather than `HidD_SetOutputReport` ([Sending HID reports](https://learn.microsoft.com/en-us/windows-hardware/drivers/hid/sending-hid-reports)).

### Byte map

Offsets count from the report ID at byte 0. Names and unlabelled fields come from the community [DualSense data structures](https://controllers.fandom.com/wiki/Sony_DualSense/Data_Structures) page, checked against the [Linux driver](https://github.com/torvalds/linux/blob/09a36f3815fa2b8b490d085bd52abe1817fe9b25/drivers/hid/hid-playstation.c#L270-L298) and [SDL](https://github.com/libsdl-org/SDL/blob/9a8de4ad52eb405b8a42fb15ed78b64d435c37e0/src/joystick/hidapi/SDL_hidapi_ps5.c#L164-L187) where they cover the field. Rows marked * rest on the wiki alone or on the wiki plus small projects.

| Byte | Field | Values | Enabled by |
|---|---|---|---|
| 0 | Report ID | `0x02` | |
| 1 | Flags 0 | See below | |
| 2 | Flags 1 | See below | |
| 3 | Right motor (light, high frequency) | 0-255 | Rumble flags |
| 4 | Left motor (heavy, low frequency) | 0-255 | Rumble flags |
| 5 | Headphone volume | 0-`0x7F` | Byte 1 bit 4 |
| 6 | Speaker volume | 0-255; PS5 uses `0x3D`-`0x64`* | Byte 1 bit 5 |
| 7 | Microphone volume | 0-`0x40` | Byte 1 bit 6 |
| 8 | Audio routing | Bits 4-5 choose the output path | Byte 1 bit 7 |
| 9 | Mute light | 0 off, 1 on, 2 pulse* | Byte 2 bit 0 |
| 10 | Power saving and mutes | Bit 4 mutes the mic; bit 7 mutes haptics* | Byte 2 bit 1 |
| 11-21 | **Right trigger (throttle) effect** | 1 mode byte, then 10 parameter bytes | Byte 1 bit 2 |
| 22-32 | **Left trigger (brake) effect** | Same layout | Byte 1 bit 3 |
| 33-36 | Host timestamp* | 32-bit, echoed back in the input report | |
| 37 | Strength reduction* | Low nibble: rumble and haptics. High nibble: triggers. 0 is full strength | Byte 2 bit 6 |
| 38 | Audio control 2 | Bits 0-2: speaker pre-gain | Byte 2 bit 7 |
| 39 | Flags 2 | See below | |
| 40 | Haptic low-pass filter* | Bit 0 | Byte 2 bit 5 |
| 41 | Unknown | Send 0 | |
| 42 | Lightbar setup | 1 fade in*, 2 fade out | Byte 39 bit 1 |
| 43 | LED brightness | 0 bright, 1 medium, 2 dim | Byte 39 bit 0 |
| 44 | Player LEDs | Bits 0-4; bit 5 skips the fade* | Byte 2 bit 4 |
| 45-47 | **Lightbar red, green, blue** | 0-255 each | Byte 2 bit 2 |

### Flag bits

| Bit | Byte 1 (flags 0) | Byte 2 (flags 1) | Byte 39 (flags 2) |
|---|---|---|---|
| 0 | Rumble emulation, original style | Mute light | LED brightness |
| 1 | **Select rumble, not audio haptics** | Power saving and mutes | Lightbar setup |
| 2 | **Right trigger** | **Lightbar colour** | Rumble emulation, improved style |
| 3 | **Left trigger** | Release LEDs | Second rumble selector* |
| 4 | Headphone volume | Player LEDs | |
| 5 | Speaker volume | Haptic low-pass filter* | |
| 6 | Microphone volume | Strength reduction* | |
| 7 | Audio routing | Audio control 2 | |

### What each feature needs

| Goal | Byte 1 | Byte 2 | Byte 39 |
|---|---|---|---|
| Both triggers, rumble state unmarked | `0x0C` | `0x00` | `0x00` |
| Lightbar colour only | `0x00` | `0x04` | `0x00` |
| Wake the lightbar, once after connecting | `0x00` | `0x00` | `0x02`, with byte 42 = `0x02` |
| Rumble, firmware 2.24 or later | `0x02` | `0x00` | `0x04` |
| Rumble, older firmware | `0x03` | `0x00` | `0x00` |

- **Lightbar.** Linux notes that "in USB the lightbar is not on by default" and runs the setup step once ([lines 1677-1700](https://github.com/torvalds/linux/blob/09a36f3815fa2b8b490d085bd52abe1817fe9b25/drivers/hid/hid-playstation.c#L1677-L1700)). ACC DualSense Feedback also sends it only once, because repeating it "would fight the RGB colour" ([lines 83-85](https://github.com/Adudumax/ACC-DualSense-Feedback/blob/0c84c1901842fa1b864a3445226ddd64f991ffad/src/ACCDualSenseFeedback/Hardware/DualSense/DualSenseReportBuilder.cs#L83-L85)).
- **Firmware version.** Read feature report `0x20`; the version is a little-endian 16-bit value at bytes 44-45 ([SDL, lines 435-448](https://github.com/libsdl-org/SDL/blob/9a8de4ad52eb405b8a42fb15ed78b64d435c37e0/src/joystick/hidapi/SDL_hidapi_ps5.c#L435-L448)). SDL uses improved rumble from 2.24 (`0x0224`), Linux from 2.21 ([lines 1804-1806](https://github.com/torvalds/linux/blob/09a36f3815fa2b8b490d085bd52abe1817fe9b25/drivers/hid/hid-playstation.c#L1804-L1806)). Using 2.24 is the safe choice. The "06.41" in the trigger report below is most likely `0x0641` in this field (**inferred**), so well past both.

### What persists without resending

| Feature | Persists? | Evidence |
|---|---|---|
| Trigger effects | Yes | One write held in 743 of 745 input reports over 3 seconds, on firmware 06.41 (**reported**, [source](https://agents.stackoverflow.com/tils/371f8491-3f08-4803-a9c3-b1a41363e0dc?tag=dualsense)). DSZ leaves the flag unset so "the firmware keeps the effect it has" ([output.rs, lines 22-25](https://github.com/MaximumFreak/dsz/blob/6d60e23d0bdeaa38808ff74e4648463f4d6e3f64/crates/ds-proto/src/output.rs#L22-L25)) |
| Lightbar, player LEDs, mute light | Yes | Linux flags and sends each only when it changes ([lines 1322-1434](https://github.com/torvalds/linux/blob/09a36f3815fa2b8b490d085bd52abe1817fe9b25/drivers/hid/hid-playstation.c#L1322-L1434)) |
| Rumble | Probably, until told to stop | Linux also sends rumble only on change. Any firmware timeout is **untested** |
| Audio haptics | No | It is a live stream; silence when samples stop |

Two consequences:

- **A crash can leave a trigger stiff (inferred).** Send the off effect on exit, and plan for a crash.
- **Blind resending is harmful.** DSZ resent its state twice a second, which "took a game's haptics, trigger effects and lights back from it". It now never does this while games use the real controller ([device.rs, lines 1969-1976](https://github.com/MaximumFreak/dsz/blob/6d60e23d0bdeaa38808ff74e4648463f4d6e3f64/crates/dsz/src/device.rs#L1969-L1976)). ACC DualSense Feedback does resend every 20 ms ([FeedbackRuntime.cs, line 322](https://github.com/Adudumax/ACC-DualSense-Feedback/blob/0c84c1901842fa1b864a3445226ddd64f991ffad/src/ACCDualSenseFeedback/Runtime/FeedbackRuntime.cs#L322)), but it hides the real controller behind a virtual one.

### Reading back what the controller is doing

USB input report `0x01` reports the trigger state. This lets the app check that its effect is still active. Offsets include the report ID and come from the [community page](https://controllers.fandom.com/wiki/Sony_DualSense/Data_Structures).

| Byte | Content |
|---|---|
| 42 | Right trigger: low nibble is stop location, high nibble is effect status |
| 43 | Left trigger: same |
| 44-47 | The host timestamp from an output report, echoed |
| 48 | Active effect: low nibble right, high nibble left. 0 off or other, 1 feedback, 2 weapon, 3 vibration |

The echoed timestamp could act as a signature: write our own value, and a change means someone else wrote (**inferred, untested**).

## Trigger effects

Each trigger takes 11 bytes: a mode byte `M`, then parameters `P0` to `P9`. The right trigger occupies report bytes 11-21 and the left 22-32.

The encodings come from [Nielk1's trigger effect generator](https://gist.github.com/Nielk1/6d54cc2c00d2201ccb8c2720ad7538db/f73a299fdc52f43be84d39e62734192ad82bb393) (MIT, so reusable with credit). Line numbers below refer to that file. Apple documents the same official set, including sloped and per-position effects, in [GCDualSenseAdaptiveTrigger](https://developer.apple.com/documentation/gamecontroller/gcdualsenseadaptivetrigger). Sony's own header, as shipped with the Steamworks SDK, also lists the same seven modes ([mirror](https://github.com/rlabrecque/Steamworks.NET/blob/ea51b029a5dbcb47a99d3c1fac930b811672ed32/CodeGen/steam/isteamdualsense.h); it carries a Sony confidentiality notice, so do not copy from it).

### Official modes

| Effect | M | Parameters | Use for this project | Lines |
|---|---|---|---|---|
| Off | `0x05` | All 0 | Release the trigger | 139-153 |
| Feedback | `0x21` | Zone encoding: one strength from a start zone (0-9) to the end | Constant weight | 155-196 |
| **Multiple position feedback** | `0x21` | Zone encoding: 10 separate strengths | **Progressive brake weight, any curve** | 283-323 |
| **Slope feedback** | `0x21` | Zone encoding: straight line from start strength to end strength | **Progressive weight, simple form** | 326-364 |
| Weapon | `0x25` | `P0`-`P1` bits for start (2-7) and end (up to 8); `P2` strength - 1 | A click, such as a shift or bite point | 198-237 |
| Vibration | `0x26` | Zone encoding for amplitude; `P8` frequency in Hz | ABS, wheelspin | 239-281 |
| Multiple position vibration | `0x26` | Zone encoding: 10 separate amplitudes; `P8` frequency in Hz | ABS that grows with pedal travel | 366-411 |

Slope and multiple position feedback are the same hardware mode. The slope is calculated in software.

### Zone encoding (modes `0x21` and `0x26`)

Travel is split into zones 0 (released) to 9 (fully pressed). Each zone has a strength of 0 to 8.

| Bytes | Content |
|---|---|
| `P0`-`P1` | Little-endian mask. Bit *n* set means zone *n* is active. Strength 0 means the bit is clear |
| `P2`-`P5` | Little-endian 32-bit value. Zone *n* holds (strength - 1) in the 3 bits at position 3 × *n* |
| `P6`-`P7` | 0 |
| **`P8`** | **Frequency in Hz for `0x26`**; 0 for `0x21` |
| `P9` | 0 |

Test vectors, calculated from those rules for use in unit tests:

| Effect | 11 bytes |
|---|---|
| Off | `05 00 00 00 00 00 00 00 00 00 00` |
| Feedback, strength 5, all zones | `21 FF 03 24 49 92 24 00 00 00 00` |
| Slope, zones 1 to 9, strength 1 to 8 (`0 1 2 3 4 4 5 6 7 8`) | `21 FE 03 40 B4 B1 3E 00 00 00 00` |
| Per-zone `3 4 4 5 6 6 7 7 8 8` | `21 FF 03 DA D8 DA 3F 00 00 00 00` |
| Weapon, zones 2 to 5, strength 6 | `25 24 00 05 00 00 00 00 00 00 00` |
| Vibration from zone 2, amplitude 4, 15 Hz | `26 FC 03 C0 B6 6D 1B 00 00 0F 00` |

The slope vector rounds halves to even, as C#'s `Math.Round` does. Rust's `f32::round` rounds halves away from zero and would give 5 in zone 5.

The fourth row is the resting brake curve in ACC DualSense Feedback ([BrakePedalFeedback.cs, line 10](https://github.com/Adudumax/ACC-DualSense-Feedback/blob/0c84c1901842fa1b864a3445226ddd64f991ffad/src/ACCDualSenseFeedback/Haptics/BrakePedalFeedback.cs#L10)). It is a good first curve to try.

### Where the vibration frequency goes

**The frequency is byte 9 of the 11-byte effect, counting the mode byte as byte 0.** That is the same as `P8`, and byte 20 (right trigger) or 31 (left trigger) of the whole USB report.

| Effect byte | Name here | Right, in report | Left, in report | Content in mode `0x26` |
|---|---|---|---|---|
| 0 | `M` | 11 | 22 | `0x26` |
| 1-2 | `P0`-`P1` | 12-13 | 23-24 | Active zones |
| 3-6 | `P2`-`P5` | 14-17 | 25-28 | Amplitudes |
| 7-8 | `P6`-`P7` | 18-19 | 29-30 | 0 |
| **9** | **`P8`** | **20** | **31** | **Frequency in Hz** |
| 10 | `P9` | 21 | 32 | 0 |

Every other encoder we read puts it in byte 9: Nielk1 (lines 262-279), [the ACC app](https://github.com/Adudumax/ACC-DualSense-Feedback/blob/0c84c1901842fa1b864a3445226ddd64f991ffad/src/ACCDualSenseFeedback/Hardware/DualSense/TriggerEffect.cs#L31-L41), [dualsensectl](https://github.com/nowrep/dualsensectl/blob/d3ae2fa272e1bf9a5c08a0ded3f374b40f7c73ac/main.c#L840-L865), [DSZ](https://github.com/MaximumFreak/dsz/blob/6d60e23d0bdeaa38808ff74e4648463f4d6e3f64/crates/ds-proto/src/trigger.rs#L188-L196), [RenHDrum](https://github.com/trzz1214/RenHDrum/blob/0f6875bd193f215271b6f44fe3566211e7615d6d/src/dualsense/trigger_effect.rs#L196-L212), [DualSense-Haptic-Translator](https://github.com/hoyachoe/DualSense-Haptic-Translator/blob/2cb1cd6e061507db6b7e3f92f2dfd1e4d150f23d/dht_app/dualsense_output_server/DualSenseTriggerWriter.cs#L838-L848) and [FHDS](https://github.com/HamzaYslmn/Forza-Horizon-DualSense-Python/blob/d064a0e8acc3372b54594e652f584297b7611c9d/src/modules/dualsense/adaptive_trigger.py#L63-L68).

[HorizonHaptics](https://github.com/haritha99ch/HorizonHaptics/blob/b88cf1b8198fbdd4974f3d4b3f5dc6690ec42ccb/dualsense/triggers.py#L59-L64) is the only exception. It adds the frequency straight after the six zone bytes, so it lands in byte 7 and byte 9 stays 0. This is almost certainly a bug (**inferred**). FHDS, the project it credits as inspiration, has the same function with two zero bytes in between. So do not treat the feel of HorizonHaptics' ABS as evidence about this mode.

The simpler modes keep their frequency elsewhere: byte 1 for `0x06`, and byte 4 for `0x23` and `0x27`.

### Unofficial modes

Nielk1 warns that these are unofficial and may disappear in later firmware.

| Effect | M | Parameters | Notes | Lines |
|---|---|---|---|---|
| Bow | `0x22` | Start and end mask, strength, snap-back force | Pushes back after the click | 415-459 |
| Galloping | `0x23` | Start and end mask, two beat times, frequency | Two-beat pattern | 461-508 |
| Machine | `0x27` | Start and end mask, two amplitudes (0-7), frequency, period in 0.1 s | Alternates between two vibration strengths | 511-557 |
| Simple feedback | `0x01` | `P0` position 0-255, `P1` strength 0-255 | Finer steps than 8, but no curve | 573 |
| Simple weapon | `0x02` | `P0` start, `P1` end, `P2` strength | | 602 |
| Simple vibration | `0x06` | `P0` frequency, `P1` amplitude, `P2` position | | 631 |
| Limited feedback, limited weapon | `0x11`, `0x12` | As the simple forms, strength up to 10 | No reason to use | 665, 700 |
| Debug | `0xFC`-`0xFE` | | **Never send.** They corrupt the trigger state until the controller is reset | 60-64 |

### Combining resistance with vibration

**There is no mode that does both.** Nielk1 confirms it: "there's no way to mix them" ([comment](https://gist.github.com/Nielk1/6d54cc2c00d2201ccb8c2720ad7538db?permalink_comment_id=5407561#gistcomment-5407561)). These are the options:

| Option | How | Known trade-off |
|---|---|---|
| Swap effects | Hold `0x21`; change to `0x26` while ABS is active, then change back | Weight may drop during ABS. ACC DualSense Feedback does this at 15 Hz with amplitude 2 to 5 before scaling, rising with travel ([lines 16-48](https://github.com/Adudumax/ACC-DualSense-Feedback/blob/0c84c1901842fa1b864a3445226ddd64f991ffad/src/ACCDualSenseFeedback/Haptics/BrakePedalFeedback.cs#L16-L48)) |
| Vibration wall | `0x26` with the top zones at amplitude 8 | HorizonHaptics says those zones "hold at max resistance" ([lines 59-64](https://github.com/haritha99ch/HorizonHaptics/blob/b88cf1b8198fbdd4974f3d4b3f5dc6690ec42ccb/dualsense/triggers.py#L59-L64)). ACC DualSense Feedback says they are "not a second feedback-force layer". **These disagree; untested** |
| Pulse the weight | Keep a resistance mode and move its strength from software. DualSense Gamepad Assist does this ([issue #4 research](https://github.com/benhigham/ace-dualsense-feedback/blob/research/existing-feedback-apps/docs/research/existing-feedback-apps.md)) | Keeps real weight under the pulse, and USB is fast enough. See below |
| Split the jobs | Trigger holds weight; grips carry the ABS buzz | Clean, but the buzz is not under the finger |

### Pulsing the weight from software

**USB is fast enough for a 16-28 Hz pulse.** A [descriptor dump from a real DualSense](https://gist.github.com/dogtopus/894da226d73afb3bdd195df41b3a26aa/5b48011d9801b04df3380ab24dbe1ddd48dcf6b6) lists the HID output endpoint with `bInterval` 6 on a high-speed device. Windows turns that into [32 microframes](https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/usbspec/ns-usbspec-_usb_endpoint_descriptor), which is one report every 4 ms, or 250 a second.

| Pulse | Length of one cycle | Report slots per cycle | Worst timing error, as a share of the cycle |
|---|---|---|---|
| 16 Hz | 62.5 ms | 15 | 6% |
| 20 Hz | 50 ms | 12 | 8% |
| 28 Hz | 35.7 ms | 8 | 11% |

- A plain on-off pulse needs only two writes per cycle. The spare slots allow a shaped attack and release.
- Both triggers travel in the same report, so pulsing both costs no extra writes.
- The limit is more likely to be our timer than USB. Windows' default timer is too coarse for this, so the writer thread needs a high-resolution timer (**inferred**).
- How fast the trigger's motor can follow is **untested**. It may smooth the pulse, or click at each step.

**Does each write restart the effect?** No source says so outright.

- **Resistance (`0x01`, `0x21`): nothing to restart.** It is a fixed force for each position, with no cycle of its own. A new write should simply change the force (**inferred**).
- **Vibration (`0x26`), same values resent: probably not.** The ACC app resends its whole report at least every 20 ms ([line 322](https://github.com/Adudumax/ACC-DualSense-Feedback/blob/0c84c1901842fa1b864a3445226ddd64f991ffad/src/ACCDualSenseFeedback/Runtime/FeedbackRuntime.cs#L322)), including a 15 Hz vibration whose cycle lasts 67 ms. If each write restarted the cycle, it could never finish one (**inferred**).
- **Vibration with a new amplitude or frequency: unknown.** Until it is tested, change these only when the value really changes.

### Safety

RenHDrum limits held resistance to 3-12 seconds and trigger vibration to 40 Hz, "to protect fingers and plastic trigger gears" ([integration notes, line 208](https://github.com/trzz1214/RenHDrum/blob/0f6875bd193f215271b6f44fe3566211e7615d6d/docs/integration/dualsense.md?plain=1#L208)). That is one developer's caution, not a Sony limit. A driving game holds brake weight for much longer overall, so it is worth watching.

## Full haptics through the audio device

### Format

| Property | Value |
|---|---|
| Class | USB Audio Class 1, so Windows uses its built-in driver |
| Output | 4 channels, 16-bit PCM, 48 kHz only |
| Channel layout | Front left, front right, surround left, surround right (`0x33`) |
| USB packets | One per millisecond |

This comes from the [descriptor dump from a real DualSense](https://gist.github.com/dogtopus/894da226d73afb3bdd195df41b3a26aa/5b48011d9801b04df3380ab24dbe1ddd48dcf6b6). [DS5Dongle](https://github.com/awalol/DS5Dongle/blob/f5f454fd3fb4c84734ac4346557f245c0a78658b/src/usb_descriptors.cpp#L208-L330), which imitates the controller, declares the same format.

### Channels

| Channel | Goes to |
|---|---|
| 1 | Headphone left. Keep silent |
| 2 | Headphone right, or the built-in speaker. Keep silent |
| **3** | **Left actuator** |
| **4** | **Right actuator** |

Independent sources agree: [DSZ, lines 254-266](https://github.com/MaximumFreak/dsz/blob/6d60e23d0bdeaa38808ff74e4648463f4d6e3f64/crates/dsz/src/haptics/usb.rs#L254-L266), [DualSenseY, lines 599-635](https://github.com/WujekFoliarz/DualSenseY-v2/blob/43622c8f770116637218a134731a28fde9c3637b/source/audioPassthrough.cpp#L599-L635) and [FHDS, module notes](https://github.com/HamzaYslmn/Forza-Horizon-DualSense-Python/blob/d064a0e8acc3372b54594e652f584297b7611c9d/src/modules/dualsense/haptics.py#L1-L7).

### Opening it on Windows

1. Open the HID device, and read its device container ID.
2. Find the active playback endpoint with the same container ID. Do not match on name: users can rename it, and a second controller has the same one. DSZ does this ([lines 296-308](https://github.com/MaximumFreak/dsz/blob/6d60e23d0bdeaa38808ff74e4648463f4d6e3f64/crates/dsz/src/haptics/usb.rs#L296-L308)).
3. Check that the endpoint has 4 channels. If Windows has it set to stereo, shared mode cannot reach the actuators. DSZ asks the user to set it to Quadraphonic ([lines 392-402](https://github.com/MaximumFreak/dsz/blob/6d60e23d0bdeaa38808ff74e4648463f4d6e3f64/crates/dsz/src/haptics/usb.rs#L392-L402)).
4. Open it with WASAPI in shared, event-driven mode. Write silence to channels 1 and 2.
5. Retry for a few seconds after connecting. The audio device can appear 1 to 2 seconds after the HID device (**reported**, [RenHDrum, lines 24-28](https://github.com/trzz1214/RenHDrum/blob/0f6875bd193f215271b6f44fe3566211e7615d6d/docs/integration/dualsense.md?plain=1#L24-L28)).

Shared mode is the better default. Exclusive mode skips the Windows mixer but blocks every other program from the device ([Exclusive-mode streams](https://learn.microsoft.com/en-us/windows/win32/coreaudio/exclusive-mode-streams)). DSZ already does the WASAPI part in Rust ([wasapi.rs](https://github.com/MaximumFreak/dsz/blob/6d60e23d0bdeaa38808ff74e4648463f4d6e3f64/crates/dsz/src/haptics/wasapi.rs)), so Rust is not a barrier.

### Latency

**Plan for about 90 ms until we measure it ourselves.** The only measurement found, from `ds5-native`, is a median of 92 to 96 ms from "play" to motion over USB, against 30 ms over Bluetooth ([reported](https://github.com/iamkaf/ds5-native/blob/ce587bb26db7a48f0cc6768bb66cd84ec214e673/docs/limitations.md#usb-haptics-latency-is-about-90-ms), firmware 06.30, two controllers). Its author suspects buffering inside the controller, but has not established the cause.

The Windows side alone should add only about 10 to 25 ms (**inferred**), so most of that delay would have to come from somewhere else:

- The Windows audio engine adds 1.3 ms, and the default buffer is about 10 ms ([Low latency audio](https://learn.microsoft.com/en-us/windows-hardware/drivers/audio/low-latency-audio)).
- Smaller buffers work only if the driver offers them. Whether the built-in USB audio driver does for this device is **untested**. `IAudioClient3::GetSharedModeEnginePeriod` will tell us.

Trigger writes take a shorter path: at most about 4 ms until the next USB slot, as [worked out above](#pulsing-the-weight-from-software). Input arrives at the same 250 Hz rate ([SDL, lines 847-856](https://github.com/libsdl-org/SDL/blob/9a8de4ad52eb405b8a42fb15ed78b64d435c37e0/src/joystick/hidapi/SDL_hidapi_ps5.c#L847-L856)).

## Rumble or haptics, never both

Rumble is emulated on the same two actuators that play the audio. Byte 1 bit 1 chooses.

| Byte 1 | Result |
|---|---|
| Bit 1 set | Rumble. Audio on channels 3 and 4 is ignored |
| Bits 0 and 1 clear, byte 39 bits 2 and 3 clear | Audio haptics can play |

- SDL comments bit 1 as "Disable audio haptics", and says "leaving emulated rumble bits off will restore audio haptics" ([lines 717-735](https://github.com/libsdl-org/SDL/blob/9a8de4ad52eb405b8a42fb15ed78b64d435c37e0/src/joystick/hidapi/SDL_hidapi_ps5.c#L717-L735)).
- **Zero is not off.** A report that marks the motor fields, "even at zero, puts the firmware in rumble emulation, and the actuators then ignore the audio" ([DSZ, lines 17-20](https://github.com/MaximumFreak/dsz/blob/6d60e23d0bdeaa38808ff74e4648463f4d6e3f64/crates/dsz/src/haptics/usb.rs#L17-L20)).
- This was seen on a wired DualSense: DSZ's repeated reports killed a game's haptics until it stopped setting those flags (**reported**, [DSZ issue 72](https://github.com/MaximumFreak/dsz/issues/72)).

**ACC DualSense Feedback's report cannot be copied as it is.** It always sends `0x0F` in byte 1, which includes both rumble bits ([line 17](https://github.com/Adudumax/ACC-DualSense-Feedback/blob/0c84c1901842fa1b864a3445226ddd64f991ffad/src/ACCDualSenseFeedback/Hardware/DualSense/DualSenseReportBuilder.cs#L17)). That suits a rumble-only app and would silence full haptics.

### An unresolved disagreement

If ACE is rumbling and we send a trigger-only report (`0x0C`), does the rumble stop?

| Source | Says |
|---|---|
| [SDL](https://github.com/libsdl-org/SDL/blob/9a8de4ad52eb405b8a42fb15ed78b64d435c37e0/src/joystick/hidapi/SDL_hidapi_ps5.c#L732-L735) and [DSZ](https://github.com/MaximumFreak/dsz/blob/6d60e23d0bdeaa38808ff74e4648463f4d6e3f64/crates/ds-proto/src/virtual_pad.rs#L425-L429) | Yes. A report with no rumble flags returns to audio haptics, so the motors stop |
| [HorizonHaptics](https://github.com/haritha99ch/HorizonHaptics/blob/b88cf1b8198fbdd4974f3d4b3f5dc6690ec42ccb/dualsense/main.py#L1-L8) | No. Game rumble carries on "independently alongside the trigger effects" |
| [DS5_Bridge](https://github.com/SundayMoments/DS5_Bridge/blob/ba839b5104ffb775a4f20a3f5426be98b387c1a8/src/controller_output_rumble_state.cpp#L18-L28) | Only bit 0 set with bit 1 clear restores audio haptics |

This decides whether our triggers can coexist with ACE's own rumble. Test it early.

## Do triggers hold while audio streams?

**Probably yes.** The [report about firmware 06.41](https://agents.stackoverflow.com/tils/371f8491-3f08-4803-a9c3-b1a41363e0dc?tag=dualsense) does not blame audio. It says:

- On Windows 10, effects were reset almost at once: about 1 of 750 input reports over 3 seconds showed them active.
- With `XboxService` and `GameInputRedistService` stopped, one write held for 743 of 745 reports.
- It still worked after the services were started again. Triggers, 4-channel haptics, speaker and lights then worked together in a game.
- The author did not find the root cause.

It is a single, unreviewed post on a site for AI agents, so treat it as a lead. Other projects support the same conclusion by driving triggers and audio haptics together over USB: [RenHDrum, lines 149-181](https://github.com/trzz1214/RenHDrum/blob/0f6875bd193f215271b6f44fe3566211e7615d6d/docs/integration/dualsense.md?plain=1#L149-L181), [DualSense-Haptic-Translator](https://github.com/hoyachoe/DualSense-Haptic-Translator/blob/2cb1cd6e061507db6b7e3f92f2dfd1e4d150f23d/dht_app/dualsense_output_server/Program.cs) and HorizonHaptics.

The likely cause is a second writer. The app should read back the active effect (input byte 48), and log when it changes unexpectedly.

## Two programs at once

### Writing

- Windows opens game controllers in shared mode, so several programs can hold the device ([HID architecture](https://learn.microsoft.com/en-us/windows-hardware/drivers/hid/hid-architecture)). Open it with read and write sharing ([example](https://github.com/Adudumax/ACC-DualSense-Feedback/blob/0c84c1901842fa1b864a3445226ddd64f991ffad/src/ACCDualSenseFeedback/Hardware/DualSense/DualSenseHidDevice.cs#L214-L222)).
- Nothing arbitrates. For each flagged field, the last write wins (**inferred** from the flag design, and consistent with DSZ issue 72).
- Programs that flag different fields can coexist, apart from the rumble question above.

Rules for our app:

1. Set flags only for fields we own.
2. Write on change, from one thread, with one app instance.
3. Detect overrides by reading back, and limit how often we reapply. Two programs that both reapply will flicker.
4. Tell users to turn off Steam Input for ACE, and not to run DSX, DS4Windows or similar at the same time.

### Reading

**A game reading input is not affected by our reads or writes.** Windows keeps a buffer of input reports, 32 by default ([input buffers](https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/hidclass/ni-hidclass-ioctl_set_num_device_input_buffers)). Each open handle getting its own copy is **inferred**: many tools rely on it, but the Microsoft pages we read do not say it outright. Over USB, output report `0x02` does not change the input report format (**inferred**).

The real risk runs the other way: something hiding or taking the controller from us. HidHide and virtual controllers do this. [Issue #8](https://github.com/benhigham/ace-dualsense-feedback/issues/8) covers it.

## DSX compared with direct USB

From the [DSX v3 mod system documentation](https://github.com/Paliverse/DSX/blob/9c455132a9b28d92ee54892043a51db7a7a7da48/Mod%20System%20(DSX%20v3)/README.md).

| Feature | Direct USB | DSX |
|---|---|---|
| Trigger modes | All | All official modes, including slope and per-zone, plus Bow, Galloping and Machine |
| Raw trigger bytes | Yes | Partly: `CustomTriggerValue` with 7 bytes |
| Lightbar, player LEDs, mic light | Yes | Yes |
| Rumble | Yes | Yes: duration up to 5 s, one change per 20 ms |
| Haptics | Any waveform, left and right separate | Preset waveform (20-500 Hz) or the game's own audio. **No custom stream, no separate left and right.** Needs DSX 3 Beta 3 |
| Bluetooth | Not in this project | Triggers and lights. Haptics and speaker need DSX+ |
| Setup | None | The user must run a licensed copy of DSX, then turn on the mod connection, which is off by default |
| Connection | HID | Named pipe `\\.\pipe\DSX.Mod.v1`, or the older UDP with JSON |
| Effect lifetime | Until replaced | Dropped about 60 s after the last packet |

**A DSX output is realistic later**, as a triggers, lightbar and rumble version with simpler haptics. This shapes the swappable boundary:

- Pass effects across it by meaning ("these 10 strengths", "vibrate at this amplitude and frequency"), not as raw report bytes.
- Let an output say what it supports, because DSX cannot accept our haptic signal.
- Never run both outputs at once.

DSX offers per-zone and slope weight, so Race Element's lack of weight is not a DSX limit. It most likely comes from the effects it chooses (**inferred**; [issue #4](https://github.com/benhigham/ace-dualsense-feedback/issues/4) covers it).

## What the hardware prototypes must test

Record the controller model, firmware version, Windows build, and whether Steam Input is on, for every run. The first four tests can change the design.

### Can change the design

1. **Do triggers hold while audio streams?** Write each effect once. Log input bytes 42-48 for 10 minutes, with and without a 4-channel stream. Repeat with `XboxService` and `GameInputRedistService` running and stopped.
2. **Does a trigger-only report stop rumble?** Start rumble from a second program, then send `0x0C` reports. Then check the reverse: after rumble, which report brings audio haptics back (`0x0C`, `0x00`, or bit 0 alone), or does it need none?
3. **What does ACE write?** Run ACE with Steam Input on and off, and its vibration setting on and off. Watch for changed trigger effects, a changed echoed timestamp, and haptics cutting out.
4. **How can weight and ABS be combined?** Compare the four options in [Combining resistance with vibration](#combining-resistance-with-vibration). Does weight collapse during `0x26`? Do its top zones really resist?

### Feel

5. **Progressive weight.** Compare slope with hand-made curves. Are the 8 strength steps and 10 zones noticeable? Does mode `0x01`, with 256 steps, feel smoother?
6. **Pulsed weight.** Pulse `0x21` and `0x01` between two strengths at 16, 20 and 28 Hz. Does it feel clean, or does it click or blur? Compare two writes per cycle with a shaped pulse, and log the real gap between writes.
7. **Restarting.** Run `0x26` at 5 Hz, slow enough to count. Resend the same bytes every 4, 20 and 50 ms, then resend with the amplitude changing, then the frequency. Does the beat stay even?
8. **Frequency byte.** Put 20 in byte 9, then in byte 7 instead. We expect only byte 9 to set the rate.
9. **Useful frequencies.** Sweep trigger vibration from 5 to 60 Hz, and the actuators from 20 to 500 Hz. Note where each turns harsh.
10. **Strength reduction.** Does byte 37 scale triggers smoothly enough for a user strength setting?

### Haptics

11. **Channels.** Play a tone on one channel at a time. Confirm 3 is left and 4 is right, and that the speaker stays silent.
12. **Default setup.** On a clean Windows 10 and 11 PC, is the endpoint 4-channel without changes? Does Windows make it the default playback device?
13. **Latency.** Read `GetSharedModeEnginePeriod`. Measure from write to movement with a microphone or accelerometer, in shared and exclusive mode, and compare with the reported 90 ms. Measure a trigger write the same way.

### Robustness

14. **Crash.** Kill the app while a stiff effect and rumble are active. How long does each last, and what clears them?
15. **Input.** Write at the highest rate the device accepts for 10 minutes. Check that ACE's input rate and latency do not change.
16. **Lightbar.** Is the one-time setup step needed over USB, and does our colour survive ACE starting?
17. **Reconnecting.** Unplug and replug during a session. Time how long the HID and audio devices each take to return.
18. **Heat and wear.** After a long stint with constant brake weight, does the trigger weaken or get hot?

## Sources and licences

| Source | Licence | Use |
|---|---|---|
| Nielk1 trigger effect generator | MIT | Can reuse with credit |
| ACC DualSense Feedback, DSZ, DualSenseY-v2, DS5Dongle, HorizonHaptics | MIT | Can reuse with credit |
| SDL | zlib | Can reuse |
| Linux `hid-playstation`, dualsensectl | GPL-2.0 | Facts only, do not copy code |
| DS5_Bridge | AGPL-3.0 | Study only |
| RenHDrum | MIT or Apache-2.0; its documents have a separate licence | Code can be reused with credit |
| DualSense-Haptic-Translator, FHDS | Restricted or custom | Study only |
| Controllers wiki | CC BY-SA | Facts, with credit |
| Sony header in the Steamworks SDK | Sony notice | Do not copy |
