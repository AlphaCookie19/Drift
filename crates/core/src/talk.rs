//! A conversation with the assistant: what was said, what is being done about it, and what has to be allowed first.
//! Nothing in here listens, thinks or clicks. Whoever does sends `News`, and this decides what there is to see.

/// Steps that are kept to look at.
const STEPS: usize = 6;

#[derive(Clone, Debug, PartialEq)]
pub enum Phase {
    Listening,
    Thinking,
    Working,
    /// Waits to be allowed to do this.
    Asking(Ask),
    Done(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Ask {
    pub what: String,
    /// A yes is not enough for this: the word has to follow.
    pub word: Option<&'static str>,
    /// There was a yes, so now it is about the word.
    pub sure: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub text: String,
    pub done: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Talk {
    pub phase: Phase,
    pub muted: bool,
    /// Somebody speaks. Otherwise it is typed, and there is nothing to mute.
    pub voice: bool,
    /// The words so far, or the whole request.
    pub said: String,
    pub steps: Vec<Step>,
}

/// What comes from the ears and from the brain.
#[derive(Clone, Debug, PartialEq)]
pub enum News {
    /// All words so far; more may follow.
    Words(String),
    /// That was all of it.
    Said(String),
    Step(String),
    Ask(String, Option<&'static str>),
    Answer(String),
}

impl Default for Talk {
    fn default() -> Self {
        Talk { phase: Phase::Listening, muted: false, voice: false, said: String::new(), steps: vec![] }
    }
}

impl Talk {
    /// It would hear something now.
    pub fn hears(&self) -> bool {
        self.phase == Phase::Listening && !self.muted
    }
    /// It is in the middle of something that can be stopped.
    pub fn busy(&self) -> bool {
        matches!(self.phase, Phase::Thinking | Phase::Working | Phase::Asking(_))
    }
    /// `false` when it changes nothing: words while muted, or an answer to something that was stopped.
    pub fn hear(&mut self, n: News) -> bool {
        match n {
            News::Words(_) | News::Said(_) if !self.hears() => return false,
            News::Words(t) => self.said = t,
            News::Said(t) => self.request(t),
            // Whoever waits for permission does nothing else in the meantime.
            News::Step(_) | News::Ask(..) | News::Answer(_) if !matches!(self.phase, Phase::Thinking | Phase::Working) => return false,
            News::Step(t) => {
                self.finish();
                self.steps.push(Step { text: t, done: false });
                let extra = self.steps.len().saturating_sub(STEPS);
                self.steps.drain(..extra);
                self.phase = Phase::Working;
            }
            News::Ask(what, word) => {
                self.finish();
                self.phase = Phase::Asking(Ask { what, word, sure: false });
            }
            News::Answer(t) => {
                self.finish();
                self.phase = Phase::Done(t);
            }
        }
        true
    }
    /// A request, spoken or typed. It takes the place of the one before.
    pub fn request(&mut self, text: String) {
        (self.said, self.phase) = (text, Phase::Thinking);
        self.steps.clear();
    }
    /// A click on yes or no. `None` when that did not decide it: nothing was asked, or the word is still to come.
    pub fn decide(&mut self, yes: bool) -> Option<bool> {
        let Phase::Asking(a) = &mut self.phase else { return None };
        if yes && a.word.is_some() && !a.sure {
            a.sure = true;
            return None;
        }
        self.phase = Phase::Thinking;
        Some(yes)
    }
    /// The same in words, spoken or typed. Whatever is not clearly a yes is a no.
    pub fn reply(&mut self, text: &str) -> Option<bool> {
        let Phase::Asking(a) = &self.phase else { return None };
        let said: String = text.to_lowercase().chars().filter(|c| c.is_alphanumeric() || *c == ' ').collect();
        let said = said.split_whitespace().collect::<Vec<_>>().join(" ");
        const YES: [&str; 10] = ["yes", "yeah", "yep", "yes please", "sure", "ok", "okay", "go ahead", "do it", "allow"];
        self.decide(match a.word.filter(|_| a.sure) {
            Some(w) => said == w,
            None => YES.contains(&said.as_str()),
        })
    }
    fn finish(&mut self) {
        self.steps.iter_mut().for_each(|s| s.done = true);
    }
    /// The step it is at.
    pub fn now(&self) -> Option<&str> {
        self.steps.last().map(|s| s.text.as_str())
    }
}

/// The end of a long text, because the newest words matter most.
pub fn tail(s: &str, most: usize) -> String {
    let n = s.chars().count();
    if n <= most {
        return s.into();
    }
    let end: String = s.chars().skip(n - most).collect();
    format!("… {}", end.split_once(' ').map_or(end.as_str(), |(_, rest)| rest))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn from_the_first_word_to_the_answer() {
        let mut t = Talk::default();
        assert!(t.hears() && !t.busy());
        t.hear(News::Words("Open".into()));
        assert_eq!((t.said.as_str(), &t.phase), ("Open", &Phase::Listening));
        t.hear(News::Said("Open YouTube".into()));
        assert!(t.busy() && t.phase == Phase::Thinking);
        t.hear(News::Step("a".into()));
        t.hear(News::Step("b".into()));
        assert_eq!((t.now(), t.steps[0].done, t.steps[1].done), (Some("b"), true, false));
        t.hear(News::Answer("ok".into()));
        assert!(t.steps.iter().all(|s| s.done) && !t.busy());
    }
    #[test]
    fn muted_it_hears_nothing_but_goes_on_working() {
        let mut t = Talk { muted: true, ..Default::default() };
        assert!(!t.hear(News::Words("secret".into())) && !t.hear(News::Said("secret".into())));
        assert_eq!((t.said.as_str(), &t.phase), ("", &Phase::Listening));
        t.request("typed".into());
        assert!(t.hear(News::Step("a".into())));
    }
    fn asked(word: Option<&'static str>) -> Talk {
        let mut t = Talk::default();
        t.request("Do it".into());
        t.hear(News::Ask("Do it?".into(), word));
        t
    }
    #[test]
    fn nothing_goes_on_until_it_is_allowed() {
        assert_eq!(Talk::default().decide(true), None);
        let mut t = asked(None);
        assert!(!t.hear(News::Step("sneaky".into())) && !t.hear(News::Answer("done".into())));
        assert_eq!(t.decide(false), Some(false));
        assert_eq!((asked(None).decide(true), asked(None).reply("Yes, please!"), asked(None).reply("what?")), (Some(true), Some(true), Some(false)));
    }
    #[test]
    fn some_things_need_the_word_too() {
        let mut t = asked(Some("delete"));
        assert_eq!(t.reply("yeah"), None);
        assert!(matches!(&t.phase, Phase::Asking(a) if a.sure));
        assert_eq!(t.reply("Delete."), Some(true));
        // A second yes, the word too early, or the wrong one.
        let mut t = asked(Some("delete"));
        t.decide(true);
        assert_eq!(t.reply("yes"), Some(false));
        assert_eq!(asked(Some("delete")).reply("delete"), Some(false));
        let mut t = asked(Some("delete"));
        t.decide(true);
        assert_eq!(t.reply("don't delete"), Some(false));
    }
    #[test]
    fn a_new_request_starts_over() {
        let mut t = Talk::default();
        t.request("Once".into());
        for i in 0..20 {
            t.hear(News::Step(i.to_string()));
        }
        assert_eq!((t.steps.len(), t.now()), (STEPS, Some("19")));
        t.request("Again".into());
        assert!(t.steps.is_empty() && t.phase == Phase::Thinking);
    }
    #[test]
    fn long_requests_show_their_end() {
        assert_eq!(tail("short", 10), "short");
        assert_eq!(tail("open the window please", 12), "… please");
        assert_eq!(tail("ąęćżźłóśńąęćżź", 5), "… ąęćżź");
    }
}
