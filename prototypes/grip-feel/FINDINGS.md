# Findings: how the grips feel

For [issue #17](https://github.com/benhigham/ace-dualsense-feedback/issues/17). **Resolved: every grip effect has a chosen version.** Raw results: [RESULTS.txt](RESULTS.txt).

**Setup:** the maintainer's DualSense on USB and the Windows PC, 19 and 20 December 2026. Felt on made-up events and recorded drives, then driving ACE, including at Spa.

## The effects

| Effect | Chosen | Why |
| --- | --- | --- |
| Gear shifts | **Clunk:** a 170 Hz click, then a 62 Hz body, 70 ms. Downshifts at 60% | Won its blind test |
| Collisions | **Slam:** 60 Hz, up to 700 ms. Harder hits are stronger, longer and rougher | "Strong and long enough as haptics, felt even better than rumble" |
| Grass and gravel | **Churn:** deep rolling noise around 58 Hz that swells and sinks | "Rough enough, feels good" |
| Kerbs | **ACE's waveform,** on the side that's on the kerb | Ours was "a bit too vibrate-y"; ACE's "more natural and defined" |
| Road texture | **ACE's waveform** | Very close. Ours lacked definition; both together was perhaps too much |
| Front and rear slides, engine build | Unchanged from [issue #19](https://github.com/benhigham/ace-dualsense-feedback/issues/19) | Engine is subtle, but right next to everything else |
| Mixing | **Add everything, and cut off what doesn't fit** | Picked in both blind tests, against limiting and against effects giving way |

Blind votes were few: one or two per effect, except road (both together 4, ACE's 3). Kerbs split one each between ACE's and both together. Where the votes don't settle it, the choice is the maintainer's, after driving.

**Levels** (master 0.80): shift 0.90, collision 1.00, off the track 0.90, ACE's kerb waveform x 1.40, ACE's road waveform x 0.60, front slide 0.45, rear slide 0.80, engine 0.03.

## Why the old collision was too weak

Two causes, both fixed:

- **The tone.** The controller moves far more at some frequencies than others, and the old knock was at 35 Hz. Measured with its own accelerometer, held in the hands:

  | Hz | 25 | 35 | 45 | 50 | 55 | **60** | 65 | 70 | 80 | 90 | 115 | 170 | 230 |
  | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
  | g | 0.10 | 0.11 | 0.36 | 0.50 | 0.77 | **1.04** | 0.89 | 0.72 | 0.50 | 0.38 | 0.25 | about 0.14 | 0.04 |

  Effects that need force belong at 55 to 70 Hz. This is movement, not feel: hands are more sensitive to higher tones, so the 170 Hz front slide is still clear.
- **The strength.** It reached its maximum at 6 g, and real hits run from 5 to 168 g.

## How hard a hit is

- **A jump of more than 3 g** in horizontal G within about 40 ms starts a hit.
- **The change in `localVelocity`** over the same 40 ms says how hard it was: below 0.5 m/s is ignored, and 9 m/s is full strength, on a square root curve. Light taps gave 0.7 to 3 m/s, and crashes 8 to 12.
- **Why not peak G:** it lasts a frame or two, and often comes after the first contact. The app looks every 4 ms, so it can miss the peak, but the change in velocity stays.
- **The strength may grow for 80 ms** after the hit starts. After that, a blow at least 30% stronger starts a new hit, and after 250 ms any blow does.
- **No kerb or bump was taken for a hit** in the four recorded stretches without a collision.
- **Side:** from the direction of the change. Lateral G and sideways velocity are positive to the left, so a push to the left is a hit from the right.

## Reading the surface

**ACE says what's under the tyres.** `kerbVibration` is a sawtooth whose height and length (in metres of road) depend only on the surface:

| Height | Length | Surface | Known from |
| --- | --- | --- | --- |
| 0.10 | 0.6 m | Grass and gravel | Recordings; confirmed driving |
| 0.10 | 0.5 m | Low kerbs | Recordings; the maintainer saw it on kerbs |
| 0.15 | 0.5 m | Kerb of some kind, rare | Recordings |
| 0.30 | 0.8 m, sometimes about 2 m | Ordinary kerbs | Recordings |
| 0.50 | 3 m | One surface at the Nordschleife, probably the Karussell's concrete | Recordings |
| 0.60 | 0.8 m | Tall kerbs | Spa. Inferred: the prototype misread them, but every reading fits |

- **Grass and gravel can't be told apart,** and share one effect. The earlier prototypes took both for a faint kerb, which is why they weren't aggressive enough.
- **Low kerbs feel faint, and that's right:** ACE's waveform is played at its own strength.
- **The painted run-off at Eau Rouge and Raidillon gives nothing.** The prototype found no kerb waveform there, so it's treated as plain track and only road texture plays.
- **How rough it is off the track** comes from suspension speed on each side.
- **The kerb's side** comes from suspension speed too. In the two kerb recordings it picked the intended side 70 to 72% of the time, both sides about 22%, and the wrong side 6 to 8%.

## Mixing

- **Effects rarely exceed full scale:** 1.3% of the time in the 251 km/h crash, and 0.3% or less in the other five stretches. (Measured with the chosen versions.)
- **The engine build still gives way** to kerbs, slides, shifts and hits by 80%, as in issue #19. Nothing else gives way.
- **Everything could still be picked out** in ACE and on the recorded drives: "a pretty good sense of what was happening with the car, even when there are multiple effects at once".

## Rumble

Tried for every effect, and good enough as the fallback. It has its own lengths: shifts 40 ms (haptics 70), the hardest hit 600 ms (haptics 700). The front slide is on the light motor and the rear on the heavy one. There is no engine. Haptics never hand over to rumble for heavy hits.

## Left open

- **ACE's waveforms reach the grips in 4 ms steps,** smoothed. That felt right. V1 could also redraw the kerb sawtooth from the surface, speed and height.
- **Other tracks** may have surfaces not seen yet. An unknown low waveform is treated as off the track.
