//! Settings. One TOML file; anything missing or wrong falls back to its default.
use crate::color::Color;
use crate::feeds::Town;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

macro_rules! choice {
    ($(#[$m:meta])* $n:ident { $($v:ident),+ }) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "kebab-case")]
        pub enum $n { #[default] $($v),+ }
        impl $n { pub const ALL: &'static [$n] = &[$($n::$v),+]; }
    };
}

choice!(Edge { Bottom, Top });
choice!(
    /// Who does what the user asks for.
    Brains { Claude, ChatGpt, Google, DeepSeek, Ollama }
);
choice!(
    /// Where on its edge the row of islands stands.
    Align { Center, Left, Right }
);
choice!(
    /// Which open apps the bar of a screen shows, when there is one on every screen. `MainAndOwn`: all of them on the
    /// main one, elsewhere those with a window there. `Own`: on each those with a window there; pins stay on the main one.
    AppsOn { Everywhere, MainAndOwn, Own }
);
choice!(
    /// When the bar leaves by itself.
    Hide { Never, Covered, Always }
);
choice!(
    /// Which limit of an account stands for all of them.
    Number { Fullest, Session, Week }
);
choice!(
    /// What the numbers and rings of the AI limits stand for.
    Count { Left, Used }
);
choice!(
    /// How much of the AI limits the bar shows: a bar for the session and one for the week, only rings, one inside the
    /// other, or rings with words.
    Detail { Bars, Rings, Numbers, Names }
);
choice!(
    /// Which news of the agents in T3 Code the pill tells: none, only when one cannot go on alone, or also when one is done.
    Agents { Off, Needed, All }
);
choice!(
    /// Where an AI account is shown.
    Seat { Bar, Panel, Hidden }
);
choice!(
    /// What the disk island tells: the space that is left, or how busy the drive is.
    DiskShows { Free, Activity }
);
choice!(Glass { Live, Wallpaper, Solid });
choice!(Theme { Dark, Light, Auto });
choice!(
    /// A group of colours: one for what stands out and one for the glass. `Auto` takes them from the wallpaper.
    Scheme { Auto, Indigo, Ocean, Forest, Sunset, Rose, Frost, Gold }
);
choice!(MotionStyle { Springy, Calm });
choice!(MotionSpeed { Normal, Relaxed, Snappy });
choice!(Clock { Auto, H24, H12 });
choice!(Units { Celsius, Fahrenheit });
choice!(Size { Normal, Small, Large, Larger });
choice!(Engine { Google, DuckDuckGo, Bing, Brave });

impl Scheme {
    pub fn name(self) -> &'static str {
        match self {
            Scheme::Auto => "Auto",
            Scheme::Indigo => "Indigo",
            Scheme::Ocean => "Ocean",
            Scheme::Forest => "Forest",
            Scheme::Sunset => "Sunset",
            Scheme::Rose => "Rose",
            Scheme::Frost => "Frost",
            Scheme::Gold => "Gold",
        }
    }
    /// The accent and the glass.
    pub fn colours(self) -> Option<(Color, Color)> {
        let (accent, glass) = match self {
            Scheme::Auto => return None,
            Scheme::Indigo => (0x9d8cff, 0x3a2f8f),
            Scheme::Ocean => (0x38bdf8, 0x14507a),
            Scheme::Forest => (0x4ade80, 0x1f5c3a),
            Scheme::Sunset => (0xfb923c, 0x7a2f2f),
            Scheme::Rose => (0xf472b6, 0x7a2450),
            Scheme::Frost => (0xa5d8ff, 0x3f5873),
            Scheme::Gold => (0xfacc15, 0x6b4f16),
        };
        Some((crate::color::rgb(accent), crate::color::rgb(glass)))
    }
}

impl Size {
    pub fn factor(self) -> f32 {
        match self {
            Size::Small => 0.88,
            Size::Normal => 1.0,
            Size::Large => 1.14,
            Size::Larger => 1.3,
        }
    }
}

impl Engine {
    pub fn url(self, q: &str) -> String {
        let base = match self {
            Engine::Google => "https://www.google.com/search?q=",
            Engine::DuckDuckGo => "https://duckduckgo.com/?q=",
            Engine::Bing => "https://www.bing.com/search?q=",
            Engine::Brave => "https://search.brave.com/search?q=",
        };
        format!("{base}{}", crate::search::encode(q))
    }
    pub fn name(self) -> &'static str {
        match self {
            Engine::Google => "Google",
            Engine::DuckDuckGo => "DuckDuckGo",
            Engine::Bing => "Bing",
            Engine::Brave => "Brave",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Island {
    Status,
    Pill,
    Apps,
    Memory,
    Cpu,
    Disk,
    Network,
    Ai,
    Github,
    ScreenTime,
    Wallpaper,
    Tray,
    ShowDesktop,
    /// The microphone of the assistant.
    Talk,
    /// What is playing, with its buttons. Only there while something is.
    Player,
    /// Away from the keyboard: one click marks it.
    Away,
}

impl Island {
    pub const ALL: &'static [Island] = &[
        Island::Status,
        Island::Pill,
        Island::Apps,
        Island::Memory,
        Island::Cpu,
        Island::Disk,
        Island::Network,
        Island::Ai,
        Island::Github,
        Island::ScreenTime,
        Island::Wallpaper,
        Island::Tray,
        Island::ShowDesktop,
        Island::Talk,
        Island::Player,
        Island::Away,
    ];
    /// The pill and the apps are the bar itself; the rest can be switched off.
    pub fn fixed(self) -> bool {
        matches!(self, Island::Pill | Island::Apps | Island::Status | Island::Talk)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub general: General,
    pub look: Look,
    pub bar: Bar,
    pub home: Home,
    pub weather: WeatherCfg,
    pub search: SearchCfg,
    pub alerts: Alerts,
    pub games: Games,
    pub feeds: Feeds,
    pub ai: Ai,
    /// What opens when somebody says the words for it.
    pub setups: Vec<Setup>,
}
impl Default for Config {
    fn default() -> Self {
        Config {
            general: Default::default(),
            look: Default::default(),
            bar: Default::default(),
            home: Default::default(),
            weather: Default::default(),
            search: Default::default(),
            alerts: Default::default(),
            games: Default::default(),
            feeds: Default::default(),
            ai: Default::default(),
            setups: vec![Setup::new("start work")],
        }
    }
}

/// Apps and websites that open together.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Setup {
    /// What the user says for it, such as “start work”.
    pub say: String,
    #[serde(default)]
    pub items: Vec<WorkItem>,
}
impl Setup {
    /// More than that is not something to say.
    const LONGEST: usize = 40;
    pub fn new(say: &str) -> Setup {
        Setup { say: Setup::words(say), items: vec![] }
    }
    /// As the user wrote it, without what does not belong there.
    pub fn words(say: &str) -> String {
        say.replace(['“', '”', '"', '\n'], " ").split_whitespace().collect::<Vec<_>>().join(" ").chars().take(Self::LONGEST).collect()
    }
    /// What tells it from the others: “work” in “start work” and in “my work setup”.
    fn heart(say: &str) -> String {
        let say = say.to_lowercase();
        let all: Vec<&str> = say.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
        let rest: Vec<&str> = all.iter().copied().filter(|w| !["start", "open", "launch", "my", "the", "setup", "setups", "apps", "app"].contains(w)).collect();
        if rest.is_empty() { all } else { rest }.join(" ")
    }
}
/// The one that is meant.
pub fn find_setup(all: &[Setup], say: &str) -> Option<usize> {
    let want = Setup::heart(say);
    all.iter().position(|s| Setup::heart(&s.say) == want).filter(|_| !want.is_empty())
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WorkItem {
    pub name: String,
    /// The id of an app, or the address of a web page.
    pub open: String,
    /// Whether it opens with the setup. Otherwise it only stands with the rest of it on the bar.
    #[serde(default = "yes")]
    pub opens: bool,
}
fn yes() -> bool {
    true
}
impl WorkItem {
    pub fn new(name: &str, open: &str) -> WorkItem {
        WorkItem { name: name.into(), open: open.into(), opens: true }
    }
    pub fn site(&self) -> bool {
        self.open.starts_with("https://") || self.open.starts_with("http://")
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct General {
    /// `auto`, or the code of one of the languages in `i18n`.
    pub language: String,
    pub name: String,
    pub size: Size,
    pub replace_taskbar: bool,
    pub win_key: bool,
    pub alt_tab: bool,
    pub media_keys: bool,
    /// Win+V opens our list of copied things.
    pub clips_key: bool,
    /// Win+J talks to the assistant, and stops it.
    pub talk_key: bool,
    /// Say on the bar how to begin, while nothing goes on.
    /// The colour of being away, or empty for that of the theme.
    pub away_colour: String,
    pub talk_hint: bool,
    pub clock: Clock,
    /// A second clock under the first: how Windows calls the time zone. Empty for none.
    pub second_clock: String,
    /// A light next to it: whether they are at work there.
    pub office: bool,
    /// From and to, in whole hours there.
    pub office_start: u8,
    pub office_end: u8,
    pub week_starts_monday: bool,
    pub welcomed: bool,
    /// Ask GitHub for new versions.
    pub updates: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub theme: Theme,
    pub glass: Glass,
    /// 0.3 (clear) – 0.95 (nearly solid).
    pub tint: f32,
    pub scheme: Scheme,
    /// `#rrggbb`; empty follows the scheme, or the wallpaper without one.
    pub accent: String,
    pub font: String,
    pub style: MotionStyle,
    pub speed: MotionSpeed,
    pub marquee: bool,
    pub album_colour: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bar {
    pub edge: Edge,
    pub align: Align,
    pub order: Vec<Island>,
    /// Up to which version islands have been offered; new ones are added once and then left to the user.
    #[serde(default)]
    pub known: u8,
    pub all_screens: bool,
    /// Only with a bar on every screen.
    pub apps_on: AppsOn,
    /// Open panels beside the bar without moving its islands.
    pub floating_panels: bool,
    pub hide: Hide,
    /// Only while the bar never hides.
    pub reserve_space: bool,
    /// App icon size in device-independent pixels.
    pub icon_size: f32,
    pub magnify: bool,
    pub middle_click_closes: bool,
    pub labels: bool,
    pub disk: DiskShows,
    /// App ids. `None` until the first change: then the taskbar's own pins are used.
    pub pins: Option<Vec<String>>,
    pub hidden_apps: Vec<String>,
    /// What is open stands together, with a line before the rest.
    pub open_first: bool,
    pub icons: BTreeMap<String, String>,
    pub start_pins: Option<Vec<String>>,
    /// Persistent notification icon identities, in the order they were pinned.
    pub tray_pins: Vec<String>,
}

/// Counts up when an island is added that everybody should see once.
const KNOWN: u8 = 2;

impl Bar {
    /// A new island goes to the end, but the assistant and the button for the desktop stay behind it.
    pub fn add(&mut self, i: Island) {
        let last = |o: &Island| *o == Island::ShowDesktop || matches!(o, Island::Talk | Island::Away) && i != Island::ShowDesktop;
        let at = self.order.len() - self.order.iter().rev().take_while(|o| last(o)).count();
        self.order.insert(at, i);
    }
    pub fn toggle_tray_pin(&mut self, key: &str) {
        if self.tray_pins.iter().any(|k| k == key) {
            self.tray_pins.retain(|k| k != key);
        } else {
            self.tray_pins.push(key.to_owned());
            if !self.order.contains(&Island::Tray) {
                let at = self.order.iter().position(|i| *i == Island::Status).unwrap_or(0);
                self.order.insert(at, Island::Tray);
            }
        }
    }
}

impl Bar {
    pub const ICON_SIZE_MIN: f32 = 16.0;
    pub const ICON_SIZE_MAX: f32 = 32.0;
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Home {
    pub media: bool,
    /// Apps that make sound and are no players: a part of their name each.
    pub not_players: Vec<String>,
    pub timer: bool,
    pub stash: bool,
    pub todo: bool,
    pub notifications: bool,
    pub calendar: bool,
    pub focus_minutes: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WeatherCfg {
    pub town: Option<Town>,
    pub units: Units,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchCfg {
    pub engine: Engine,
    pub files: bool,
    pub recent: bool,
    /// Every app below the pins in Start; without it the search still finds them.
    pub all_apps: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Alerts {
    pub do_not_disturb: bool,
    pub in_pill: bool,
    pub codes: bool,
    pub seconds: u32,
    pub agents: Agents,
    /// Screenshots wait in the pill for a moment, to be dragged somewhere.
    pub shots: bool,
    pub muted: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Games {
    pub step_aside: bool,
    pub exes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Feeds {
    pub github: String,
    pub calendars: Vec<String>,
    pub clipboard: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ai {
    /// Whose voice speaks in a live call: one of `live::VOICES`.
    pub voice: String,
    /// Who does the work, and which model on this computer when it is Ollama.
    pub brain: Brains,
    pub local_model: String,
    /// “Hey Drift” begins a call.
    pub wake: bool,
    /// What Claude may use of the connectors in the user's own account. Only Claude can.
    pub apps: crate::apps::Apps,
    /// Read what T3 Code knows.
    pub t3: bool,
    /// Read what the Claude app and Claude Code tell.
    pub claude: bool,
    pub codex: bool,
    /// Files and https addresses with numbers of one's own.
    pub sources: Vec<String>,
    pub number: Number,
    pub count: Count,
    pub detail: Detail,
    pub warn: bool,
    /// By account. For the others see `usage::seats`.
    pub accounts: BTreeMap<String, Seat>,
}

/// Between pink and red, and like nothing else on the bar.
pub const AWAY: &str = "#ee5b82";
impl Default for General {
    fn default() -> Self {
        Self {
            language: crate::i18n::AUTO.into(),
            name: String::new(),
            size: Size::Normal,
            replace_taskbar: true,
            win_key: true,
            alt_tab: true,
            media_keys: true,
            clips_key: true,
            talk_key: true,
            away_colour: AWAY.into(),
            talk_hint: true,
            clock: Clock::Auto,
            second_clock: String::new(),
            office: true,
            office_start: 9,
            office_end: 17,
            week_starts_monday: true,
            welcomed: false,
            updates: true,
        }
    }
}
impl Default for Look {
    fn default() -> Self {
        Self {
            theme: Theme::Auto,
            glass: Glass::Live,
            tint: 0.62,
            scheme: Scheme::Auto,
            accent: String::new(),
            font: String::new(),
            style: MotionStyle::Springy,
            speed: MotionSpeed::Normal,
            marquee: true,
            album_colour: true,
        }
    }
}
impl Default for Bar {
    fn default() -> Self {
        use Island::*;
        Self {
            edge: Edge::Bottom,
            align: Align::Center,
            order: vec![Status, Pill, Player, Apps, Ai, Talk, Away],
            known: KNOWN,
            all_screens: true,
            apps_on: AppsOn::Everywhere,
            floating_panels: true,
            open_first: true,
            hide: Hide::Never,
            reserve_space: true,
            icon_size: 26.0,
            magnify: true,
            middle_click_closes: false,
            labels: true,
            disk: DiskShows::Free,
            pins: None,
            hidden_apps: vec![],
            icons: BTreeMap::new(),
            start_pins: None,
            tray_pins: vec![],
        }
    }
}
impl Home {
    /// Is that a player? A bot that talks tells Windows the same as one that plays music.
    pub fn plays(not: &[String], app: &str) -> bool {
        let app = app.to_lowercase();
        !not.iter().any(|n| !n.is_empty() && app.contains(&n.to_lowercase()))
    }
}
impl Default for Home {
    fn default() -> Self {
        Self { media: true, not_players: vec!["bot".into()], timer: true, stash: true, todo: true, notifications: true, calendar: true, focus_minutes: 25 }
    }
}
impl Default for WeatherCfg {
    fn default() -> Self {
        Self { town: None, units: Units::Celsius }
    }
}
impl Default for SearchCfg {
    fn default() -> Self {
        Self { engine: Engine::Google, files: true, recent: true, all_apps: true }
    }
}
impl Default for Alerts {
    fn default() -> Self {
        Self { do_not_disturb: false, in_pill: true, codes: true, seconds: 6, agents: Agents::Off, shots: true, muted: vec![] }
    }
}
impl Default for Games {
    fn default() -> Self {
        Self { step_aside: true, exes: vec![] }
    }
}
impl Default for Feeds {
    fn default() -> Self {
        Self { github: String::new(), calendars: vec![], clipboard: true }
    }
}

impl Default for Ai {
    fn default() -> Self {
        Self {
            brain: Brains::Claude,
            local_model: String::new(),
            voice: "Kore".into(),
            wake: true,
            apps: Default::default(),
            t3: true,
            claude: true,
            codex: true,
            sources: vec![],
            number: Number::Fullest,
            count: Count::Left,
            detail: Detail::Bars,
            warn: true,
            accounts: BTreeMap::new(),
        }
    }
}
impl Ai {
    /// What to show for a limit of which this share, 0–1, is used.
    pub fn shown(&self, used: f32) -> f32 {
        match self.count {
            Count::Left => 1.0 - used,
            Count::Used => used,
        }
    }
}
impl Config {
    /// One bad value must not throw away the whole file, so each section is read on its own.
    pub fn parse(text: &str) -> Config {
        let Ok(t) = text.parse::<toml::Table>() else { return Config::default() };
        fn section<T: for<'a> Deserialize<'a> + Default + Serialize>(t: &toml::Table, k: &str) -> T {
            let Some(v) = t.get(k) else { return T::default() };
            if let Ok(x) = v.clone().try_into() {
                return x;
            }
            // Drop the keys that do not parse, keep the rest.
            let mut good = toml::Table::new();
            for (key, val) in v.as_table().into_iter().flatten() {
                let mut one = toml::Table::new();
                one.insert(key.clone(), val.clone());
                if toml::Value::Table(one).try_into::<T>().is_ok() {
                    good.insert(key.clone(), val.clone());
                }
            }
            toml::Value::Table(good).try_into().unwrap_or_default()
        }
        let mut c = Config {
            general: section(&t, "general"),
            look: section(&t, "look"),
            bar: section(&t, "bar"),
            home: section(&t, "home"),
            weather: section(&t, "weather"),
            search: section(&t, "search"),
            alerts: section(&t, "alerts"),
            games: section(&t, "games"),
            feeds: section(&t, "feeds"),
            ai: section(&t, "ai"),
            setups: match (t.get("setups"), t.get("work")) {
                (Some(s), _) => s.as_array().into_iter().flatten().filter_map(|s| s.clone().try_into().ok()).collect(),
                // From when there was only one.
                (None, Some(w)) => vec![Setup { items: w.clone().try_into().unwrap_or_default(), ..Setup::new("start work") }],
                _ => Config::default().setups,
            },
        };
        c.repair();
        c
    }
    /// Does anything need the notifications of other programs? If not, nobody reads them.
    pub fn reads_notifications(&self) -> bool {
        self.home.notifications || self.alerts.in_pill || self.alerts.codes
    }
    pub fn repair(&mut self) {
        // A language this version does not have, from a newer one or a typo, follows the system.
        if crate::i18n::find(&self.general.language).is_none() {
            self.general.language = crate::i18n::AUTO.into();
        }
        let mut seen = std::collections::HashSet::new();
        self.bar.order.retain(|i| seen.insert(*i));
        for (must, at) in [(Island::Pill, self.bar.order.len() / 2), (Island::Status, 0), (Island::Apps, usize::MAX)] {
            if !self.bar.order.contains(&must) {
                self.bar.order.insert(at.min(self.bar.order.len()), must);
            }
        }
        // Settings from before there was an assistant. What nobody has changed since follows the new defaults.
        if !self.bar.order.contains(&Island::Talk) {
            use Island::*;
            if self.bar.order == [Disk, Memory, Cpu, Status, Pill, Apps, Ai] {
                self.bar.order = Bar::default().order;
            } else {
                self.bar.add(Talk);
            }
            if self.ai.detail == Detail::Rings {
                self.ai.detail = Detail::Bars;
            }
        }
        if self.bar.known < 1 && !self.bar.order.contains(&Island::Player) {
            let at = self.bar.order.iter().position(|i| *i == Island::Pill).map_or(0, |i| i + 1);
            self.bar.order.insert(at, Island::Player);
        }
        if self.bar.known < 2 && !self.bar.order.contains(&Island::Away) {
            let at = self.bar.order.iter().position(|i| *i == Island::Talk).map_or(self.bar.order.len(), |i| i + 1);
            self.bar.order.insert(at, Island::Away);
        }
        self.bar.known = KNOWN;
        self.look.tint = if self.look.tint.is_finite() { self.look.tint.clamp(0.3, 0.95) } else { 0.62 };
        self.bar.icon_size = if self.bar.icon_size.is_finite() { self.bar.icon_size.clamp(Bar::ICON_SIZE_MIN, Bar::ICON_SIZE_MAX).round() } else { 26.0 };
        if !matches!(self.look.accent.as_str(), "" | "windows") && Color::parse(&self.look.accent).is_none() {
            self.look.accent.clear();
        }
        if !self.general.away_colour.is_empty() && Color::parse(&self.general.away_colour).is_none() {
            self.general.away_colour = AWAY.into();
        }
        self.general.office_start = self.general.office_start.min(22);
        self.general.office_end = self.general.office_end.clamp(self.general.office_start + 1, 23);
        self.alerts.seconds = self.alerts.seconds.clamp(2, 60);
        self.home.focus_minutes = self.home.focus_minutes.clamp(1, 240);
    }
    pub fn load(path: &Path) -> Config {
        let Some(t) = crate::store::read(path) else { return Config::default() };
        if t.parse::<toml::Table>().is_err() {
            // A slip made by hand would otherwise be lost for good with the next change.
            let _ = std::fs::copy(path, path.with_extension("broken.toml"));
        }
        Config::parse(&t)
    }
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let text = toml::to_string_pretty(self).map_err(std::io::Error::other)?;
        crate::store::write_atomic(path, text.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_new_island_is_offered_once() {
        let old = Config::parse("[bar]\norder = [\"status\", \"pill\", \"apps\", \"ai\", \"talk\"]\n");
        assert_eq!(old.bar.order[2], Island::Player);
        assert_eq!(old.bar.order.last(), Some(&Island::Away), "next to the voice buttons");
        let mut c = old.clone();
        c.bar.order.retain(|i| *i != Island::Player);
        assert!(!Config::parse(&toml::to_string_pretty(&c).unwrap()).bar.order.contains(&Island::Player));
    }
    #[test]
    fn the_work_setup_is_kept() {
        let item = WorkItem::new;
        let items = vec![item("Slack", "slack!App"), item("notion.so", "https://notion.so/x?v=1")];
        let mut c = Config::default();
        c.setups[0].items.clone_from(&items);
        c.setups.push(Setup::new(" “start  video” "));
        assert_eq!(c.setups[1].say, "start video");
        let text = |c: &Config| toml::to_string_pretty(c).unwrap();
        assert_eq!(Config::parse(&text(&c)).setups, c.setups);
        assert!(!items[0].site() && items[1].site());
        // From before there could be more than one.
        let old = Config::parse("[[work]]\nname = \"Slack\"\nopen = \"slack!App\"\n");
        assert_eq!((old.setups.len(), old.setups[0].say.as_str(), &old.setups[0].items[..]), (1, "start work", &items[..1]));
        assert_eq!(Config::parse("work = 3\n").setups, Config::default().setups);
        // All of them can go.
        c.setups.clear();
        assert!(Config::parse(&text(&c)).setups.is_empty());
    }
    #[test]
    fn a_bot_that_talks_is_no_player() {
        let not = Home::default().not_players;
        assert!(!Home::plays(&not, "com.example.TalkBot") && !Home::plays(&not, "helperbot.exe"));
        assert!(["Chrome", "MSEdge", "Brave", "Spotify.exe", "308046B0AF4A39CB"].iter().all(|a| Home::plays(&not, a)));
        assert!(!Home::plays(&["Notes.exe".into()], "notes.exe") && Home::plays(&["".into()], "x"));
    }
    #[test]
    fn a_setup_is_found_by_what_people_say() {
        let all = ["start work", "start video", "good morning", "start"].map(Setup::new);
        let find = |s: &str| find_setup(&all, s);
        assert_eq!((find("Start work."), find("my work setup"), find("work")), (Some(0), Some(0), Some(0)));
        assert_eq!((find("open my video apps"), find("Good morning!"), find("start")), (Some(1), Some(2), Some(3)));
        assert_eq!((find("start personal"), find(""), find("...")), (None, None, None));
    }
    #[test]
    fn every_scheme_is_readable() {
        use crate::color::Palette;
        for (accent, glass) in Scheme::ALL.iter().filter_map(|s| s.colours()) {
            for dark in [true, false] {
                let p = Palette::new(dark, accent, 0.7).with_glass(glass);
                assert!(p.text.contrast(p.solid) > 7.0 && p.on_accent.contrast(p.accent) > 4.5, "{accent:?} dark {dark}");
                assert!(p.accent.contrast(p.solid) > 3.0, "{accent:?} dark {dark}: {}", p.accent.contrast(p.solid));
            }
        }
        assert_eq!(Config::parse("[look]\nscheme = \"ocean\"\n").look.scheme, Scheme::Ocean);
        assert_eq!(Config::parse("[look]\nscheme = \"mud\"\n").look.scheme, Scheme::Auto);
    }
    #[test]
    fn middle_click_keeps_the_old_default_and_remembers_the_choice() {
        let mut c = Config::parse("[bar]\nmagnify = false");
        assert!(!c.bar.middle_click_closes);
        c.bar.middle_click_closes = true;
        let saved = Config::parse(&toml::to_string_pretty(&c).unwrap());
        assert!(saved.bar.middle_click_closes);
        assert!(!saved.bar.magnify);
    }

    #[test]
    fn settings_from_before_the_assistant() {
        use Island::*;
        let old = Config::parse("[bar]\norder = [\"disk\", \"memory\", \"cpu\", \"status\", \"pill\", \"apps\", \"ai\"]\n[ai]\ndetail = \"rings\"\n");
        assert_eq!((&old.bar.order, old.ai.detail), (&Bar::default().order, Detail::Bars));
        // Whoever has arranged the bar keeps it that way.
        let own = Config::parse("[bar]\norder = [\"cpu\", \"status\", \"pill\", \"apps\", \"show-desktop\"]\n");
        assert_eq!(own.bar.order, [Cpu, Status, Pill, Player, Apps, Talk, Away, ShowDesktop]);
        // Chosen since, it stays.
        let rings = Config::parse("[bar]\norder = [\"status\", \"pill\", \"apps\", \"ai\", \"talk\"]\n[ai]\ndetail = \"rings\"\n");
        assert_eq!(rings.ai.detail, Detail::Rings);
        let mut bar = Bar::default();
        bar.add(Disk);
        bar.add(ShowDesktop);
        bar.add(Cpu);
        assert_eq!(bar.order, [Status, Pill, Player, Apps, Ai, Disk, Cpu, Talk, Away, ShowDesktop]);
    }

    #[test]
    fn round_trip() {
        let mut c = Config::default();
        c.bar.icons.insert("app".into(), "C:\\x.png".into());
        c.weather.town = Some(Town { name: "Łódź".into(), region: "PL".into(), lat: 51.7, lon: 19.4 });
        c.bar.pins = Some(vec!["a".into()]);
        assert!(Config::parse("[bar]\nall_screens = false").bar.floating_panels);
        c.bar.floating_panels = false;
        assert!(!c.bar.order.contains(&Island::ShowDesktop));
        c.bar.order.push(Island::ShowDesktop);
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
    }

    #[test]
    fn tray_pins_keep_their_order_and_their_place_on_the_bar() {
        let mut c = Config::parse("[bar]\norder = [\"status\", \"pill\", \"apps\"]");
        assert!(c.bar.tray_pins.is_empty() && !c.bar.order.contains(&Island::Tray));
        c.bar.toggle_tray_pin("app:chat:1");
        c.bar.toggle_tray_pin("guid:2222");
        assert_eq!(c.bar.tray_pins, ["app:chat:1", "guid:2222"]);
        assert!(c.bar.order.windows(2).any(|pair| pair == [Island::Tray, Island::Status]));
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
        c.bar.toggle_tray_pin("app:chat:1");
        assert_eq!(c.bar.tray_pins, ["guid:2222"]);
        c.bar.order.rotate_left(1);
        c.bar.toggle_tray_pin("guid:2222");
        c.bar.toggle_tray_pin("app:chat:1");
        assert_eq!(c.bar.order.last(), Some(&Island::Tray));
        assert_eq!(c.bar.order.iter().filter(|i| **i == Island::Tray).count(), 1);
    }
    #[test]
    fn languages_round_trip() {
        for lang in ["auto", "en", "pl", "ru"] {
            let c = Config::parse(&format!("[general]\nlanguage = \"{lang}\"\n"));
            assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
            assert_eq!(c.general.language, lang);
        }
        assert_eq!(Config::parse("[general]\nlanguage = \"unknown\"\n").general.language, "auto");
    }
    #[test]
    fn one_bad_value_costs_one_value() {
        let c = Config::parse("[look]\ntint = \"lots\"\nglass = \"solid\"\n[general]\nname = \"Ola\"\nsize = \"gigantic\"\n[bar]\norder = [\"cpu\", \"cpu\"]\n");
        assert_eq!((c.look.glass, c.look.tint, c.general.name.as_str(), c.general.size), (Glass::Solid, 0.62, "Ola", Size::Normal));
        for must in [Island::Pill, Island::Apps, Island::Status] {
            assert_eq!(c.bar.order.iter().filter(|i| **i == must).count(), 1);
        }
        assert_eq!(Config::parse("not toml ["), Config::default());
    }
    #[test]
    fn limits_count_down_unless_told_otherwise() {
        let ai = |s: &str| Config::parse(s).ai;
        assert_eq!((ai("").shown(0.25), ai("[ai]\ncount = \"used\"\n").shown(0.25)), (0.75, 0.25));
    }
    #[test]
    fn a_broken_file_is_kept() {
        let p = std::env::temp_dir().join(format!("drift-{}.toml", std::process::id()));
        std::fs::write(&p, "[look\ntint = 0.5").unwrap();
        assert_eq!(Config::load(&p), Config::default());
        let copy = p.with_extension("broken.toml");
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), "[look\ntint = 0.5");
        let _ = (std::fs::remove_file(p), std::fs::remove_file(copy));
    }
    #[test]
    fn values_are_clamped() {
        let c = Config::parse("[look]\ntint = 9.0\naccent = \"red\"\n[alerts]\nseconds = 0\n");
        assert_eq!((c.look.tint, c.look.accent.as_str(), c.alerts.seconds), (0.95, "", 2));
        assert_eq!(Config::parse("[look]\naccent = \"windows\"\n").look.accent, "windows");
    }
}
