//! Talking to the assistant: dictated or typed. A live call comes next.
use crate::app::{App, Tick};
use crate::brain::{Brain, Event};
use crate::hear::{Dictate, Ears, Take};
use crate::state::*;
use crate::views::topic;
use drift_core::config::Island;
use drift_core::deeds::Media;
use drift_core::i18n::tr;
use drift_core::store::OwnEvent;
use drift_core::talk::{News, Phase, Talk};

/// How long an answer stays on the bar.
const REST: u64 = 12_000;
/// Nobody answered: then it is a no.
const PATIENCE: u64 = 60_000;
/// How long it remembers what was said, and stays in memory.
const REMEMBERS: u64 = 5 * 60_000;

impl App {
    /// The talk button was pressed. There is no live call yet, so it is about typing.
    pub fn talk(&mut self) {
        if matches!(&self.st.talk, Some(t) if !t.busy()) {
            self.st.talk = None;
        }
        self.cancel(Tick::Talk);
        let monitor = self.here();
        let from = self.screen(monitor).and_then(|s| s.island(Island::Talk));
        self.open(What::Talk, Some(monitor), from);
        self.dirty |= topic::ALL;
    }
    /// The key for it was pressed: begin, or stop what is going on.
    pub fn talk_toggle(&mut self) {
        match &self.st.talk {
            Some(t) if t.busy() && !matches!(t.phase, Phase::Asking(_)) => self.talk_end(),
            _ => self.dictate(),
        }
    }
    /// The microphone was pressed: begin, or be done.
    pub fn dictate(&mut self) {
        match (self.st.dictate, &self.st.ears) {
            (Dictate::On, _) => {
                if let Some(t) = &self.take {
                    t.finish();
                }
            }
            (Dictate::Writing, _) => {}
            (_, Ears::Ready) => {
                // A question waits while somebody answers it.
                self.cancel(Tick::Talk);
                if self.st.talk.as_ref().is_some_and(|t| !t.busy()) {
                    self.st.talk = None;
                }
                let names = self.st.tasks.iter().map(|t| self.st.app_name(&t.id)).collect();
                self.take = Some(Take::new(&self.link, names));
                self.st.dictate = Dictate::On;
            }
            _ => {
                self.st.wants_ears = true;
                if self.panel() != Some(&What::Talk) {
                    self.talk();
                }
            }
        }
        self.dirty |= topic::ALL;
    }
    pub fn recorded(&mut self, id: u32) {
        if self.take.as_ref().is_some_and(|t| t.id == id) {
            self.st.dictate = Dictate::Writing;
            self.dirty |= topic::PILL;
        }
    }
    pub fn heard(&mut self, id: u32, text: Result<Option<String>, String>) {
        if self.take.as_ref().is_none_or(|t| t.id != id) {
            return;
        }
        (self.take, self.st.dictate) = (None, Dictate::Off);
        let trouble = match text {
            Ok(Some(t)) => return self.talk_request(t),
            Ok(None) => tr("I did not hear anything. Try again.").to_string(),
            Err(e) => e,
        };
        // A question is still there and can be asked again.
        if !self.st.talk.as_ref().is_some_and(Talk::busy) {
            self.st.talk = Some(Talk { phase: Phase::Done(trouble), ..Default::default() });
        }
        self.talk_changed();
        self.talk_asks();
    }
    pub fn ears(&mut self, e: Ears) {
        if e == Ears::Ready {
            self.st.wants_ears = false;
            self.say(tr("Dictate is ready"), tr("Press the microphone on the bar, or Win+J"));
        }
        self.st.ears = e;
        self.dirty |= topic::PILL;
    }
    /// Something was typed or dictated: a request, or the answer to a question.
    pub fn talk_request(&mut self, text: String) {
        if let Some(t) = self.st.talk.as_mut().filter(|t| matches!(t.phase, Phase::Asking(_))) {
            let decided = t.reply(&text);
            return self.talk_decided(decided);
        }
        // Whoever changes their mind does not want the first thing done as well.
        if self.st.talk.as_ref().is_some_and(Talk::busy) {
            self.brain = None;
        }
        drift_platform::pointer::color(self.st.pal.accent);
        let user = Some(self.st.cfg.general.name.clone()).filter(|n| !n.trim().is_empty()).unwrap_or_else(|| self.st.user.clone());
        let link = &self.link;
        self.brain.get_or_insert_with(|| Brain::new(link, user)).ask(&text, &self.st.cfg.setups);
        self.st.talk.get_or_insert_with(Talk::default).request(text);
        self.cancel(Tick::Brain);
        self.talk_changed();
    }
    pub fn talk_mute(&mut self) {
        if let Some(t) = &mut self.st.talk {
            t.muted ^= true;
            self.talk_changed();
        }
    }
    pub fn talk_answer(&mut self, yes: bool) {
        let decided = self.st.talk.as_mut().and_then(|t| t.decide(yes));
        self.talk_decided(decided);
    }
    fn talk_decided(&mut self, decided: Option<bool>) {
        if let (Some(yes), Some(b)) = (decided, &self.brain) {
            b.answer(yes);
        }
        self.talk_changed();
    }
    pub fn talk_end(&mut self) {
        self.brain = None;
        self.st.talk = None;
        (self.take, self.st.dictate) = (None, Dictate::Off);
        self.cancel(Tick::Talk);
        self.cancel(Tick::Brain);
        if self.panel() == Some(&What::Talk) {
            self.close(true);
        }
        self.dirty |= topic::ALL;
    }
    pub fn brain_says(&mut self, id: u32, e: Event) {
        if self.brain.as_ref().is_none_or(|b| b.id != id) {
            return;
        }
        let news = match e {
            Event::News(n) => n,
            Event::Model(m) => {
                self.st.model = Some(m);
                self.dirty |= topic::PILL;
                return;
            }
            Event::Remind(what, at) => {
                self.st.own.push(OwnEvent { title: what, start: at });
                return self.events_changed();
            }
            Event::Brightness(l, back) => {
                let mut told = Err("This screen does not let programs change its brightness".to_string());
                for s in &mut self.st.screens {
                    s.level = l.from(s.level);
                    let _ = self.to.light.send(drift_platform::power::Cmd::Set(s.monitor, s.level));
                    told = Ok(format!("The brightness is {:.0}% now", s.level * 100.0));
                }
                self.dirty |= topic::SOUND;
                let _ = back.send(told);
                return;
            }
            Event::Media(m, back) => {
                let _ = back.send(self.media(m));
                return;
            }
            Event::Missed(hours, back) => {
                let denied = if self.st.notes_denied || self.to.notes.is_none() {
                    "Drift may not read notifications, so it only knows a few. The user can change that in the settings under Notifications.\n"
                } else {
                    ""
                };
                let _ = back.send(format!("{denied}{}", self.st.missed.tell(drift_platform::util::local_now(), hours)));
                return;
            }
            Event::Away(away) => return self.mark_away(away),
            Event::Bluetooth(on) => {
                self.st.net.bluetooth = Some(on);
                let _ = self.to.net.send(drift_platform::net::Cmd::BluetoothPower(on));
                self.dirty |= topic::NET;
                return;
            }
            Event::Look(back) => {
                let open = self.st.tasks.iter().filter(|t| !t.windows.is_empty()).map(|t| (t.id.clone(), self.st.app_name(&t.id), t.windows.clone())).collect();
                let _ = back.send(crate::brain::Desk { open, setups: self.st.cfg.setups.clone() });
                return;
            }
            Event::SaveSetup(name, items) => {
                self.set(|c| match drift_core::config::find_setup(&c.setups, &name) {
                    Some(i) => c.setups[i].items = items,
                    None => c.setups.push(drift_core::config::Setup { items, ..drift_core::config::Setup::new(&name) }),
                });
                return self.setup_fields();
            }
            Event::Timer(t) => {
                match t {
                    Some((secs, focus)) => self.timer(secs, focus),
                    None => {
                        self.st.timer = None;
                        self.cancel(Tick::Second);
                        self.dirty |= topic::TIMER;
                    }
                }
                return;
            }
            Event::Failed(why) => {
                self.brain = None;
                // While it was only waiting for something to do, nobody has to know.
                let Some(t) = self.st.talk.as_mut().filter(|t| t.busy()) else { return };
                t.phase = Phase::Working;
                News::Answer(why)
            }
        };
        if self.st.talk.as_mut().is_some_and(|t| t.hear(news)) {
            self.talk_changed();
            self.talk_asks();
        }
    }
    fn media(&mut self, m: Media) -> Result<String, String> {
        use drift_platform::media::Cmd;
        let Some(t) = &self.st.track else { return Err("Nothing is playing. Something has to be opened first.".into()) };
        let (can_next, can_prev, can_seek) = (t.can_next, t.can_prev, t.can_seek);
        let what = [t.title.as_str(), t.artist.as_str()].iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(" by ");
        let (playing, now, long) = (t.playing, t.now(), t.duration);
        let time = |s: f64| drift_core::date::countdown(s as i64);
        let ok = |t: &str| Ok(t.to_string());
        match m {
            Media::Look => ok(&format!("{} {what}, at {} of {}", if playing { "Playing:" } else { "Paused:" }, time(now), time(long))),
            Media::Play if playing => ok("It is playing already"),
            Media::Pause if !playing => ok("It is paused already"),
            Media::Toggle | Media::Play | Media::Pause => {
                self.show_if_minimized();
                self.player(Cmd::Toggle);
                if let Some(t) = &mut self.st.track {
                    (t.position, t.at, t.playing) = (now, std::time::Instant::now(), !playing);
                }
                self.dirty |= topic::MEDIA;
                ok("Done")
            }
            Media::Next if can_next => {
                self.player(Cmd::Next);
                ok("Done")
            }
            Media::Previous if can_prev => {
                self.player(Cmd::Prev);
                ok("Done")
            }
            Media::Next | Media::Previous => Err("This player has no such button".into()),
            Media::To(_) | Media::By(_) if !can_seek => Err("This player does not let others move it".into()),
            Media::To(s) => {
                self.seek(s);
                ok(&format!("It is at {} now", time(s.min(long))))
            }
            Media::By(s) => {
                self.seek(now + s);
                ok(&format!("It is at {} now", time((now + s).clamp(0.0, long))))
            }
        }
    }
    fn talk_changed(&mut self) {
        self.dirty |= topic::PILL;
        self.cancel(Tick::Talk);
        match self.st.talk.as_ref().map(|t| &t.phase) {
            Some(Phase::Asking(_)) => self.after(Tick::Talk, PATIENCE),
            Some(Phase::Done(_)) => {
                self.after(Tick::Talk, REST);
                self.later(Tick::Brain, REMEMBERS);
            }
            _ => {}
        }
    }
    /// The time is up for a question or an answer.
    pub fn talk_on(&mut self) {
        match self.st.talk.as_ref().map(|t| &t.phase) {
            Some(Phase::Asking(_)) => self.talk_answer(false),
            // Somebody may still be reading.
            Some(Phase::Done(_)) if self.panel() == Some(&What::Talk) && !self.soft => self.after(Tick::Talk, REST),
            Some(Phase::Done(_)) => {
                // It came up by itself, so it goes by itself.
                if self.panel() == Some(&What::Talk) {
                    self.close(false);
                }
                self.st.talk = None;
                self.dirty |= topic::ALL;
            }
            _ => {}
        }
    }
    /// The button has no room for a question or a whole answer, so the panel comes up. It leaves the keyboard where it is.
    fn talk_asks(&mut self) {
        if !self.st.talk.as_ref().is_some_and(|t| matches!(t.phase, Phase::Asking(_) | Phase::Done(_))) || self.shown.panel.is_some() {
            return;
        }
        let monitor = self.here();
        if let Some(from) = self.screen(monitor).and_then(|s| s.island(Island::Talk)) {
            self.open_soft(What::Talk, monitor, from);
        }
    }
}

/// Which model answers, for the little sign on the bar.
pub fn model(st: &State) -> String {
    match &st.model {
        Some(m) => format!("{} Claude {m}", tr("Talking to")),
        None => format!("{} Claude", tr("Talking to")),
    }
}
