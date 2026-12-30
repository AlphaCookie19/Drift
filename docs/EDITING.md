# Changing Drift

Where to look for what. [DESIGN.md](DESIGN.md) explains how the parts work together, and every file says at its top what it is for.

## Where things are

| To change | Look in |
|---|---|
| What the assistant can do, and what it has to ask for first | `crates/core/src/deeds.rs` |
| What Claude is told about Drift, and what it is asked | `crates/core/src/brain.rs` |
| Slack and Google Sheets: what is allowed there, and what has to be asked | `crates/core/src/apps.rs` |
| Quick notes, and the words for them | `crates/core/src/notes.rs` |
| “Hey Drift”, and what is said with it | `crates/core/src/hearing.rs`, `crates/shell/src/wake.rs` |
| ChatGPT, through Codex | `crates/core/src/codex.rs`, `run_codex` in `crates/shell/src/brain.rs` |
| The other AIs: their addresses, models and limits | `crates/core/src/agent.rs`, `run_other` in `crates/shell/src/brain.rs` |
| How each of those things is done in Windows | `crates/platform/src/hands.rs` |
| How it reads and presses what is in a window | `crates/platform/src/eyes.rs` |
| Dictation: the speech model, and when it listens | `crates/core/src/hearing.rs`, `crates/shell/src/hear.rs` |
| The pointer with the wind trail | `crates/core/src/pointer.rs`, `crates/platform/src/pointer.rs` |
| How a pill on the bar looks | `crates/shell/src/views/bar.rs` |
| The panel of the greeting | `crates/shell/src/views/home.rs` |
| The settings window | `crates/shell/src/views/settings.rs` |
| Which settings there are, and what they start with | `crates/core/src/config.rs` |
| Colours and themes | `crates/shapes/src` |
| Where the pills and panels go | `crates/shell/src/layout.rs` |
| Clicking and dragging | `crates/shell/src/input.rs` |
| What is playing | `crates/platform/src/media.rs` |
| “What did I miss?”, and being away | `crates/core/src/missed.rs` |
| Numbers that were on the Windows taskbar before | `crates/platform/src/buttons.rs` |
| Badges on app icons, and the icons next to the clock | `crates/platform/src/tray.rs` |
| Live calls: what is said to Gemini, and what counts as a yes | `crates/core/src/live.rs` |
| “Hey Drift” | `crates/shell/src/wake.rs`, and what counts as it in `crates/core/src/hearing.rs` |
| Live calls: how they run | `crates/shell/src/call.rs` |
| Live calls: microphone and speakers | `crates/platform/src/voice.rs` |
| Going to the tab that plays | `crates/platform/src/tabs.rs` |
| Setups such as “start work” | `Setup` in `crates/core/src/config.rs`, `start_setup` in `crates/shell/src/brain.rs` |
| Time zones of the second clock | `crates/core/src/zones.rs` |
| Where updates come from | `REPO` in `crates/core/src/release.rs` |

## A new setting

1. Add it to its section in `config.rs`, with a value under `Default`. Old settings files keep working: what is missing gets that value.
2. Add a line for it on its page in `views/settings.rs`.
3. Read it as `st.cfg` where it matters.

## Something new the assistant can do

1. Add it to `Deed` in `deeds.rs`: its tool, the words for it, and how much care it needs. The compiler then points at every other place that has to know.
2. Do it in `hands.rs`, or in `crates/shell/src/talk.rs` if it is about Drift itself.
3. Add a test at the end of `deeds.rs`.

## Before it is kept

```
cargo fmt --all
cargo clippy --workspace --all-targets
cargo test --workspace
```

GitHub runs the same three on every push. Then add a line to `CHANGELOG.md`.

Keys, passwords and logins do not belong in this repository. Drift uses the login of Claude Code on each computer.
