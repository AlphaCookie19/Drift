# Changes

What is under a version here becomes the text of its release, and what the program shows before it updates.
What changed in Smooth before Drift began is in [docs/SMOOTH-CHANGELOG.md](docs/SMOOTH-CHANGELOG.md).

## 0.12.0

### New

- Slack and Google Sheets, when Claude does the work. Switch them on under Settings, AI; both are off at first. They go through the connectors of your own Claude account, so there is no clicking around in a window: “Answer in the plans thread in general that I am on it”, or “add 15 minutes of admin to my timesheet”.
- Reading just happens. Before Drift sends a message or writes into a sheet it shows you where and what, and waits for your yes. It cannot delete anything there, and other connectors of your account stay out of reach.
- “Fill in my timesheet as usual”: the first time Drift asks how that goes and keeps it in your quick notes, on your computer. The next day it knows. To change it, edit the note.
- When a sheet is for another month than this one, the question says so.
- What the connected apps can do is looked up only when you ask for it, so other requests use hardly more of your limit than before.

## 0.11.0

### New

- Quick notes. Say “Hey Drift, take note that Anna wants the guide” in one breath, and it is saved with the time. No call begins, and what you said stays on your computer. It works in a call and by typing, too. “Hey Drift, what did I note today?” tells them, and My notes, behind the sign of the AI on the bar, opens the list. It is a text file in your documents: Drift notes.txt.
- What you copied can be worked on. Copy a text, then ask Drift to make it shorter, correct it, translate it or draft a reply to it. The new text is copied for you: press Ctrl+V.

### Better

- Whatever you say in the same breath as “Hey Drift” is no longer lost: the call begins with it.

## 0.10.5

### Better

- When an AI has run out, or nearly, Drift also says how to switch to another one. This goes for all of them: a limit that is reached, a credit that is used up, and Ollama when it is not running.

## 0.10.4

### New

- A click on the sign of the AI next to the microphone opens a small list to switch to another one, with what is left of each. Or say or type “switch to DeepSeek”, which also works when the one in use has run out. “Type to Drift” is in the same list.

## 0.10.3

### Better

- The AI limits on the bar are those of the AI that does the work, each in its own way: the session and the week for Claude and ChatGPT, the credit that is left for DeepSeek, the requests of today for Gemini, and no limit for the one on your own computer. A click shows the others. Settings, AI, Accounts can keep any of them on the bar.
- The small sign next to the microphone shows which AI does the work: the sun for Claude, GPT for ChatGPT, G for Gemini, DS for DeepSeek, and a screen for the one on your own computer.

## 0.10.1

The first version that Drift can fetch by itself. It has everything of 0.10.0:

- Choose who does the work: Claude, ChatGPT, Gemini, DeepSeek, or a model on your own computer.
- “Hey Drift” begins a call, and “go mute” mutes it.
- App icons count notifications that came since you last looked at the app.

## 0.10.0

### New

- Choose who does the work under Settings, AI: Claude or ChatGPT with your login, Gemini with the free Google key, DeepSeek with a key of its own, or a model that runs on your own computer with Ollama. The list says which are free, which are paid, and which need a key.
- All of them have the same tools, and Drift asks before anything risky whoever it is.
- App icons count notifications that came since you last looked at the app, for apps such as Slack that put no number there themselves.

## 0.9.0

### New

- “Hey Drift” begins a call. A small model on your computer listens for it, and nothing is sent before it hears its name. Settings, AI, switches it off.
- The line before the apps of a setup can be dragged along the bar, and the whole group moves with it.

### Better

- Nothing opens twice: apps and pages of a setup that are open already stay as they are, also browsers that are pinned with a profile, and “open Edge” brings the open window to the front. A second window comes only when you ask for one.
- “Go mute” and “go on mute” always mean the microphone of the call, and pointing at the microphone shows the words.

## 0.8.7

### Different

- On the bar the shortcuts stand first, then what is open, setup by setup. “Move up” in the settings of a setup changes which one comes first.

## 0.8.6

### New

- The open apps of each setup stand together on the bar, with a line between the setups.
- “Put Slack and Notion in start work” fills a setup by name.
- Every app in a setup has a switch: whether it opens with the setup, or only stands with it on the bar.

## 0.8.5

### Better

- Drift stays in the tab you are using. It opens a new one for a site only when that site is not in front, or when you ask for a new tab.
- During a call it remembers everything that was said before in that call.

## 0.8.4

### New

- While you are away, the button shows when you left as well, next to how long it has been. Back again, it says for ten seconds how long that was, and pointing at it tells from when to when.

## 0.8.3

### New

- “Go on mute” in a call mutes the microphone. The button turns it on again.

### Different

- The button for being away says AFK instead of showing a moon.

## 0.8.1

### Better

- In a call, “I am going away” and “I am back” do what the button on the bar does, at once, and the call goes on. The button now shows the words to say: “Mark me as AFK”.

## 0.8.0

### New

- Live calls: press the wave button and just talk. Gemini listens and speaks, and Claude does what you ask for. Your words show as you say them. Before anything risky it asks, and only your own voice, or a click, can say yes. It needs a free key from Google: Settings, AI.

### Different

- The picture on the player pill opens the tab that plays. Drift does not open the small window of the browser any more.

## 0.7.6

### New

- The player pill has a mute button and a slider for the volume of the app that plays. Scrolling over the pill changes it too.

### Different

- The browser's small window opens only when its picture on the pill is clicked, and never by itself.

## 0.7.5

### Different

- The mini player is gone. When a browser that plays is minimized, or play is pressed for one that is, the browser's own small window shows the video, on YouTube too. The pill keeps its buttons, and its picture opens the small window, or the app that plays.

## 0.7.4

### New

- The pills can stand on the left, in the center or on the right: Settings, Bar, Alignment.

## 0.7.3

### Better

- Play on the pill, or by voice, opens the mini player with the video when the browser is minimized. Before, that only worked for a video that was playing already.
- Its volume on YouTube is set to full once the video plays, and the report says how loud it and the browser are.

## 0.7.2

### New

- The mini player with a video can be made larger or smaller by pulling its rim or a corner. It keeps that size.

### Better

- It opens as soon as the browser is minimized, and faster.
- It is as loud as the browser, and Windows is asked not to turn it down during a call.

## 0.7.1

### Better

- The tab never goes back to the beginning when the mini player is closed while it loads. When nothing comes, the small window of the browser takes over.

## 0.7.0

### New

- Videos from YouTube play in the mini player itself. The tab pauses, and goes on where the player was when you come back to it. Other sites, and videos that may not be shown elsewhere, still use the small window of the browser.
- The first start asks what to call you. It stays under Settings → General.

### Better

- Switching transparency effects on in Windows is seen without starting Drift again. The glass made of the wallpaper works without them.
- The buttons for ten seconds back and ahead are an arrow around a 10.
- The away pill counts how long you have been gone. Its colour is a rose, and can be chosen under Settings → Appearance.

## 0.6.3

### New

- A pill next to the voice buttons marks you as away with one click. While you are away it is amber and says since when.
- Numbers that were on the Windows taskbar when Drift started are taken over, where Windows tells them.
- Settings → About → Copy a report, for when something does not work.

### Better

- The second clock is next to the first one, with a line between them.
- The small video is found in more browsers, and where the browser's own button does not do it, through the menu of the video.

## 0.6.2

### New

- “What did I miss?” Drift keeps the notifications of the last day in memory and sums them up when asked. Login codes and muted apps are left out, and nothing is written to the disk.
- It notices after five minutes that nobody is here, and says how much there was when somebody is back. The moon next to the greeting, or “I'm going AFK”, does that at once.

## 0.6.1

### New

- Badges on app icons, such as the number of unread messages in Slack or Notion. They come when the app sends the next one, so right after starting Drift some can be missing.

## 0.6.0

### New

- Settings → Setups: as many as you like, each with its own words, such as “start work”, “start personal” or “start video”. Add, rename and delete them there, or say “save this as my video setup”. The work setup from before is the first one.
- Minimize a browser while a video plays, and the video goes on in the browser's own small window, which stays on top. Where a browser does not have that, the mini player comes instead. Settings → Home panel → Small video turns it off.
- The mini player has a button for the video, one that puts it back into the pill, and an X that stops what plays and closes the pill too.

### Better

- Bots that talk are no longer taken for players. Settings → Home panel → Players can ignore any other app.

## 0.5.5

### Better

- The player always has three buttons. For a video in the browser the outer two skip ten seconds back and ahead; for music they are previous and next.

## 0.5.4

### Better

- Opening a newer Drift replaces the one that runs, instead of only showing the settings of the old one.
- The player pill comes as soon as something plays, also when the player is slow to say what it is or Windows does not announce it.
- Settings → What the pill opens shows the version and which players Windows knows of.

## 0.5.3

### Better

- The player that stays open is on the right side, out of the way, and can be dragged anywhere. It stays where it was left, also after a restart.

## 0.5.2

### New

- A player pill while something plays, in an app or in the browser: its picture and buttons for back, pause and next. A click on the picture opens a player above the bar that stays there, with position, volume and buttons to skip ten seconds.
- Drift uses the same controls: pause, next, “skip ahead 30 seconds”, “what is playing?”.

### Better

- Finds what is playing also when Windows points to another player, or to none.

## 0.5.1

### New

- Drift can change the volume of the computer or of one app, the brightness and Bluetooth, move sliders, press keyboard shortcuts, minimize and maximize windows, and open pages of the Windows settings.

### Better

- It knows what it is and what it can do, its own pointer included, and tries before it says that something is not possible.

## 0.5.0

### New

- While Drift presses something, writes or scrolls, a pointer of its own shows where. It has the colour of the theme, with the Wind icon trailing below it. Your own pointer stays where it is.
- An office light next to the second clock: green in work hours there, red when you are at the computer before or after them on a working day, grey otherwise. The hours are under Settings → General.
- Say “start a 25-minute focus” or “set a timer for 10 minutes”. The countdown turns red in its last fifth, at most five minutes.
- Say “remind me at 3 to call the bank”. It goes into the calendar of the home panel, and Drift tells you when it is time.
- While it is idle, the voice pill says how to talk to it. It can be switched off under Settings → Shortcuts.
- Work setup: open what you need and say “save this as my work setup”. From then on “start work” opens all of it. The list is under Settings → General.

## 0.4.0

### New

- Dictate. Press the microphone on the bar or Win+J, say what you want, and press it again. Speech becomes text on this computer; the recording is never saved or sent. The first time it downloads a voice model of 190 MB. Questions can be answered this way too.
- A quit button next to the settings in the panel with the greeting. It asks first, wherever Quit is pressed.
- Apps that are open stand together, with a line before the rest. It can be switched off under Settings → Bar.

### Better

- Every island can be dragged, by any empty part of it, and changes places sooner.

## 0.3.2

### New

- Requests can have several steps. Drift waits until a page or window is ready, reads what is on it, and goes on from there: it can press links and buttons, fill fields and scroll.
- Links, search fields and buttons such as play just work. Unknown buttons take a yes, and send, post, install, move and delete take the word too. Buttons for paying and fields for passwords or cards are off limits.
- A second clock under the first, for another time zone, with summer time. Choose the place under Settings → General.
- The Bluetooth icon is on the bar while Bluetooth is on.

## 0.3.1

### New

- The talk button is connected to Claude, through the Claude Code on this computer and its subscription. Type what you want: it opens apps and websites, finds, opens, renames, moves and deletes files, switches and closes windows, types text and controls music. Voice comes next.
- What it does falls into three groups. Opening and looking just happens. Closing windows, typing and renaming take one yes. Moving and deleting take a yes and then the word. Deleted files go to the Recycle Bin.
- It only gets to the user's own files. Windows, programs and the settings of apps are off limits.
- A small sign next to the talk button shows which AI is answering. Its model is in the tip.

### Better

- The battery and the limits of Claude turn amber at 20% left, and red at 10%. A battery that is plugged in keeps its colour.
- The Wi-Fi icon turns amber when the signal is weak, and red when there is no internet.
- Lists that scroll show a bar on the right that can be dragged and clicked.

## 0.2.0

### New

- A talk button on the bar. Pressed, it becomes stop, with mute beside it and what it hears or does in words. A click on the words shows everything. For now it only practises: it listens to nothing and does nothing.
- Win+J talks to Drift, and stops it. It can be switched off under Settings → Shortcuts.
- The limits of Claude are two bars with words: what is left of the session, and of the week. The rings are still there under
  Settings → AI limits.
- The Wind icon.

### Better

- The bar starts with less on it. Disks, memory and processor can be switched on under Settings → Bar.
- Panels open above the bar without moving it. That can be changed under Settings → Bar.
- A right click between two islands opens the menu of the bar.

## 0.1.0

### New

- Drift begins. It is Smooth 0.6.0 under its own name, with its own settings folder and its own entry in Installed apps.
- A new icon.
- Colour themes under Settings → Appearance: Indigo, Ocean, Forest, Sunset, Rose, Frost and Gold. Auto still follows the wallpaper.
- Updates come from the Drift page on GitHub, not from Smooth.
