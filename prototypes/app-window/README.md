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

**D, Unfold with a bigger view** is the pick: B's column, with C's looping timeline and a drawing of whichever section is open behind a **Bigger** button. The wording was rewritten for players who don't know our terms, in every variant; the first commit has the original.

**Starting a test:** anything on a trigger starts when you squeeze it. Anything in the grips counts down from 3, then repeats.
