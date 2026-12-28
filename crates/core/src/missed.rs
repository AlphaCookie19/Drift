//! What happened while nobody was at the computer. Notifications of the last hours are kept in memory, never on the disk,
//! and are only passed on when the user asks about them.
use crate::date::{minutes, Date};
use std::collections::VecDeque;

/// Without a mouse or a key for that long somebody is away.
pub const QUIET: i64 = 300;
/// Whoever said so themselves still has to leave: until then moving the mouse does not mean they are back.
const LEFT: i64 = 60;
/// How recent the last movement is when somebody is back.
const BACK: i64 = 8;
/// How long the button says how long it was.
pub const GREET: i64 = 10;
const KEEP: i64 = 24 * 3600;
const MOST: usize = 300;
const LONG: usize = 220;

#[derive(Clone, Debug, PartialEq)]
struct Item {
    at: i64,
    app: String,
    text: String,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Away {
    pub since: i64,
    pub by_hand: bool,
    left: bool,
}
#[derive(Clone, Debug, Default)]
pub struct Missed {
    items: VecDeque<Item>,
    pub away: Option<Away>,
    /// The last time somebody was away, from when to when.
    pub last: Option<(i64, i64)>,
}
impl Missed {
    /// All times are local. What was said twice within a moment is kept once.
    pub fn add(&mut self, at: i64, app: &str, title: &str, body: &str) {
        let words = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
        let text: String = [words(title), words(body)].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(": ").chars().take(LONG).collect();
        // A code to sign in with is nobody else's business.
        if text.is_empty() || crate::codes::find(&format!("{title}\n{body}")).is_some() {
            return;
        }
        if self.items.iter().any(|i| i.text == text && (i.at - at).abs() < 10) {
            return;
        }
        let place = self.items.iter().rposition(|i| i.at <= at).map_or(0, |p| p + 1);
        self.items.insert(place, Item { at, app: app.into(), text });
        let newest = self.items.back().map_or(at, |i| i.at);
        while self.items.len() > MOST || self.items.front().is_some_and(|i| i.at < newest - KEEP) {
            self.items.pop_front();
        }
    }
    pub fn mark(&mut self, now: i64, away: bool) {
        match (away, self.away) {
            (true, None) => self.away = Some(Away { since: now, by_hand: true, left: false }),
            (false, Some(a)) => {
                self.away = None;
                self.last = Some((a.since, now));
            }
            _ => {}
        }
    }
    /// How long somebody was away, for a moment after they have come back.
    pub fn just_back(&self, now: i64) -> Option<i64> {
        self.last.filter(|l| self.away.is_none() && (0..GREET).contains(&(now - l.1))).map(|l| l.1 - l.0)
    }
    /// `idle`: seconds without a mouse or a key. When somebody has just come back, how much there was in the meantime.
    pub fn look(&mut self, now: i64, idle: i64) -> Option<usize> {
        let Some(a) = &mut self.away else {
            if idle >= QUIET {
                self.away = Some(Away { since: now - idle, by_hand: false, left: true });
            }
            return None;
        };
        a.left |= idle >= LEFT;
        if !a.left || idle >= BACK {
            return None;
        }
        let since = a.since;
        self.mark(now, false);
        Some(self.items.iter().filter(|i| i.at >= since).count())
    }
    /// For the assistant. Without hours: since the user left the last time, or the last hour.
    pub fn tell(&self, now: i64, hours: Option<f64>) -> String {
        let clock = |t: i64| {
            let day = if Date::of(t) == Date::of(now) { "" } else { "yesterday " };
            format!("{day}{}", crate::date::clock(minutes(t), true))
        };
        let mut out = match (self.away, self.last) {
            (Some(a), _) => format!("The user is away since {}.\n", clock(a.since)),
            (None, Some((from, to))) => format!("The user was away from {} to {}.\n", clock(from), clock(to)),
            _ => String::new(),
        };
        let left = self.away.map(|a| a.since).or(self.last.map(|l| l.0));
        let from = hours.map(|h| now - (h.clamp(0.0, 24.0) * 3600.0) as i64).or(left).unwrap_or(now - 3600);
        let all: Vec<&Item> = self.items.iter().filter(|i| i.at >= from).collect();
        if all.is_empty() {
            return out + &format!("No notifications since {}.", clock(from));
        }
        out += &format!("{} notifications since {}. Nothing else is known about these apps:\n", all.len(), clock(from));
        out + &all.iter().map(|i| format!("{} {}: {}", clock(i.at), i.app, i.text)).collect::<Vec<_>>().join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const NINE: i64 = 9 * 3600;
    #[test]
    fn it_notices_who_leaves_and_comes_back() {
        let mut m = Missed::default();
        assert_eq!(m.look(NINE, 299), None);
        assert!(m.away.is_none());
        m.look(NINE, 310);
        assert_eq!(m.away.unwrap().since, NINE - 310);
        m.add(NINE + 60, "Chat", "Anna", "Are you there?");
        assert_eq!(m.look(NINE + 120, 430), None);
        assert_eq!(m.look(NINE + 600, 2), Some(1));
        assert!(m.away.is_none() && m.tell(NINE + 660, None).contains("9:01 Chat: Anna: Are you there?"), "{}", m.tell(NINE + 660, None));
    }
    #[test]
    fn whoever_says_so_may_still_touch_the_mouse() {
        let mut m = Missed::default();
        m.mark(NINE, true);
        assert_eq!((m.look(NINE + 5, 1), m.look(NINE + 30, 20)), (None, None));
        assert!(m.away.is_some_and(|a| a.by_hand));
        m.look(NINE + 100, 65);
        assert_eq!(m.look(NINE + 200, 0), Some(0));
        m.mark(NINE + 300, true);
        m.mark(NINE + 400, false);
        assert!(m.away.is_none());
        assert_eq!((m.just_back(NINE + 400), m.just_back(NINE + 409), m.just_back(NINE + 410)), (Some(100), Some(100), None));
        m.mark(NINE + 405, true);
        assert_eq!(m.just_back(NINE + 405), None);
    }
    #[test]
    fn only_what_is_recent_is_kept() {
        let mut m = Missed::default();
        m.add(NINE, "Chat", "Old", "");
        m.add(NINE, "Phone", "Old", "");
        m.add(NINE + 1, "Bank", "Your code", "Your verification code is 482913");
        assert_eq!(m.items.len(), 1);
        m.add(NINE + KEEP + 1, "Chat", "New", "");
        assert_eq!(m.items.len(), 1);
        for i in 0..400 {
            m.add(NINE + KEEP + 100 + i * 20, "Chat", &format!("n{i}"), &"x".repeat(900));
        }
        assert!(m.items.len() <= MOST && m.items.iter().all(|i| i.text.chars().count() <= LONG));
        assert!(m.tell(NINE + KEEP + 9000, Some(24.0)).contains("n399") && m.tell(NINE + KEEP + 86400, Some(24.0)).contains("yesterday"));
        assert!(m.tell(NINE + KEEP * 3, Some(1.0)).starts_with("No notifications since"));
    }
}
