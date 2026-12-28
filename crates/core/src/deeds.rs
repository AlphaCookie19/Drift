//! What the assistant may do on this computer, and how sure somebody has to be before it does. The model only ever says
//! what it would like. Which group that falls into, and the words of the question, are decided here.
use crate::chord::Chord;
use crate::config::WorkItem;
use serde_json::{json, Value};

/// How much it takes to allow something.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Care {
    /// Just do it.
    Go,
    /// One yes.
    Yes,
    /// A yes, and then this word.
    Word(&'static str),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Deed {
    /// And whether the user wants another window of it, although one is open.
    OpenApp(String, bool),
    /// And whether the user asked for a tab of its own, although that site is in front already.
    OpenSite(String, bool),
    Windows,
    Show(String),
    Close(String),
    Find(String),
    List(String),
    OpenFile(String),
    /// Where, and what.
    Type(String, String),
    Media(Media),
    /// So many seconds, and whether it is for focus, which keeps notifications quiet.
    Timer(i64, bool),
    StopTimer,
    /// What, and when: seconds of local time.
    Remind(String, i64),
    /// Of the computer, or of an app that plays something.
    Volume(Option<String>, Level),
    Brightness(Level),
    Bluetooth(bool),
    /// A page of the settings of Windows.
    Settings(&'static str, &'static str),
    /// Shortcuts pressed in a window, one after the other so many times.
    Keys(String, Chord, u32),
    /// A slider of the window that was read last, in hundredths.
    Slide(usize, f32, Thing),
    Arrange(String, Size),
    /// The notifications of the last hours, or since the user left.
    Missed(Option<f64>),
    /// The user goes away, or is back.
    Away(bool),
    /// Write that down, read what was written down in the last days, or show all of it.
    Note(String),
    Notes(i64),
    OpenNotes,
    /// The text the user has copied, and a new one in its place.
    Copied,
    Copy(String),
    /// Open all of a setup. What the user said for it.
    StartSetup(String),
    /// Take what is open now for that. The model does not get to say what it is.
    SaveSetup(String, Vec<WorkItem>),
    /// The same with what the user names. Whether that is added to what is in it, and whether it
    /// opens with the setup or only stands with it on the bar.
    FillSetup(String, Vec<String>, bool, bool),
    /// What is in a window.
    Read(String),
    /// Something in the window that was read last, by its number.
    Press(usize, Thing),
    /// Write into a field of it, and press Enter or not.
    Fill(usize, String, bool, Thing),
    /// A page further down, or up.
    Scroll(String, bool),
    /// The file or folder, and its new name.
    Rename(String, String),
    /// Files or folders, and the folder they go to.
    Move(Vec<String>, String),
    Delete(Vec<String>),
}
/// Something in a window that can be pressed or written into. The model only knows its number; the rest is looked up.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Thing {
    pub kind: Kind,
    pub name: String,
    pub window: String,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Kind {
    /// Leads somewhere: links, tabs, entries of a list.
    Way,
    /// Does something.
    #[default]
    Button,
    Field,
    Slider,
}
impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Way => "link",
            Kind::Button => "button",
            Kind::Field => "field",
            Kind::Slider => "slider",
        }
    }
}
impl Thing {
    fn words(&self) -> Vec<String> {
        self.name.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect()
    }
    fn says(&self, any: &[&str]) -> bool {
        self.words().iter().any(|w| any.contains(&w.as_str()))
    }
    /// A long link is a title, and a title may say anything.
    fn title(&self) -> bool {
        self.kind == Kind::Way && self.words().len() > 4
    }
    /// Money and secrets are not for the assistant, whoever says yes.
    pub fn forbidden(&self) -> bool {
        let n = self.name.to_lowercase();
        match self.kind {
            Kind::Field => {
                self.says(&["password", "passcode", "passphrase", "pin", "cvv", "cvc", "otp", "iban", "card"])
                    || ["security code", "verification code", "account number", "address and search"].iter().any(|w| n.contains(w))
            }
            _ => {
                !self.title()
                    && (self.says(&["buy", "pay", "purchase", "checkout", "donate", "withdraw", "deposit"])
                        || ["place order", "place your order", "send money", "transfer"].iter().any(|w| n.contains(w)))
            }
        }
    }
    /// How sure somebody has to be before this is pressed.
    fn press(&self) -> Care {
        if self.title() {
            return Care::Go;
        }
        for (word, any) in [
            ("delete", &["delete", "remove", "discard", "erase", "trash", "clear", "empty", "uninstall"][..]),
            ("send", &["send", "submit", "reply", "invite", "share", "call"]),
            ("post", &["post", "publish", "tweet", "comment"]),
            ("install", &["install", "download", "run", "update"]),
            ("move", &["move"]),
        ] {
            if self.says(any) {
                return Care::Word(word);
            }
        }
        const HARMLESS: &[&str] = &[
            "play",
            "pause",
            "search",
            "next",
            "previous",
            "skip",
            "mute",
            "unmute",
            "back",
            "home",
            "menu",
            "expand",
            "collapse",
            "show",
            "more",
            "zoom",
            "reload",
            "refresh",
            "filters",
            "fullscreen",
            "full",
        ];
        const COMMITS: &[&str] = &["subscribe", "unsubscribe", "follow", "unfollow", "sign", "log", "login", "logout", "accept", "agree", "confirm", "continue", "allow", "authorize", "save", "cart"];
        match self.kind {
            _ if self.says(COMMITS) => Care::Yes,
            Kind::Way => Care::Go,
            // A button nobody knows is asked about.
            _ if self.words().first().is_some_and(|w| HARMLESS.contains(&w.as_str())) => Care::Go,
            _ => Care::Yes,
        }
    }
    fn slide(&self) -> Care {
        if self.says(&["volume", "brightness", "seek", "zoom", "speed", "progress"]) {
            Care::Go
        } else {
            Care::Yes
        }
    }
    fn fill(&self, enter: bool) -> Care {
        match () {
            _ if self.says(&["search", "find"]) => Care::Go,
            // In most other places Enter sends.
            _ if enter => Care::Word("send"),
            _ => Care::Yes,
        }
    }
}

/// In hundredths.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Level {
    To(f32),
    By(f32),
    Mute(bool),
}
impl Level {
    /// Where that leads from `now`, 0–1.
    pub fn from(self, now: f32) -> f32 {
        match self {
            Level::To(v) => v / 100.0,
            Level::By(v) => now + v / 100.0,
            Level::Mute(_) => now,
        }
        .clamp(0.0, 1.0)
    }
    fn text(self) -> String {
        match self {
            Level::To(v) => format!("to {v:.0}%"),
            Level::By(v) => if v < 0.0 { "down" } else { "up" }.into(),
            Level::Mute(m) => if m { "off" } else { "on" }.into(),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Size {
    Minimize,
    Maximize,
    Restore,
}
const SETTINGS: [(&str, &str); 14] = [
    ("display", "ms-settings:display"),
    ("sound", "ms-settings:sound"),
    ("bluetooth", "ms-settings:bluetooth"),
    ("wifi", "ms-settings:network-wifi"),
    ("network", "ms-settings:network"),
    ("wallpaper", "ms-settings:personalization-background"),
    ("colors", "ms-settings:personalization-colors"),
    ("installed apps", "ms-settings:appsfeatures"),
    ("windows update", "ms-settings:windowsupdate"),
    ("power", "ms-settings:powersleep"),
    ("storage", "ms-settings:storagesense"),
    ("notifications", "ms-settings:notifications"),
    ("date and time", "ms-settings:dateandtime"),
    ("privacy", "ms-settings:privacy"),
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Media {
    Toggle,
    Play,
    Pause,
    Next,
    Previous,
    /// Seconds from the beginning, and from where it is.
    To(f64),
    By(f64),
    /// Only tell what it is.
    Look,
}

/// Nobody can check a longer list before saying yes.
const FILES: usize = 20;
const TEXT: usize = 2000;
/// Names that are read out in a question.
const NAMED: usize = 5;

/// What the model is told it can do.
pub fn tools() -> Value {
    let one = |name: &str, about: &str, fields: &[(&str, &str)]| {
        let props: serde_json::Map<String, Value> = fields.iter().map(|(k, d)| ((*k).into(), json!({"type": "string", "description": d}))).collect();
        let need: Vec<&str> = fields.iter().map(|f| f.0).collect();
        json!({"name": name, "description": about, "inputSchema": {"type": "object", "properties": props, "required": need}})
    };
    let paths = json!({"type": "array", "items": {"type": "string"}, "minItems": 1, "maxItems": FILES, "description": "Full paths"});
    json!([
        json!({"name": "open_app", "description": "Start a program installed on this computer and wait for its window. One that is open already comes to the front instead, and no second window opens. Returns what is in it, with numbers.", "inputSchema": {"type": "object", "properties": {"name": {"type": "string", "description": "Its name, such as Spotify"}, "new_window": {"type": "boolean", "description": "true only when the user asked for another or a new window in so many words"}}, "required": ["name"]}}),
        json!({"name": "open_site", "description": "Open a web page in a new tab of the user's browser and wait for it. Returns what is on it, with numbers. Only for a site that is not in front already: there, go on in the tab that is open, with read_window, press, fill and scroll. For a site that is not open the best way to search it is the address of its search results.", "inputSchema": {"type": "object", "properties": {"url": {"type": "string", "description": "Full address, starting with https://"}, "new_tab": {"type": "boolean", "description": "true only when the user asked for a new tab in so many words"}}, "required": ["url"]}}),
        one("read_window", "What can be pressed or filled in a window now, with numbers. Waits until it has finished loading.", &[("window", "Title of the window, or a part of it")]),
        json!({"name": "press", "description": "Press a link, button or entry in the window that was read last. Returns what is there afterwards, with new numbers. Drift asks the user first when it matters.", "inputSchema": {"type": "object", "properties": {"number": {"type": "integer", "description": "Its number in the latest list"}}, "required": ["number"]}}),
        json!({"name": "fill", "description": "Replace the text of a field in the window that was read last, and press Enter if wanted. Returns what is there afterwards, with new numbers. Drift asks the user first unless it is a search field.", "inputSchema": {"type": "object", "properties": {"number": {"type": "integer", "description": "Its number in the latest list"}, "text": {"type": "string", "description": "One line of text"}, "enter": {"type": "boolean"}}, "required": ["number", "text", "enter"]}}),
        json!({"name": "scroll", "description": "Scroll a window by a page. Returns what can be seen then, with new numbers.", "inputSchema": {"type": "object", "properties": {"window": {"type": "string", "description": "Title of the window, or a part of it"}, "direction": {"type": "string", "enum": ["down", "up"]}}, "required": ["window", "direction"]}}),
        one("list_windows", "Titles of the windows that are open now.", &[]),
        one("show_window", "Bring an open window to the front.", &[("title", "Its title, or a part of it")]),
        one("close_window", "Close an open window. The user is asked first.", &[("title", "Its title, or a part of it")]),
        one("find_files", "Find the user's files and folders by name.", &[("words", "Words that are in the name")]),
        one("list_folder", "What is in a folder, with size and date of change.", &[("path", "Full path")]),
        one("open_file", "Open a document, picture, video or folder with its usual program. Programs and scripts cannot be opened this way.", &[("path", "Full path")]),
        one(
            "type_text",
            "Type one line of text into an open window, where its cursor is. It never presses Enter. The user is asked first.",
            &[("window", "Title of the window, or a part of it"), ("text", "What to type")]
        ),
        json!({"name": "media", "description": "What is playing in any app or browser, a video on a website included: what it is, play, pause, next, previous, go to a time, skip ahead or back. Better than pressing things on the page.", "inputSchema": {"type": "object", "properties": {"action": {"type": "string", "enum": ["now_playing", "play", "pause", "next", "previous", "seek_to", "skip"]}, "seconds": {"type": "number", "description": "For seek_to from the beginning; for skip for example 30 or -10"}}, "required": ["action"]}}),
        json!({"name": "volume", "description": "Louder, quieter, mute or unmute: the whole computer, or one app that is playing. For a video or music on a website, give the browser as the app. Returns the new volume.", "inputSchema": {"type": "object", "properties": {"of": {"type": "string", "description": "\"computer\", or the name of the app, such as Chrome or Spotify"}, "action": {"type": "string", "enum": ["set", "change", "mute", "unmute"]}, "percent": {"type": "number", "description": "For set 0 to 100, for change for example 10 or -10"}}, "required": ["of", "action"]}}),
        json!({"name": "brightness", "description": "Make the screen brighter or darker.", "inputSchema": {"type": "object", "properties": {"action": {"type": "string", "enum": ["set", "change"]}, "percent": {"type": "number"}}, "required": ["action", "percent"]}}),
        json!({"name": "bluetooth", "description": "Switch Bluetooth on or off. The user is asked first.", "inputSchema": {"type": "object", "properties": {"on": {"type": "boolean"}}, "required": ["on"]}}),
        json!({"name": "windows_settings", "description": "Open a page of the Windows settings. Things can then be changed there with press.", "inputSchema": {"type": "object", "properties": {"page": {"type": "string", "enum": SETTINGS.map(|s| s.0)}}, "required": ["page"]}}),
        json!({"name": "press_keys", "description": "Press a keyboard shortcut in a window: ctrl+t for a new tab, alt+left to go back, f for a full-screen video, arrow keys and so on. The way to do what no other tool can. Drift asks the user first when it matters.", "inputSchema": {"type": "object", "properties": {"window": {"type": "string", "description": "Title of the window, or a part of it"}, "keys": {"type": "string", "description": "Such as ctrl+shift+t"}, "times": {"type": "integer", "minimum": 1, "maximum": 20}}, "required": ["window", "keys"]}}),
        json!({"name": "set_slider", "description": "Move a slider in the window that was read last. Drift asks the user first when it matters.", "inputSchema": {"type": "object", "properties": {"number": {"type": "integer", "description": "Its number in the latest list"}, "percent": {"type": "number"}}, "required": ["number", "percent"]}}),
        json!({"name": "arrange_window", "description": "Minimize, maximize or restore a window.", "inputSchema": {"type": "object", "properties": {"title": {"type": "string", "description": "Its title, or a part of it"}, "to": {"type": "string", "enum": ["minimize", "maximize", "restore"]}}, "required": ["title", "to"]}}),
        json!({"name": "set_timer", "description": "Start a countdown on the bar. It takes the place of one that is running.", "inputSchema": {"type": "object", "properties": {"minutes": {"type": "number"}, "focus": {"type": "boolean", "description": "For focused work: notifications stay quiet"}}, "required": ["minutes", "focus"]}}),
        one("stop_timer", "End the countdown on the bar.", &[]),
        one("remind", "Remind the user of something at a certain time today or later.", &[("what", "A few words"), ("when", "Local date and time as YYYY-MM-DD HH:MM")]),
        json!({"name": "what_did_i_miss", "description": "The notifications of the user's apps. For questions such as what did I miss, what happened in the past hour, or do I have messages.", "inputSchema": {"type": "object", "properties": {"hours": {"type": "number", "description": "How far back, up to 24. Leave it out for the time since the user went away."}}}}),
        json!({"name": "mark_away", "description": "The “Mark me as AFK” button in the taskbar: shows that the user is away from the keyboard (AFK), or is back. For I am going away, be right back, brb, stepping out, lunch, and for I am back.", "inputSchema": {"type": "object", "properties": {"away": {"type": "boolean"}}, "required": ["away"]}}),
        one("take_note", "Write down a quick note for the user, with the time. For requests such as note that Anna wants the guide. Not for typing into an app.", &[("text", "The note in the user's own words")]),
        json!({"name": "read_notes", "description": "The quick notes the user has taken with Drift, for questions such as what did I note today.", "inputSchema": {"type": "object", "properties": {"days": {"type": "integer", "minimum": 1, "maximum": 366, "description": "How many days back; 1 is today"}}, "required": ["days"]}}),
        one("open_notes", "Show the list of the user's quick notes in a text editor.", &[]),
        one("read_copied", "The text the user has copied. Only when the user speaks of what they copied, of the clipboard, or of this or that text without saying where it is: make this shorter, fix the grammar, draft a reply to this.", &[]),
        one("copy_text", "Put a text where the user can paste it with Ctrl+V. For the result of anything that was to be written, shortened, corrected or translated.", &[("text", "Only the text itself, ready to use, with its line breaks")]),
        one("start_setup", "Open everything in one of the user's saved setups. For requests such as “start work”. The names are given with each request.", &[("name", "The words of the setup, such as start work")]),
        one("save_setup", "Save the apps and web pages that are open now as a setup, in place of the one with that name if there is one. For requests such as “save this as my video setup”. The user is asked first.", &[("name", "What the user will say to open it, such as start video")]),
        json!({"name": "fill_setup", "description": "Say which apps and web pages belong to a setup, by their names, whether they are open or not. For requests such as “put Slack and Notion in start work” or “add Spotify to my personal setup”. The user is asked first.", "inputSchema": {"type": "object", "properties": {"name": {"type": "string", "description": "What the user says to open it, such as start work"}, "apps": {"type": "array", "items": {"type": "string"}, "minItems": 1, "maxItems": FILES, "description": "Names of installed apps, or addresses of web pages"}, "add": {"type": "boolean", "description": "true: next to what is in it. false: instead of that"}, "opens": {"type": "boolean", "description": "false when these should only be grouped on the bar and not open with the setup. An app that is in it already can be changed this way, with add true"}}, "required": ["name", "apps", "add"]}}),
        one("rename_file", "Give a file or folder a new name in the same folder. The user is asked first.", &[("path", "Full path"), ("name", "New name, with its ending")]),
        json!({"name": "move_files", "description": "Move files or folders into another folder that exists. The user is asked twice first.", "inputSchema": {"type": "object", "properties": {"paths": paths, "to": {"type": "string", "description": "Full path of the folder"}}, "required": ["paths", "to"]}}),
        json!({"name": "delete_files", "description": "Put files or folders into the Recycle Bin. The user is asked twice first.", "inputSchema": {"type": "object", "properties": {"paths": paths}, "required": ["paths"]}}),
    ])
}

impl Deed {
    /// What the model asked for. The error goes back to it.
    pub fn read(tool: &str, args: &Value) -> Result<Deed, String> {
        let text = |k: &str| match args.get(k).and_then(Value::as_str).map(str::trim) {
            Some(t) if !t.is_empty() => Ok(t.to_string()),
            _ => Err(format!("{k} is missing")),
        };
        let level = || {
            let percent = || args["percent"].as_f64().map(|p| p.clamp(-100.0, 100.0) as f32).ok_or("percent is missing".to_string());
            Ok::<_, String>(match args["action"].as_str() {
                Some("set") => Level::To(percent()?.max(0.0)),
                Some("change") => Level::By(percent()?),
                Some("mute") => Level::Mute(true),
                Some("unmute") => Level::Mute(false),
                _ => return Err("There is no such action".into()),
            })
        };
        let seconds = || args["seconds"].as_f64().filter(|s| s.is_finite()).ok_or("seconds is missing".to_string());
        let number = || args["number"].as_u64().map(|n| n as usize).ok_or("number is missing".to_string());
        // A line break is an Enter, and Enter sends messages and runs commands.
        let line = |t: String| if t.chars().any(char::is_control) || t.chars().count() > TEXT { Err("Only one line of plain text can be typed".to_string()) } else { Ok(t) };
        let paths = || {
            let v: Vec<String> = args.get("paths").and_then(Value::as_array).into_iter().flatten().filter_map(|p| p.as_str()).map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect();
            match v.len() {
                0 => Err("paths is missing".to_string()),
                n if n > FILES => Err(format!("At most {FILES} at a time, so that the user can check them")),
                _ => Ok(v),
            }
        };
        Ok(match tool {
            "open_app" => Deed::OpenApp(text("name")?, args["new_window"] == true),
            "open_site" => Deed::OpenSite(site(&text("url")?)?, args["new_tab"] == true),
            "list_windows" => Deed::Windows,
            "show_window" => Deed::Show(text("title")?),
            "close_window" => Deed::Close(text("title")?),
            "find_files" => Deed::Find(text("words")?),
            "list_folder" => Deed::List(text("path")?),
            "open_file" => Deed::OpenFile(text("path")?),
            "type_text" => Deed::Type(text("window")?, line(text("text")?)?),
            "read_window" => Deed::Read(text("window")?),
            "press" => Deed::Press(number()?, Thing::default()),
            "fill" => Deed::Fill(number()?, line(text("text")?)?, args["enter"].as_bool() == Some(true), Thing::default()),
            "scroll" => Deed::Scroll(text("window")?, text("direction")? != "up"),
            "media" => Deed::Media(match text("action")?.as_str() {
                "toggle" => Media::Toggle,
                "play" => Media::Play,
                "pause" => Media::Pause,
                "now_playing" => Media::Look,
                "seek_to" => Media::To(seconds()?.max(0.0)),
                "skip" => Media::By(seconds()?),
                "next" => Media::Next,
                "previous" => Media::Previous,
                _ => return Err("There is no such action".into()),
            }),
            "set_timer" => {
                let m = args["minutes"].as_f64().filter(|m| (0.05..=1440.0).contains(m)).ok_or("minutes has to be between 0 and 1440")?;
                Deed::Timer((m * 60.0).round() as i64, args["focus"].as_bool() == Some(true))
            }
            "stop_timer" => Deed::StopTimer,
            "volume" => {
                let of = Some(text("of")?).filter(|o| !["computer", "system", "device", "laptop", "pc", "windows"].contains(&o.to_lowercase().as_str()));
                Deed::Volume(of, level()?)
            }
            "brightness" => match level()? {
                Level::Mute(_) => return Err("There is no such action".into()),
                l => Deed::Brightness(l),
            },
            "bluetooth" => Deed::Bluetooth(args["on"].as_bool().ok_or("on is missing")?),
            "windows_settings" => {
                let page = text("page")?.to_lowercase();
                let (name, at) = SETTINGS.into_iter().find(|s| s.0 == page).ok_or("There is no such page")?;
                Deed::Settings(name, at)
            }
            "press_keys" => Deed::Keys(text("window")?, Chord::read(&text("keys")?)?, args["times"].as_u64().unwrap_or(1).clamp(1, 20) as u32),
            "set_slider" => Deed::Slide(number()?, args["percent"].as_f64().ok_or("percent is missing")?.clamp(0.0, 100.0) as f32, Thing::default()),
            "arrange_window" => Deed::Arrange(
                text("title")?,
                match text("to")?.as_str() {
                    "minimize" => Size::Minimize,
                    "maximize" => Size::Maximize,
                    "restore" => Size::Restore,
                    _ => return Err("There is no such size".into()),
                },
            ),
            "remind" => Deed::Remind(line(text("what")?)?, moment(&text("when")?).ok_or("when has to look like 2026-01-31 15:00")?),
            "what_did_i_miss" => Deed::Missed(args["hours"].as_f64()),
            "mark_away" => Deed::Away(args["away"].as_bool().ok_or("away is missing")?),
            "take_note" => Deed::Note(text("text")?),
            "read_notes" => Deed::Notes(args["days"].as_i64().unwrap_or(1).clamp(1, 366)),
            "open_notes" => Deed::OpenNotes,
            "read_copied" => Deed::Copied,
            "copy_text" => Deed::Copy(args["text"].as_str().map(str::trim).filter(|t| !t.is_empty() && t.len() < 100_000).ok_or("text is missing")?.replace("\r\n", "\n").replace('\n', "\r\n")),
            "start_setup" => Deed::StartSetup(line(text("name")?)?),
            "fill_setup" => {
                let all: Vec<String> = args["apps"].as_array().into_iter().flatten().filter_map(|a| Some(a.as_str()?.trim().to_string())).filter(|a| !a.is_empty()).take(FILES).collect();
                if all.is_empty() {
                    return Err("apps is missing".into());
                }
                Deed::FillSetup(crate::config::Setup::words(&line(text("name")?)?), all, args["add"] == true, args["opens"] != false)
            }
            "save_setup" => Deed::SaveSetup(crate::config::Setup::words(&line(text("name")?)?), vec![]),
            "rename_file" => {
                let name = text("name")?;
                if !plain_name(&name) {
                    return Err("That is not a name for a file".into());
                }
                Deed::Rename(text("path")?, name)
            }
            "move_files" => Deed::Move(paths()?, text("to")?),
            "delete_files" => Deed::Delete(paths()?),
            _ => return Err("There is no such tool".into()),
        })
    }
    /// Anything new has to be sorted in here before it compiles.
    pub fn care(&self) -> Care {
        match self {
            Deed::OpenApp(..)
            | Deed::OpenSite(..)
            | Deed::Windows
            | Deed::Show(_)
            | Deed::Find(_)
            | Deed::List(_)
            | Deed::OpenFile(_)
            | Deed::Media(_)
            | Deed::Missed(_)
            | Deed::Away(_)
            | Deed::Note(_)
            | Deed::Notes(_)
            | Deed::OpenNotes
            | Deed::Copied
            | Deed::Copy(_)
            | Deed::Timer(..)
            | Deed::StopTimer
            | Deed::Remind(..)
            | Deed::StartSetup(_)
            | Deed::Read(_)
            | Deed::Scroll(..) => Care::Go,
            Deed::Volume(..) | Deed::Brightness(_) | Deed::Settings(..) | Deed::Arrange(..) => Care::Go,
            Deed::Keys(_, c, _) => c.care(),
            Deed::Slide(_, _, t) => t.slide(),
            Deed::Press(_, t) => t.press(),
            Deed::Fill(_, _, enter, t) => t.fill(*enter),
            Deed::Bluetooth(_) | Deed::SaveSetup(..) | Deed::FillSetup(..) | Deed::Close(_) | Deed::Type(..) | Deed::Rename(..) => Care::Yes,
            Deed::Move(..) => Care::Word("move"),
            Deed::Delete(_) => Care::Word("delete"),
        }
    }
    /// What is seen while it is done.
    pub fn step(&self) -> String {
        match self {
            Deed::OpenApp(n, _) => format!("Opening {n}"),
            Deed::OpenSite(u, _) => format!("Opening {}", host(u)),
            Deed::Windows => "Looking at the open windows".into(),
            Deed::Show(t) => format!("Switching to {t}"),
            Deed::Close(t) => format!("Closing {t}"),
            Deed::Find(w) => format!("Looking for {w}"),
            Deed::List(p) => format!("Looking in {}", last(p)),
            Deed::OpenFile(p) => format!("Opening {}", last(p)),
            Deed::Type(w, _) => format!("Typing into {w}"),
            Deed::Media(Media::Toggle | Media::Play) => "Playing".into(),
            Deed::Media(Media::Pause) => "Pausing".into(),
            Deed::Media(Media::Look) => "Looking at what is playing".into(),
            Deed::Media(Media::To(s)) => format!("Going to {}", crate::date::countdown(*s as i64)),
            Deed::Media(Media::By(s)) => format!("Skipping {} {} seconds", if *s < 0.0 { "back" } else { "ahead" }, s.abs()),
            Deed::Media(Media::Next) => "Going to the next track".into(),
            Deed::Media(Media::Previous) => "Going to the previous track".into(),
            Deed::Timer(s, _) => format!("Starting a timer for {}", crate::date::countdown(*s)),
            Deed::Missed(_) => "Looking at your notifications".into(),
            Deed::Away(a) => if *a { "Marking you as away" } else { "Welcome back" }.into(),
            Deed::Note(t) => format!("Noting: {t}"),
            Deed::Notes(_) => "Reading your notes".into(),
            Deed::OpenNotes => "Opening your notes".into(),
            Deed::Copied => "Reading what you copied".into(),
            Deed::Copy(_) => "Copying the new text".into(),
            Deed::StopTimer => "Ending the timer".into(),
            Deed::Remind(t, _) => format!("Setting a reminder: {t}"),
            Deed::Volume(None, l) => format!("Turning the sound {}", l.text()),
            Deed::Volume(Some(a), l) => format!("Turning {a} {}", l.text()),
            Deed::Brightness(l) => format!("Turning the brightness {}", l.text()),
            Deed::Bluetooth(on) => format!("Switching Bluetooth {}", if *on { "on" } else { "off" }),
            Deed::Settings(n, _) => format!("Opening the {n} settings"),
            Deed::Keys(_, c, _) => format!("Pressing {}", c.text()),
            Deed::Slide(_, v, t) => format!("Moving {} to {v:.0}%", t.name),
            Deed::Arrange(w, s) => format!("{} {w}", ["Minimizing", "Maximizing", "Restoring"][*s as usize]),
            Deed::StartSetup(n) => format!("Opening “{n}”"),
            Deed::SaveSetup(n, _) | Deed::FillSetup(n, ..) => format!("Saving “{n}”"),
            Deed::Read(w) => format!("Reading {w}"),
            Deed::Press(_, t) => format!("Pressing {}", t.name),
            Deed::Fill(_, t, ..) => format!("Typing {t}"),
            Deed::Scroll(w, _) => format!("Scrolling {w}"),
            Deed::Rename(p, _) => format!("Renaming {}", last(p)),
            Deed::Move(v, to) => format!("Moving {} to {}", count(v), last(to)),
            Deed::Delete(v) => format!("Deleting {}", count(v)),
        }
    }
    /// What has to be allowed. Made of what will really happen, not of what the model says about it.
    pub fn question(&self) -> String {
        match self {
            Deed::Close(t) => format!("Close “{t}”?"),
            Deed::Bluetooth(on) => format!("Switch Bluetooth {}?{}", if *on { "on" } else { "off" }, if *on { "" } else { "\nA wireless mouse, keyboard or headset would stop working." }),
            Deed::Keys(w, c, n) => format!("Press {}{} in “{w}”?", c.text(), if *n > 1 { format!(" {n} times") } else { String::new() }),
            Deed::Slide(_, v, t) => format!("Move “{}” in “{}” to {v:.0}%?", t.name, t.window),
            Deed::FillSetup(n, v, ..) => format!("Open these whenever you say “{n}”?\n{}", v.join(", ")),
            Deed::SaveSetup(n, v) => {
                let names = |on: bool| v.iter().filter(|i| i.opens == on).map(|i| i.name.as_str()).collect::<Vec<_>>().join(", ");
                match (names(true), names(false)) {
                    (a, b) if b.is_empty() => format!("Open these whenever you say “{n}”?\n{a}"),
                    (a, b) if a.is_empty() => format!("Keep these together on the bar as “{n}”, without opening them?\n{b}"),
                    (a, b) => format!("Open these whenever you say “{n}”?\n{a}\nOnly grouped on the bar: {b}"),
                }
            }
            Deed::Type(w, t) => format!("Type this into “{w}”?\n{t}"),
            Deed::Press(_, t) => format!("Press “{}” in “{}”?", t.name, t.window),
            Deed::Fill(_, text, enter, t) => format!("Type this into “{}” in “{}”{}?\n{text}", t.name, t.window, if *enter { " and press Enter" } else { "" }),
            Deed::Rename(p, n) => format!("Rename “{}” to “{n}”?", last(p)),
            Deed::Move(v, to) => format!("Move {} to {to}?\n{}", count(v), names(v)),
            Deed::Delete(v) => format!("Delete {} from {}?\n{}", count(v), places(v), names(v)),
            other => format!("{}?", other.step()),
        }
    }
}

fn count(v: &[String]) -> String {
    if v.len() == 1 {
        "1 item".into()
    } else {
        format!("{} items", v.len())
    }
}
fn names(v: &[String]) -> String {
    let mut s = v.iter().take(NAMED).map(|p| last(p)).collect::<Vec<_>>().join(", ");
    if v.len() > NAMED {
        s += &format!(" and {} more", v.len() - NAMED);
    }
    s
}
fn places(v: &[String]) -> String {
    let mut all: Vec<&str> = v.iter().map(|p| last(p.rsplit_once('\\').map_or("", |x| x.0))).collect();
    all.sort_unstable();
    all.dedup();
    if let [one] = all[..] {
        one.into()
    } else {
        format!("{} folders", all.len())
    }
}
/// The last part of a path.
pub fn last(p: &str) -> &str {
    p.trim_end_matches('\\').rsplit('\\').next().unwrap_or(p)
}
pub fn host(u: &str) -> &str {
    let u = u.split_once("://").map_or(u, |x| x.1);
    let u = u.split(['/', '?', '#']).next().unwrap_or(u);
    u.strip_prefix("www.").unwrap_or(u)
}
/// Only web pages: other addresses start programs.
pub fn site(u: &str) -> Result<String, String> {
    let u = if u.contains("://") { u.to_string() } else { format!("https://{u}") };
    let low = u.to_ascii_lowercase();
    let h = host(&low);
    // `@` hides where an address really leads.
    let named = h.contains('.') || h == "localhost" || h.starts_with("localhost:");
    let ok = named && (low.starts_with("https://") || low.starts_with("http://")) && !h.is_empty() && !h.contains(['@', '\\']) && !u.chars().any(|c| c.is_whitespace() || c.is_control() || c == '"');
    if ok {
        Ok(u)
    } else {
        Err("Only addresses of web pages can be opened".into())
    }
}
fn plain_name(n: &str) -> bool {
    let stem = n.split('.').next().unwrap_or(n).trim_end().to_ascii_lowercase();
    let device = ["con", "prn", "aux", "nul"].contains(&stem.as_str()) || stem.len() == 4 && (stem.starts_with("com") || stem.starts_with("lpt"));
    !n.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|']) && !n.chars().any(char::is_control) && !n.ends_with(['.', ' ']) && !device
}

/// `2026-01-31 15:00` in seconds.
fn moment(s: &str) -> Option<i64> {
    let (day, time) = s.trim().split_once([' ', 'T'])?;
    let (h, m) = time.split_once(':')?;
    let (h, m): (i64, i64) = (h.parse().ok()?, m.get(..2)?.parse().ok()?);
    ((0..24).contains(&h) && (0..60).contains(&m)).then_some(crate::date::Date::parse(day)?.at(h * 60 + m))
}

/// The app somebody means: its exact name, else the shortest one that begins with it or has it as a word.
pub fn pick(names: &[&str], want: &str) -> Option<usize> {
    let want = want.trim().to_lowercase();
    let rank = |n: &str| {
        let n = n.to_lowercase();
        match () {
            _ if want.is_empty() => None,
            _ if n == want => Some(0),
            _ if n.starts_with(&want) => Some(1),
            _ if format!(" {n} ").contains(&format!(" {want} ")) => Some(2),
            _ if n.contains(&want) => Some(3),
            _ => None,
        }
    };
    names.iter().enumerate().filter_map(|(i, n)| Some(((rank(n)?, n.len()), i))).min().map(|x| x.1)
}

/// Which places are the user's own.
#[derive(Clone, Debug, Default)]
pub struct Places {
    /// `C:\Users\Name`
    pub home: String,
    /// `C:`
    pub system: String,
    /// Downloads, Documents and the like. What is inside is the user's, but they themselves stay.
    pub fixed: Vec<String>,
}
impl Places {
    /// May it be looked at? Expects a path without `..` or links in it.
    pub fn open_to(&self, path: &str) -> Result<(), String> {
        let no = || Err(format!("{path} is off limits. Only the user's own files are open to you."));
        let p = path.trim_end_matches('\\').to_lowercase();
        let b = p.as_bytes();
        if b.len() < 2 || !b[0].is_ascii_alphabetic() || b[1] != b':' || p[2..].contains(':') {
            return no();
        }
        let parts: Vec<&str> = p.split('\\').skip(1).collect();
        if parts.iter().any(|s| matches!(*s, "" | "." | "..") || s.starts_with(['$', '.']) || *s == "system volume information") {
            return no();
        }
        let home = self.home.trim_end_matches('\\').to_lowercase();
        let own = !home.is_empty() && (p == home || p.strip_prefix(&home).is_some_and(|r| r.starts_with('\\') && r != "\\appdata" && !r.starts_with("\\appdata\\")));
        // Another disk belongs to whoever put things on it.
        if own || !self.system.is_empty() && p[..2] != self.system.to_lowercase()[..] {
            Ok(())
        } else {
            no()
        }
    }
    /// May it be moved, renamed or deleted?
    pub fn give(&self, path: &str) -> Result<(), String> {
        self.open_to(path)?;
        let p = path.trim_end_matches('\\').to_lowercase();
        let stays = |f: &String| {
            let f = f.trim_end_matches('\\').to_lowercase();
            // Neither the folder nor anything it is in.
            f == p || f.starts_with(&format!("{p}\\"))
        };
        if p.len() <= 2 || self.fixed.iter().chain([&self.home]).any(stays) {
            return Err(format!("{path} has to stay where it is"));
        }
        Ok(())
    }
}
/// Opening one of these would run it.
pub fn runs(path: &str) -> bool {
    const OPENS: &[&str] = &[
        "txt", "md", "pdf", "doc", "docx", "odt", "rtf", "xls", "xlsx", "ods", "csv", "ppt", "pptx", "odp", "png", "jpg", "jpeg", "gif", "webp", "bmp", "heic", "tif", "tiff", "svg", "psd", "mp3",
        "wav", "flac", "m4a", "ogg", "mp4", "mkv", "mov", "avi", "webm", "zip", "rar", "7z", "json", "log", "epub", "srt", "ics",
    ];
    // Known to be harmless, rather than known to be harmful: there are too many of those.
    last(path).rsplit_once('.').is_none_or(|(_, e)| !OPENS.contains(&e.to_lowercase().as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn places() -> Places {
        Places { home: r"C:\Users\Jay".into(), system: "C:".into(), fixed: vec![r"C:\Users\Jay\Downloads".into(), r"C:\Users\Jay\OneDrive\Desktop".into()] }
    }
    #[test]
    fn every_tool_is_understood() {
        let args = json!({"name": "a.txt", "url": "https://a.b", "title": "a", "words": "a", "path": "a", "window": "a", "text": "a", "action": "next", "of": "computer", "percent": 10, "on": true, "page": "sound", "keys": "up", "number": 1, "minutes": 25, "what": "a", "when": "2026-01-31 15:00", "focus": true, "away": true, "apps": ["a"], "add": true, "hours": 1, "enter": true, "direction": "down", "paths": ["a"], "to": "b"});
        for t in tools().as_array().unwrap() {
            let name = t["name"].as_str().unwrap();
            let mut args = args.clone();
            if ["volume", "brightness"].contains(&name) {
                args["action"] = "change".into();
            }
            if name == "arrange_window" {
                args["to"] = "maximize".into();
            }
            let d = Deed::read(name, &args).unwrap();
            if matches!(d, Deed::Press(..) | Deed::Fill(..) | Deed::Slide(..)) {
                // Depends on what it is; not known yet, so it asks.
                assert_ne!(d.care(), Care::Go);
                continue;
            }
            let asks = t["description"].as_str().unwrap().contains("The user is asked");
            assert_eq!(asks, d.care() != Care::Go, "{name}");
        }
        assert!(Deed::read("run_command", &args).is_err() && Deed::read("open_app", &json!({})).is_err());
    }
    #[test]
    fn moving_and_deleting_take_a_word() {
        assert_eq!(Deed::Delete(vec!["a".into()]).care(), Care::Word("delete"));
        assert_eq!(Deed::Move(vec!["a".into()], "b".into()).care(), Care::Word("move"));
        assert_eq!(Deed::Rename("a".into(), "b".into()).care(), Care::Yes);
    }
    #[test]
    fn levels_lead_somewhere() {
        let go = |a: Value| Deed::read("volume", &a);
        assert_eq!(go(json!({"of": "Computer", "action": "set", "percent": 40})), Ok(Deed::Volume(None, Level::To(40.0))));
        assert_eq!(go(json!({"of": "Chrome", "action": "change", "percent": -20})), Ok(Deed::Volume(Some("Chrome".into()), Level::By(-20.0))));
        assert_eq!(go(json!({"of": "Chrome", "action": "mute"})), Ok(Deed::Volume(Some("Chrome".into()), Level::Mute(true))));
        assert!(go(json!({"of": "Chrome", "action": "set"})).is_err());
        assert_eq!((Level::By(-50.0).from(0.2), Level::To(40.0).from(1.0), Level::By(100.0).from(0.5)), (0.0, 0.4, 1.0));
    }
    #[test]
    fn what_is_pressed_decides() {
        let t = |kind, name: &str| Thing { kind, name: name.into(), window: "w".into() };
        let press = |k, n: &str| Deed::Press(1, t(k, n)).care();
        assert_eq!(press(Kind::Way, "lofi hip hop radio - beats to relax and send to"), Care::Go);
        assert_eq!((press(Kind::Way, "Videos"), press(Kind::Button, "Play (k)")), (Care::Go, Care::Go));
        assert_eq!((press(Kind::Button, "Send"), press(Kind::Way, "Delete all")), (Care::Word("send"), Care::Word("delete")));
        assert_eq!((press(Kind::Button, "Subscribe"), press(Kind::Button, "Frobnicate"), press(Kind::Button, "")), (Care::Yes, Care::Yes, Care::Yes));
        let fill = |n: &str, enter| Deed::Fill(1, "x".into(), enter, t(Kind::Field, n)).care();
        assert_eq!((fill("Search", true), fill("Message", true), fill("Name", false)), (Care::Go, Care::Word("send"), Care::Yes));
        for (k, n) in
            [(Kind::Button, "Buy now"), (Kind::Way, "Checkout"), (Kind::Button, "Send money"), (Kind::Field, "Password"), (Kind::Field, "Card number"), (Kind::Field, "Address and search bar")]
        {
            assert!(t(k, n).forbidden(), "{n}");
        }
        assert!(!t(Kind::Way, "How to pay off your debt fast").forbidden() && !t(Kind::Field, "Search").forbidden());
    }
    #[test]
    fn questions_say_what_will_happen() {
        let v: Vec<String> = (1..=7).map(|i| format!(r"C:\Users\Jay\Downloads\{i}.zip")).collect();
        assert_eq!(Deed::Delete(v).question(), "Delete 7 items from Downloads?\n1.zip, 2.zip, 3.zip, 4.zip, 5.zip and 2 more");
        assert_eq!(Deed::Move(vec![r"D:\a\x.txt".into()], r"D:\b".into()).question(), "Move 1 item to D:\\b?\nx.txt");
        assert!(Deed::Delete(vec![r"D:\a\x".into(), r"D:\b\y".into()]).question().contains("from 2 folders"));
    }
    #[test]
    fn only_web_pages_open() {
        let go = |u: &str| Deed::read("open_site", &json!({"url": u}));
        assert_eq!(go("youtube.com"), Ok(Deed::OpenSite("https://youtube.com".into(), false)));
        assert_eq!(go("https://www.youtube.com/results?search_query=lo+fi").unwrap().step(), "Opening youtube.com");
        for bad in ["file:///C:/a.exe", "ms-settings:", "javascript:alert(1)", "https://good.com@evil.com/", "https://", "https://a b", "\\\\server\\x"] {
            assert!(go(bad).is_err(), "{bad}");
        }
    }
    #[test]
    fn moments_are_read() {
        assert_eq!(moment("1970-01-02 01:30"), Some(86400 + 5400));
        assert_eq!(moment("1970-01-02T01:30:00"), Some(86400 + 5400));
        assert!(["tomorrow", "2026-01-31", "2026-01-31 25:00", "2026-01-31 1"].iter().all(|m| moment(m).is_none()));
    }
    #[test]
    fn the_app_somebody_means() {
        let names = ["Google Chrome", "Chrome Remote Desktop", "Notepad++", "Notepad", "Paint 3D"];
        assert_eq!(pick(&names, "notepad"), Some(3));
        assert_eq!(pick(&names, "google"), Some(0));
        assert_eq!(pick(&names, "paint"), Some(4));
        assert_eq!((pick(&names, "word"), pick(&names, " ")), (None, None));
    }
    #[test]
    fn typing_never_presses_enter() {
        assert!(Deed::read("type_text", &json!({"window": "a", "text": "rm\nls"})).is_err());
        assert!(Deed::read("type_text", &json!({"window": "a", "text": "hello"})).is_ok());
    }
    #[test]
    fn names_stay_names() {
        let go = |n: &str| Deed::read("rename_file", &json!({"path": "a", "name": n})).is_ok();
        assert!(go("new name.txt") && go("common.txt"));
        for bad in [r"..\x", "a/b", "a:b", "nul", "COM1.txt", "a."] {
            assert!(!go(bad), "{bad}");
        }
    }
    #[test]
    fn only_the_users_own_files() {
        let p = places();
        for ok in [r"C:\Users\Jay\Downloads\a.zip", r"c:\users\jay\x", r"D:\code\tools", r"C:\Users\Jay\Downloads"] {
            assert!(p.open_to(ok).is_ok(), "{ok}");
        }
        for bad in [
            r"C:\Windows\System32",
            r"C:\Users\Jayne\a",
            r"C:\Users\Jay\AppData\Local\x",
            r"C:\Users\Jay\.ssh\id",
            r"C:\Users\Jay\..\Bob",
            r"C:\",
            r"\\server\share\a",
            r"\\?\C:\Users\Jay\a",
            "a.txt",
            r"D:\$Recycle.Bin\a",
            r"C:\Users\Jay\a.txt:hidden",
            "",
            "é:",
        ] {
            assert!(p.open_to(bad).is_err(), "{bad}");
        }
        assert!(p.give(r"C:\Users\Jay\Downloads\a.zip").is_ok());
        for stays in [r"C:\Users\Jay\Downloads", r"C:\Users\Jay\Downloads\", r"C:\Users\Jay", r"C:\Users\Jay\OneDrive", r"D:\", "D:"] {
            assert!(p.give(stays).is_err(), "{stays}");
        }
    }
    #[test]
    fn programs_do_not_open_as_files() {
        for f in ["a.exe", "a.PS1", "a.lnk", "a.docm", "a.pdf.scr", "a.html", "noending"] {
            assert!(runs(f), "{f}");
        }
        assert!(!runs(r"C:\a\Report.PDF"));
    }
}
