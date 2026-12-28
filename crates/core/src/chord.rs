//! Keyboard shortcuts the assistant may press, and how sure somebody has to be about each.
use crate::deeds::Care;

/// Names of keys, with ctrl, shift and alt before the one that counts.
#[derive(Clone, Debug, PartialEq)]
pub struct Chord(pub Vec<String>);

const HOLD: [&str; 3] = ["ctrl", "shift", "alt"];
const NAMED: &[&str] = &["up", "down", "left", "right", "home", "end", "pageup", "pagedown", "escape", "tab", "space", "enter", "delete", "backspace", "plus", "minus"];

impl Chord {
    /// `Ctrl+Shift+T`
    pub fn read(s: &str) -> Result<Chord, String> {
        let mut keys: Vec<String> = vec![];
        for k in s.to_lowercase().split('+').map(str::trim) {
            let k = match k {
                "control" => "ctrl",
                "esc" => "escape",
                "return" => "enter",
                "del" => "delete",
                "arrowup" => "up",
                "arrowdown" => "down",
                "arrowleft" => "left",
                "arrowright" => "right",
                "page up" => "pageup",
                "page down" => "pagedown",
                k => k,
            };
            keys.push(k.into());
        }
        let Some((last, before)) = keys.split_last() else { return Err("No key".into()) };
        let f = last.strip_prefix('f').and_then(|n| n.parse::<u8>().ok()).is_some_and(|n| (1..=12).contains(&n));
        let one = last.len() == 1 && last.bytes().all(|b| b.is_ascii_alphanumeric());
        if !(NAMED.contains(&last.as_str()) || f || one) || before.iter().any(|k| !HOLD.contains(&k.as_str())) {
            return Err(format!("{s} is not a shortcut you can press. The Windows key is not available."));
        }
        // Deletes for good.
        if last == "delete" && before.iter().any(|k| k == "shift") {
            return Err("That would delete without the Recycle Bin".into());
        }
        Ok(Chord(keys))
    }
    pub fn care(&self) -> Care {
        let s = self.0.join("+");
        match s.as_str() {
            "enter" | "ctrl+enter" | "alt+s" => Care::Word("send"),
            "delete" | "ctrl+d" => Care::Word("delete"),
            // Looks, moves about, or plays.
            "up" | "down" | "left" | "right" | "home" | "end" | "pageup" | "pagedown" | "escape" | "tab" | "f5" | "f11" | "f" | "m" | "k" | "j" | "l" => Care::Go,
            "ctrl+t" | "ctrl+n" | "ctrl+tab" | "ctrl+shift+tab" | "ctrl+shift+t" | "ctrl+plus" | "ctrl+minus" | "ctrl+0" | "ctrl+f" | "ctrl+r" | "ctrl+c" | "ctrl+home" | "ctrl+end" | "alt+left"
            | "alt+right" => Care::Go,
            // Space presses whatever has the keyboard. That and all the rest is asked about.
            _ => Care::Yes,
        }
    }
    pub fn text(&self) -> String {
        self.0.iter().map(|k| k[..1].to_uppercase() + &k[1..]).collect::<Vec<_>>().join("+")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keys_are_read_and_sorted() {
        let care = |s: &str| Chord::read(s).unwrap().care();
        assert_eq!(Chord::read("Control + Shift + T").unwrap().text(), "Ctrl+Shift+T");
        assert_eq!((care("Up"), care("alt+left"), care("ctrl+w"), care("space")), (Care::Go, Care::Go, Care::Yes, Care::Yes));
        assert_eq!((care("Return"), care("Ctrl+Enter"), care("Del")), (Care::Word("send"), Care::Word("send"), Care::Word("delete")));
        for bad in ["win+r", "", "ctrl", "ctrl+", "shift+delete", "a+b", "f13", "é", "ctrl+alt+shift"] {
            assert!(Chord::read(bad).is_err(), "{bad}");
        }
    }
}
