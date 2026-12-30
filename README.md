<h1 align="center">Drift</h1>
<p align="center"><b>A taskbar for Windows 11 that you can talk to.</b></p>
<p align="center">Say what you want, and it does it: open your work apps, find a video, tidy up your downloads, tell you what you missed.</p>
<p align="center"><a href="https://github.com/AlphaCookie19/Drift/releases/latest">Download</a> · <a href="CHANGELOG.md">What is new</a> · <a href="docs/EDITING.md">Change it</a></p>

![Drift at the bottom of the screen, opening the work apps, turning the music down and setting a timer after being asked to](docs/pictures/talk.webp)

Drift takes the place of the taskbar with a floating bar of glass islands, and puts an assistant into it. You choose which AI does the
work, also one that runs on your own computer for free. It is one small program written in Rust, without a browser engine and without
an account.

> **State: early.** It works on the computers of its maker, but it is young. `drift.exe --try` runs it next to your normal taskbar, so you
> can look around first.

## Talk to your computer

| You say | It does |
|---|---|
| “Hey Drift” | begins a live call, hands free |
| “Start work” | opens the apps and sites you chose for that, and leaves alone what is open already |
| “Go to YouTube and play a lo-fi mix” | searches and plays it in the tab you have |
| “What did I miss?” | sums up the notifications of the last day |
| “Hey Drift, take note that Anna wants the guide” | saves it with the time, without a call |
| “Draft a reply to this email” (after you copied it) | writes it, ready to paste with <kbd>Ctrl</kbd>+<kbd>V</kbd> |
| “Post in the plans thread on Slack that I'm on it” | shows you the message and sends it after your yes (Claude only) |
| “Add 15 minutes of admin to my timesheet” | finds the Google Sheet, shows you the row, and writes it after your yes (Claude only) |
| “I'm going AFK” | marks you as away and counts how long |
| “Turn Spotify down and set a timer for 20 minutes” | does both |
| “Move the PDFs from Downloads to Documents” | shows you the files and asks first |

| It tells you what you missed | It asks before it deletes |
|---|---|
| ![The answer to “What did I miss?”](docs/pictures/missed.webp) | ![A question with the names of three files, and the buttons No and Delete](docs/pictures/asks.webp) |

**Three ways to ask.** Press the wave button, or say “Hey Drift”, and just talk. Press the microphone or <kbd>Win</kbd>+<kbd>J</kbd> to
dictate. Or type.

**It asks before anything risky.** Deleting files needs a second yes. It is told to stay away from banking and passwords, and a Stop button
is always there.

## Choose your AI

Settings → AI → *Who does the work*. All of them get the same tools and the same questions.

| | Cost | How it connects | Where it runs |
|---|---|---|---|
| **Claude** | paid plan | your login, through [Claude Code](https://claude.com/claude-code) | Anthropic |
| **ChatGPT** | free or paid plan, as OpenAI allows | your login, through [Codex](https://github.com/openai/codex) | OpenAI |
| **Gemini** | free key | [API key](https://aistudio.google.com/apikey) | Google |
| **DeepSeek** | paid by use | [API key](https://platform.deepseek.com/api_keys) | DeepSeek, in China |
| **Offline** | free | [Ollama](https://ollama.com), no key | **your own computer** |

<img src="docs/pictures/brains.webp" width="420" alt="The menu to switch between Claude, ChatGPT, Gemini, DeepSeek and Offline, with what is left of each">

Click the sign of the AI on the bar to switch to another one. The menu also shows what is left, as far as the service tells.

**Slack and Google Sheets** work through the connectors of your own Claude account. Connect them at
[claude.ai](https://claude.ai/customize/connectors), and Google Drive too, which finds sheets by name. Then switch them on under
Settings → AI. They are off at first, Drift always asks before it sends or writes, and it cannot delete anything there.

Live calls use Gemini to listen and speak, with a free key from Google. Whoever you chose above does the work.

## The rest of the bar

- **Setups.** As many as you like, such as “start work” and “start video”. Their apps stand together on the bar, and a group moves when you
  drag its line.
- **AFK button.** One click, and it shows since when you are away. When you are back it says how much came in.
- **Player.** Play, skip, mute and volume for what is playing, in the browser too.
- **Two clocks** for two time zones, a calendar, a timer and to-dos.
- **AI limits.** How much is left of your Claude and Codex plans, and when they start over.
- **Everything from Smooth:** Start and search, Alt+Tab with live windows, what you copied, screenshots, quick settings, themes that follow
  your wallpaper, and 16 languages for most of the program.

| Your day | In light | Quick settings |
|---|---|---|
| ![Music, timer, what you copied, and the calendar](docs/pictures/home.webp) | ![The same in the light theme](docs/pictures/home-light.webp) | ![Wi-Fi, Bluetooth, sound, brightness and more](docs/pictures/quick.webp) |

The pictures are drawn by Drift itself, with made-up names and messages.

The pills can stand on the left, in the center or on the right, and in the size you like.

## Get it

1. Download `drift.exe` from the [latest release](https://github.com/AlphaCookie19/Drift/releases/latest). Is there none yet? Then
   [build it](#build-it).
2. Open it. Windows may warn you, because the program is not signed: *More info*, then *Run anyway*.
3. Open Settings → AI and choose who does the work.

```
drift.exe --try        beside the Windows taskbar; the only key taken is Win+J
drift.exe              the real thing
drift.exe --quit       ends it
drift.exe --restore    brings the Windows taskbar back
```

Needs Windows 11 on x64. If Drift crashes, a small second process gives you the Windows taskbar back. Quit Smooth first: both replace the
same taskbar.

## What leaves your computer

- There is no account and no tracking. Keys are encrypted by Windows and stay on your computer. The ChatGPT login stays in Drift's own folder there.
- “Hey Drift” and dictation are heard on your computer, with [whisper.cpp](https://github.com/ggml-org/whisper.cpp).
- Quick notes are a text file in your documents. A note taken with “Hey Drift” is written down on your computer and goes nowhere.
- In a live call your voice goes to Google. With a free key Google may use what it gets to improve its products.
- What you ask, and what Drift reads on a page or from the clipboard to do it, goes to the AI you chose. With Offline, and without a live call, that is nobody.
- Slack and Google Sheets are only touched when you switch them on. What Drift reads there goes to Claude, and in a live call what it tells you goes to Google, too.
- GitHub is asked for new versions, unless you switch that off.

## Build it

Get [Rust](https://rustup.rs) and the Visual Studio C++ build tools, then run `cargo build --release`. The program is then
`target\release\drift.exe`. [docs/EDITING.md](docs/EDITING.md) says where to change what, and [docs/DESIGN.md](docs/DESIGN.md) explains how
the program works.

<details><summary>Making a release</summary>

1. Raise `version` in `Cargo.toml`, run `cargo check`, and add the version to `CHANGELOG.md`.
2. Commit, then push a tag such as `v0.10.0`. GitHub builds the release, and running copies offer it within six hours.

</details>

## Thanks and licence

Drift is a modified version of [Smooth](https://github.com/fursonek/smooth) by fursonek and its contributors, forked from version 0.6.0
(commit f8599a8) on 28 December 2026. The bar, and most of what makes it feel good, is their work.

[GNU GPL, version 3](LICENSE), like Smooth. The crates `motion`, `shapes` and `compose` are also under MIT or Apache 2.0. Weather data by
[Open-Meteo](https://open-meteo.com), CC BY 4.0.
