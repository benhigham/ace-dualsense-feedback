# Findings: full haptics or rumble?

For [issue #10](https://github.com/benhigham/ace-dualsense-feedback/issues/10). **Resolved: haptics.** Measured on the bench, compared blind, then driven in live ACE. Raw results: [RESULTS.md](RESULTS.md).

**Setup:** the maintainer's DualSense on USB (firmware 0630), on the Windows PC, over three sessions in December 2026. Game audio went to a separate device (FiiO K11) throughout; the controller was never Windows' default output.

## The answer

**Haptics for every grip effect, with rumble as the fallback.**

- **Haptics felt better.** They won the blind A/B for every event except collision. In ACE they gave more detail and texture, above all for kerbs, road, slides and scraping along a wall. Upshifts felt good, and better still in exclusive mode.
- **The delay isn't a problem.** In exclusive mode haptics arrive about 15 ms before rumble does. Even shared mode (about 89 ms) felt in sync while driving.
- **Stream in exclusive, event-driven mode by default.** It is the fastest mode, and it didn't stutter (the `wasapi` crate warns that it can on Windows' USB audio driver). Offer shared mode as a setting, because exclusive mode holds the controller's sound output (see "Player setup").
- **The one weak spot is a head-on collision.** It is too subtle as haptics, and rumble did it better. The actuators have the power (see "Strength"), so this is left to designing the effects.

## Delay

From the program handing over the burst (audio written to Windows, or the rumble report written) to the controller's own accelerometer seeing it move. The controller lay flat on a table, untouched. Medians over 10 or 20 trials:

| Mode | Haptics | Rumble, same session |
| --- | --- | --- |
| Shared (10 ms period) | 88–91 ms, but 62 ms in two runs | 72 ms |
| Low-latency shared (`IAudioClient3`) | 88 ms | 72 ms |
| Exclusive, event driven (3 ms period) | 59–60 ms, but 34 ms in one session | 52–76 ms |
| Exclusive, polling (3 ms period, 2 queued) | 59 ms | 76 ms |

- **Low-latency shared mode gains nothing.** The engine wouldn't run the controller below a 10 ms period.
- **Exclusive mode saves 30 ms.** It held at 59–60 ms across four fresh streams and after rumble reports. Spreads were tight: 58 to 62 ms.
- **Rumble is slow too.** Its median was 72–76 ms, ranging from 68 to 88 ms. Its readings step by 4 ms, so the controller probably applies the report on a 4 ms tick. The motors also take time to spin up. One session's 52 ms is unexplained.
- **A state 25–30 ms faster appeared three times and couldn't be reproduced.** Exclusive mode gave 34 ms throughout session 1, and shared gave 62 ms in two runs of session 2. Each time the neighbouring runs were at the normal level. Restarting the stream and sending rumble first don't bring it on. The only lead is that both fast shared runs came after Windows' audio enhancements setting was changed while the app ran.
- **The delay wasn't noticed.** On the bench it was "very slight… probably not a cause for concern". In ACE, driven in shared mode, everything felt in sync.

## Strength

The latency test also records how hard the controller moved: the largest change from rest, in raw accelerometer counts (about 8,192 per g).

| Burst | Shared | Exclusive, event driven | Rumble |
| --- | --- | --- | --- |
| 60 Hz, 150 ms, full level | 12,200–12,600 | 12,400–12,600 | 3,100 |
| 45 Hz, 150 ms, full level | 5,400–5,500 | 5,500 | |

- **Every mode delivers the same strength.** Exclusive mode doesn't boost the signal, and Windows' enhancements (on or off) don't weaken it.
- **Haptics move the controller about four times as hard as rumble.** That was over a 150 ms burst, which may not give the motors time to reach full speed, so it isn't a final comparison of the two.
- **Why exclusive felt "amplified", with more of a "clunk" on upshifts, is most likely timing:** the same push, 30 ms sooner. With enhancements switched off, shared mode felt the same as exclusive. That session also measured shared at 62 ms, the fast state.
- **Windows' volume for the controller doesn't reach the haptics.** It was at 0% for the first session and haptics still played. At 100% nothing changed.
- **The latency graph's flat tops weren't clipping.** The graph capped its own scale (fixed). The synth does cap its output at full scale, so effects that overlap can clip; no limiting was tried.

## Bench

Blind A/B, one vote per event (the plan asked for three):

| Event | Haptics better | Rumble better |
| --- | --- | --- |
| Kerb, left | 1 | |
| Kerb, right | 1 | |
| Road texture | 1 | |
| Slide | 1 | |
| Upshift | 1 | |
| Collision | | 1 |
| Lap | 1 | |

Rumble's road texture was turned down from 0.15 to 0.05: at 0.15 it felt like a constant vibration through the hands. Rumble's upshift ran too long, but its length is shared with the haptic upshift in this prototype, so it was left alone. V1 needs separate lengths.

## Live ACE

- **Haptics give more detail and texture,** especially for the long-running effects: road, kerbs, slides and scraping along a wall.
- **Upshifts feel good as haptics.** They could be more of a satisfying "clunk", and in exclusive mode they were.
- **Head-on collisions are too subtle and too short as haptics.** Rumble's longer, deeper vibration worked better for them. A big hit should come through harder than a small one.
- **ACE's own waveforms work** played as they are. Our effects felt a little more detailed overall; ACE's had a lot of road detail.
- **Switching between haptics, rumble and off with the mute button was clean.**
- **The triggers held** (the "What should the brake and throttle triggers feel like?" curve) while haptics streamed: no dropouts, and no effect changed by itself.
- **Neither ACE's controls nor the PC's sound were disturbed.**

## Player setup

- **ACE's vibration sliders must be at 0.** With them up, Steam writes to the controller constantly. The app takes the controller back each time, and the vibration comes through, but wrong. At 0, other programs wrote 31 times in a whole session, all taken back with nothing felt. The steady stream of writes gives the app a way to detect ACE's rumble still being on. What each slider does on its own wasn't tested.
- **The controller's sound output is four channels already.** Windows offers only Quadraphonic for it, and it was set without being asked. So the stereo case doesn't arise, and players have nothing to set there.
- **Exclusive mode holds the controller's sound output.** While the app streams, nothing else can play through the controller's speaker or headphone jack. This is how Windows' exclusive mode works; it wasn't tested. Players who plug headphones into the controller would need shared mode.
- **Windows' audio enhancements can't be read the obvious way.** The endpoint's `Disable_SysFx` property said "on" while Windows showed them off. Enhancements only touch shared mode, and they didn't change strength; whether they change delay is unclear (see the fast state above).

## Left open

- **Head-on collisions:** a stronger haptic effect that grows with the impact, or switching to rumble just for heavy hits. Switching is clean, and rumble stops the moment a report without rumble is sent.
- **The fast state:** what makes the delay 25–30 ms shorter, and whether the app can bring it on.
- **Limiting** when effects overlap.
- **Our effects or ACE's waveforms,** or a mix: both worked.
- **Detecting enhancements** and ACE's rumble, for player setup.
