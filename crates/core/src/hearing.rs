//! Turning speech into text on this computer: which model does it, and what to make of what it says.

/// Whisper "small", for English, made smaller. Good enough for commands, and quick without a graphics card.
pub const MODEL: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small.en-q5_1.bin";
pub const SIZE: u64 = 190_098_681;
pub const SUM: &str = "bfdff4894dcb76bbf647d56263ea2a96645423f1669176f4844a1bf8e478ad30";
pub const FILE: &str = "whisper-small.en-q5_1.bin";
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
