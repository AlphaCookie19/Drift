# Drift

A taskbar replacement for Windows 11, based on [Smooth](https://github.com/fursonek/smooth) by fursonek and its contributors.

This is a modified version. It was forked from Smooth 0.6.0 (commit f8599a8) on 28 December 2026. So far it has a new name, its own
settings folder and its own updates. An assistant lives in the bar: dictate or type what you want, and Claude does it through your own Claude Code. Speech becomes text on your computer, with [whisper.cpp](https://github.com/ggml-org/whisper.cpp) (MIT). Live calls are planned.

## Trying it

```
drift.exe --try        beside the Windows taskbar; the only key taken is Win+J
drift.exe              the real thing
drift.exe --quit       ends it
drift.exe --restore    brings the Windows taskbar back
```

Needs Windows 11 on x64. Quit Smooth first: both replace the same taskbar.

## Building it

Get [Rust](https://rustup.rs) and the Visual Studio C++ build tools, then run `cargo build --release`. The program is then
`target\release\drift.exe`. GitHub also builds it on every push, under *Actions*.

## A new version

1. Raise `version` in `Cargo.toml`, run `cargo check`, and add the version to `CHANGELOG.md`.
2. Commit, then push a tag such as `v0.1.1`. GitHub builds the release, and running copies offer it within six hours.

## Licence

[GNU GPL, version 3](LICENSE), like Smooth. The crates `motion`, `shapes` and `compose` are also under MIT or Apache 2.0.
[docs/EDITING.md](docs/EDITING.md) says where to change what. [docs/DESIGN.md](docs/DESIGN.md) is Smooth's own explanation of how the program works. Weather data by [Open-Meteo](https://open-meteo.com), CC BY 4.0.
