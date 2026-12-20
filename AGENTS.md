# Agent instructions

## Agent skills

### Issue tracker

Issues and specs live in GitHub Issues for `benhigham/ace-dualsense-feedback`, managed with the `gh` CLI. See `docs/agents/issue-tracker.md`.

### Triage labels

The five canonical roles, each using its default label name. See `docs/agents/triage-labels.md`.

### Domain docs

Single-context: one `GLOSSARY.md` and `docs/adr/` at the repo root. See `docs/agents/domain.md`.

## Before opening a pull request

Run these, and fix anything they report. CI runs the same checks.

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --workspace --all-targets --target x86_64-pc-windows-msvc -- -D warnings
scripts/fetch-recordings.sh
cargo test --workspace
```
