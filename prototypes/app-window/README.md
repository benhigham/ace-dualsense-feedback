# Prototype: what the app looks like

**Throwaway code.** It answers [issue #29](https://github.com/benhigham/ace-dualsense-feedback/issues/29): what does the app look like, and how does it keep plug and play simple while letting keen players compose their own feel? ACE and the controller are faked, and nothing is saved.

```sh
cargo run                  # or: cargo run -- --variant B
```

The yellow bar isn't part of any design. It switches variant (or use the left and right arrow keys) and pretends to be ACE and the controller.

| Variant | Idea |
| --- | --- |
| **A, Pages** | Side navigation. Home holds the status, presets and gains. Feel, Try it and Settings are for players who go looking |
| **B, Unfold** | One narrow column, no navigation. Each gain opens to the effects it scales, and each effect opens to its fine tuning |
| **C, Workbench** | The controller is the menu. A scenario loops on a timeline while an inspector changes what it feels like |

`cargo test` draws the variants off-screen into `target/shots`.

**D, Unfold with a bigger view** is the pick: B's column, plus a **Bigger** button that opens two sections beside it:

- **Setting:** the part being changed, its graph, and what the setting does, with a picture of a low and a high value. The pictures come from the feel model with only that setting changed. In the small window the same explanation opens from the **?**.
- **Test drive:** the whole controller over a looping scenario, with C's timeline.

**Starting a test:** anything on a trigger starts when you squeeze it. Anything in the grips counts down from 3, then repeats.

**Wording:** labels can be technical, more so the deeper you go. The explanation has to make sense to anyone. Changed in every variant; the first commit has the original wording.

**Outcome:** D is the design. Still to fix in the build: the proportions of the line drawings. The kerb and road choices ended as ACE or Custom; playing both together was dropped.

**Borrowed from:** Gran Turismo 7's car settings (technical label and unit; what it is, higher, lower, side effects, usual values) and Sony's PlayStation Accessories app (triggers from the side, the rest from the front, line art, a curve that follows the real input).
