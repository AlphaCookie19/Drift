//! Turning speech into text on this computer: which model does it, and what to make of what it says.

/// Whisper "small", for English, made smaller. Good enough for commands, and quick without a graphics card.
pub const MODEL: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small.en-q5_1.bin";
pub const SIZE: u64 = 190_098_681;
pub const SUM: &str = "bfdff4894dcb76bbf647d56263ea2a96645423f1669176f4844a1bf8e478ad30";
pub const FILE: &str = "whisper-small.en-q5_1.bin";
/// A model to fetch once, and what to tell it.
pub struct Model {
    pub from: &'static str,
    pub size: u64,
    pub sum: &'static str,
    pub file: &'static str,
    pub hint: &'static str,
}
/// The smallest one. It only has to know its own name, which the hint makes much more likely.
pub const WAKE: Model = Model {
    from: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-tiny.en-q5_1.bin",
    size: 32_166_155,
    sum: "c77c5766f1cef09b6b7d47f21b546cbddd4157886b3b5d6d4f709e91e66c7c2b",
    file: "whisper-tiny.en-q5_1.bin",
    hint: "Hey Drift.",
};
/// Samples per second, in one channel.
pub const RATE: u32 = 16_000;
/// The longest recording, in seconds.
pub const LONGEST: usize = 120;

/// Nobody spoke. The model would make something up.
pub fn silent(v: &[i16]) -> bool {
    // A click of the button is loud too, but short: several tenths of a second have to be loud.
    let loud = v.chunks(RATE as usize / 10).filter(|c| c.iter().any(|s| s.unsigned_abs() > 500)).count();
    loud < 2
}
/// How much of the model's window of 30 seconds is needed. Short commands are done much sooner this way.
pub fn window(samples: usize) -> i32 {
    // 50 steps a second, and some room for the last word.
    (samples / 320 + 128).min(1500) as i32
}
/// Waiting for more threads than there are real cores makes it many times slower.
pub fn threads(logical: usize) -> i32 {
    (logical / 2).clamp(1, 8) as i32
}
/// Was that “Hey Drift”? The model writes the name in several ways. Measured with 16 voices, some of them in noise: 185 of
/// 192 were understood, and none of 108 sentences that sound alike.
pub fn called(text: &str) -> bool {
    let text = text.to_lowercase().replace(['\'', '’'], "");
    let mut w = text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).peekable();
    w.next_if_eq(&"and");
    let (Some(first), Some(name)) = (w.next(), w.next()) else { return false };
    let next = w.next();
    let drift = ["drift", "dreft", "drif"].iter().any(|d| name.starts_with(d));
    match first {
        "hey" | "hay" | "hi" | "pay" => {
            drift
                || name == "dr" && next.is_none_or(|n| ["hey", "hay", "drift", "open"].contains(&n))
                || name == "draft" && !next.is_some_and(|n| ["a", "an", "the", "in", "me", "my", "some", "this", "it", "up", "and"].contains(&n))
        }
        // Only on its own: “a drift car” is something else.
        "a" | "he" | "hade" | "hage" => name == "drift" && next.is_none_or(|n| ["hey", "he", "a"].contains(&n)),
        _ => false,
    }
}

/// What was said after the name in the same breath; empty when it was only the name. `None`: that is not its name.
pub fn after_name(text: &str) -> Option<String> {
    if !called(text) {
        return None;
    }
    let mut rest = text;
    let mut next = || {
        let from = rest.find(char::is_alphanumeric)?;
        let len = rest[from..].find(|c: char| !c.is_alphanumeric()).unwrap_or(rest.len() - from);
        let word = rest[from..from + len].to_lowercase();
        let before = rest;
        rest = &rest[from + len..];
        Some((word, &before[from..]))
    };
    if next()?.0 == "and" {
        next();
    }
    next();
    // The hint makes it say the name once more now and then.
    let mut hey = false;
    loop {
        match next() {
            Some((w, _)) if ["hey", "hay"].contains(&w.as_str()) => hey = true,
            // Cut off in the middle of it, too.
            Some((w, _)) if w.starts_with("drif") || hey && ["d", "dr"].contains(&w.as_str()) => hey = false,
            Some((_, from)) => return Some(from.trim().to_string()),
            None => return Some(String::new()),
        }
    }
}

/// So short that it can only have been the name, whatever the small model makes of the silence after it.
pub fn only_name(piece: usize) -> bool {
    piece <= RATE as usize * 14 / 10
}
/// What the better model should expect after the name.
pub const AFTER_HINT: &str = "Hey Drift, note: send Anna the file. Hey Drift, take a note. Hey Drift, what did I note today?";

const FRAME: usize = RATE as usize / 50;
/// A pause this long, in frames, ends what is said after the name.
const OVER: usize = 45;
/// Nobody asks for something for longer, but a meeting goes on in the background.
const LONG: usize = RATE as usize * 25;
#[derive(Debug, PartialEq)]
pub enum Cut {
    /// The beginning of something. Is it the name?
    Start(Vec<i16>),
    /// All of it, after `go_on`.
    Whole(Vec<i16>),
}
/// Cuts what the microphone hears into what is worth a look: the beginning of everything that is said after a pause.
#[derive(Default)]
pub struct Pieces {
    rest: Vec<i16>,
    /// The last moment before it, so that the first sound is not cut off.
    before: std::collections::VecDeque<i16>,
    piece: Vec<i16>,
    /// How loud it is when nobody speaks, and for how many frames nobody has.
    floor: f32,
    quiet: usize,
    voiced: usize,
    /// Somebody goes on talking, and it was looked at already.
    past: bool,
    /// It began with the name, and is kept until it is over.
    whole: Option<Vec<i16>>,
}
impl Pieces {
    /// That was the name. Keep it, and what follows.
    pub fn go_on(&mut self, start: Vec<i16>) {
        self.whole = Some(start);
    }
    /// Does somebody still speak?
    pub fn speaking(&self) -> bool {
        self.quiet < 20
    }
    pub fn add(&mut self, part: &[i16]) -> Option<Cut> {
        self.rest.extend_from_slice(part);
        let mut out = None;
        while self.rest.len() >= FRAME {
            let f: Vec<i16> = self.rest.drain(..FRAME).collect();
            out = self.frame(&f).or(out);
        }
        out
    }
    fn frame(&mut self, f: &[i16]) -> Option<Cut> {
        let loud = (f.iter().map(|s| (*s as f32).powi(2)).sum::<f32>() / FRAME as f32).sqrt();
        // Down at once, up slowly: a fan becomes part of the room, a sentence does not.
        self.floor = if self.floor == 0.0 || loud < self.floor { loud.max(20.0) } else { self.floor * 1.002 };
        let speaks = loud > (self.floor * 3.0).max(150.0);
        self.quiet = if speaks { 0 } else { self.quiet + 1 };
        if self.quiet > 12 {
            self.past = false;
        }
        if let Some(w) = &mut self.whole {
            w.extend_from_slice(f);
            if self.quiet < OVER && w.len() < LONG {
                return None;
            }
            self.past = self.quiet < OVER;
            return self.whole.take().map(Cut::Whole);
        }
        if self.piece.is_empty() {
            if speaks && !self.past {
                self.piece.extend(self.before.drain(..));
                (self.voiced, self.past) = (0, true);
            } else {
                self.before.extend(f);
                let extra = self.before.len().saturating_sub(FRAME * 12);
                self.before.drain(..extra);
                return None;
            }
        }
        self.piece.extend_from_slice(f);
        self.voiced += speaks as usize;
        if self.quiet < 20 && self.piece.len() < RATE as usize * 22 / 10 {
            return None;
        }
        let mut p = std::mem::take(&mut self.piece);
        // A cough or a key is over sooner than the name is said.
        if self.voiced < 12 {
            return None;
        }
        p.resize(p.len().max(RATE as usize * 11 / 10), 0);
        Some(Cut::Start(p))
    }
}
/// Names it would otherwise mishear: the user's apps.
pub fn hint(apps: &[String]) -> String {
    let mut s = String::from("Commands for a computer: open YouTube, search, play, delete, move, close.");
    for a in apps.iter().map(|a| a.trim()).filter(|a| !a.is_empty() && a.len() < 30).take(12) {
        s += &format!(" {a}.");
    }
    s
}
/// What was said, without what the model adds for noises. `None` for nothing.
pub fn clean(text: &str) -> Option<String> {
    let mut out = String::new();
    let mut deep = 0;
    for c in text.chars() {
        match c {
            '[' | '(' => deep += 1,
            ']' | ')' => deep = (deep - 1).max(0),
            _ if deep == 0 && !matches!(c, '*' | '♪') => out.push(if c.is_control() { ' ' } else { c }),
            _ => {}
        }
    }
    let out = out.split_whitespace().collect::<Vec<_>>().join(" ");
    // One long word over and over is what it says when it is lost.
    let words: Vec<&str> = out.split(' ').collect();
    let lost = words.len() > 6 && words.iter().all(|w| *w == words[0]);
    (out.chars().any(char::is_alphanumeric) && !lost).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn noises_are_not_words() {
        assert_eq!(clean(" Open YouTube.\n"), Some("Open YouTube.".into()));
        assert_eq!(clean(" [BLANK_AUDIO] "), None);
        assert_eq!(clean("(keyboard clicking) Close Notepad. ♪"), Some("Close Notepad.".into()));
        assert_eq!((clean("..."), clean("the the the the the the the the")), (None, None));
    }
    #[test]
    fn it_knows_its_name() {
        for t in ["Hey Drift.", " Hey, Drift, open YouTube.", "Hey Drifter. Hey", "hey dr. Hey", "Hey, draft open YouTube", "And hey, drift", "A drift."] {
            assert!(called(t), "{t}");
        }
        for t in ["", "Hey", "Drift", "Hey Drew.", "Hey dude", "Hey, draft an email.", "Hey Draft in email.", "A drift car", "He drifts away.", "They drift apart", "Open the draft", "Okay"] {
            assert!(!called(t), "{t}");
        }
    }
    #[test]
    fn only_the_beginning_of_what_is_said_is_looked_at() {
        let tone = |ms: usize, a: f32| (0..RATE as usize * ms / 1000).map(|i| ((i as f32 * 0.2).sin() * a) as i16).collect::<Vec<_>>();
        let run = |p: &mut Pieces, v: Vec<i16>| {
            v.chunks(1600)
                .filter_map(|c| p.add(c))
                .map(|p| match p {
                    Cut::Start(p) | Cut::Whole(p) => p.len() / 160,
                })
                .collect::<Vec<_>>()
        };
        let mut p = Pieces::default();
        assert_eq!(run(&mut p, tone(2000, 30.0)), [0usize; 0], "a quiet room");
        let v = run(&mut p, [tone(700, 4000.0), tone(1000, 30.0)].concat());
        assert!(v.len() == 1 && (110..150).contains(&v[0]), "{v:?}");
        let v = run(&mut p, [tone(9000, 4000.0), tone(1000, 30.0)].concat());
        assert!(v.len() == 1 && (215..225).contains(&v[0]), "a long speech is looked at once: {v:?}");
        assert_eq!(run(&mut p, [tone(60, 9000.0), tone(1000, 30.0)].concat()), [0usize; 0], "a click");
    }
    #[test]
    fn what_follows_the_name_is_kept() {
        for (t, rest) in [
            ("Hey Drift.", ""),
            ("Hey, Drift, note: send Anna the guide.", "note: send Anna the guide."),
            ("Hey Drift. Hey Drift. Open YouTube.", "Open YouTube."),
            ("And hey, drift", ""),
            (" Hey Drift. Hey Drifter. Hey Dr", ""),
            ("Hey Dr. Hey Dr. Hey", ""),
            ("Hey Drift, Dr. Reid called", "Dr. Reid called"),
        ] {
            assert_eq!(after_name(t).as_deref(), Some(rest), "{t}");
        }
        assert_eq!(after_name("They drift apart"), None);
        let tone = |ms: usize, a: f32| (0..RATE as usize * ms / 1000).map(|i| ((i as f32 * 0.2).sin() * a) as i16).collect::<Vec<_>>();
        let mut p = Pieces::default();
        let sound = [tone(1000, 30.0), tone(4000, 4000.0), tone(500, 30.0), tone(1500, 4000.0), tone(3000, 30.0)].concat();
        let mut cuts = vec![];
        for c in sound.chunks(1600) {
            match p.add(c) {
                Some(Cut::Start(s)) if cuts.is_empty() => {
                    assert!(p.speaking());
                    p.go_on(s);
                    cuts.push(0);
                }
                Some(Cut::Whole(w)) => cuts.push(w.len() / 1600),
                Some(Cut::Start(_)) => panic!("it is over"),
                None => {}
            }
        }
        // Six seconds with the pause in it, a little before and the end of it.
        assert!(cuts.len() == 2 && (66..74).contains(&cuts[1]), "{cuts:?}");
    }
    #[test]
    fn silence_is_noticed() {
        assert!(silent(&[]) && silent(&vec![20; 32000]));
        let mut click = vec![0i16; 32000];
        click[100] = 9000;
        assert!(silent(&click));
        assert!(!silent(&(0..32000).map(|i| if i % 50 == 0 { 3000 } else { 0 }).collect::<Vec<_>>()));
    }
    #[test]
    fn short_ones_need_less() {
        assert_eq!((window(16000), window(16000 * 60)), (178, 1500));
        assert_eq!((threads(1), threads(8), threads(64)), (1, 4, 8));
        assert!(hint(&["Slack".into(), " ".into()]).ends_with(" Slack."));
    }
}
