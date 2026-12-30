//! Quick notes: “Hey Drift, note: send Anna the guide.” One line each in a text file, so that they open anywhere.
use crate::date::{Date, DAY};

/// The file, in the documents of the user.
pub const FILE: &str = "Drift notes.txt";
/// Nobody dictates more than this in one go.
const LONGEST: usize = 2000;
/// How many are read out or handed over at once.
const MOST: usize = 60;

fn words(text: &str) -> Vec<(usize, usize, String)> {
    let mut out: Vec<(usize, usize, String)> = vec![];
    let mut from = None;
    for (i, c) in text.char_indices().chain([(text.len(), ' ')]) {
        match (c.is_alphanumeric() || matches!(c, '\'' | '’'), from) {
            (true, None) => from = Some(i),
            (false, Some(f)) => {
                out.push((f, i, text[f..i].to_lowercase().replace(['\'', '’'], "")));
                from = None;
            }
            _ => {}
        }
    }
    out
}
/// What to write down, when that is a note. Understood here, so that it is quick and goes nowhere.
pub fn taken(text: &str) -> Option<String> {
    let w = words(text);
    let is = |i: usize, all: &[&str]| w.get(i).is_some_and(|x| all.contains(&x.2.as_str()));
    let mut i = 0;
    while is(i, &["please", "can", "could", "you", "ok", "okay", "so", "and", "quick", "lets", "just"]) {
        i += 1;
    }
    i = match () {
        _ if is(i, &["take", "make", "add", "save", "write", "leave"]) => {
            i += 1;
            i += is(i, &["down"]) as usize;
            i += is(i, &["a", "another", "one", "this"]) as usize;
            i += is(i, &["quick", "new", "more"]) as usize;
            if !is(i, &["note"]) {
                return None;
            }
            i + 1
        }
        _ if is(i, &["note"]) => i + 1,
        // What the ear makes of “note: send”. Fewer words are about the list.
        _ if is(i, &["notes"]) && w.len() > i + 3 => i + 1,
        _ if is(i, &["jot"]) && is(i + 1, &["down"]) => i + 2,
        _ => return None,
    };
    i += is(i, &["down"]) as usize;
    // “Take a note to call Anna” loses nothing by that.
    if is(i, &["that", "of", "to", "saying", "for", "about"]) {
        i += 1;
        i += (is(i - 1, &["of"]) && is(i, &["this", "that"])) as usize;
    }
    let rest = text[w.get(i)?.0..].trim();
    let mut c = rest.chars();
    let first = c.next()?;
    Some((first.to_uppercase().collect::<String>() + c.as_str()).split_whitespace().collect::<Vec<_>>().join(" ").chars().take(LONGEST).collect())
}
/// Does somebody want to see the list?
pub fn opened(text: &str) -> bool {
    let w: Vec<String> = words(text).into_iter().map(|w| w.2).filter(|w| !["please", "can", "could", "you", "up", "me", "all", "of", "the", "drift"].contains(&w.as_str())).collect();
    matches!(w.iter().map(String::as_str).collect::<Vec<_>>()[..], ["open" | "show", "my", "notes"] | ["open" | "show", "notes"])
}
/// `now` in seconds of local time.
pub fn line(now: i64, text: &str) -> String {
    let m = crate::date::minutes(now);
    format!("{} {:02}:{:02}  {}\r\n", Date::of(now).key(), m / 60, m % 60, text.split_whitespace().collect::<Vec<_>>().join(" "))
}
/// The notes of the last days, oldest first; what has no date belongs to nobody knows when, and is left out.
pub fn recent(file: &str, now: i64, days: i64) -> String {
    let first = Date::of(now - (days.clamp(1, 366) - 1) * DAY);
    let mut v: Vec<&str> = file.trim_start_matches('\u{feff}').lines().map(str::trim).filter(|l| l.get(..10).and_then(Date::parse).is_some_and(|d| d >= first)).collect();
    // How the user usually does something is still wanted when many other notes came after it.
    let mut more = v.len().saturating_sub(MOST);
    v.retain(|l| {
        let goes = more > 0 && !l.contains("  Usual");
        more -= goes as usize;
        !goes
    });
    if v.is_empty() {
        return "There are no notes from that time.".into();
    }
    v.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn usual_steps_are_not_pushed_out() {
        let day = Date::new(2026, 12, 30).at(600);
        let file = line(day, "Usual timesheet: 15 minutes of admin first") + &(0..MOST + 5).map(|i| line(day, &format!("Note {i}"))).collect::<String>();
        let v = recent(&file, day, 366);
        assert!(v.contains("Usual timesheet") && !v.contains("Note 5\n") && v.contains(&format!("Note {}", MOST + 4)) && v.lines().count() == MOST);
    }
    #[test]
    fn notes_are_understood() {
        for (said, note) in [
            ("Note: send Anna the guide.", "Send Anna the guide."),
            ("note send Anna the guide", "Send Anna the guide"),
            ("Take note of the price, 80 pounds.", "The price, 80 pounds."),
            ("Can you take a note that Mark wants the report on Friday?", "Mark wants the report on Friday?"),
            ("Take a quick note. Lisa is off on Monday.", "Lisa is off on Monday."),
            ("Please make a note to call Anna", "Call Anna"),
            ("Note down this number 12", "This number 12"),
            ("Jot down that it’s €5", "It’s €5"),
            ("take note of this: ask for a discount", "Ask for a discount"),
            ("notes send Aaron the guide.", "Send Aaron the guide."),
        ] {
            assert_eq!(taken(said).as_deref(), Some(note), "{said}");
        }
        for said in ["Open Notepad", "notes", "Note", "Take a note.", "Open my notes", "Take a screenshot", "Make a table", "What did I note today?", "Add Slack to start work", "", "Notion"] {
            assert_eq!(taken(said), None, "{said}");
        }
        assert!(opened("Open my notes.") && opened("Can you show me my notes?") && !opened("Read my notes") && !opened("Open Notepad"));
    }
    #[test]
    fn the_last_days_are_read() {
        let now = Date::new(2026, 12, 28).at(22 * 60 + 40);
        let file = String::from("\u{feff}2026-12-20 09:00  Old\r\nwritten by hand\r\n") + &line(now - DAY, "Yesterday") + &line(now, "Send  Anna\nthe guide");
        assert!(file.ends_with("2026-12-28 22:40  Send Anna the guide\r\n"), "{file}");
        assert_eq!(recent(&file, now, 1), "2026-12-28 22:40  Send Anna the guide");
        assert_eq!(recent(&file, now, 2).lines().count(), 2);
        assert!(recent("", now, 7).starts_with("There are no notes"));
        assert_eq!(recent(&line(now, "x").repeat(100), now, 1).lines().count(), MOST);
    }
}
