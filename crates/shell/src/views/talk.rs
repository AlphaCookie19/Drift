//! The conversation with the assistant: what it heard, what it does, and what it needs a yes for.
use crate::hear::{Dictate, Ears};
use crate::state::*;
use crate::ui::*;
use drift_compose::painter::Shared;
use drift_core::i18n::tr;
use drift_core::talk::Phase;
use drift_core::{rect, Rect};

const W: f32 = 460.0;
const PAD: f32 = 20.0;
const HEAD: f32 = 44.0;
const FOOT: f32 = 42.0;
const STEP: f32 = 30.0;
const GAP: f32 = 14.0;
/// Longer texts are cut rather than pushing the buttons off the screen.
const MOST: f32 = 150.0;

fn high(sh: &Shared, s: &str, size: f32, w: f32) -> f32 {
    sh.measure(s, size, 400, Some(w)).1.ceil().min(MOST)
}
/// What to say about the state it is in.
pub fn title(st: &State) -> &'static str {
    match &st.talk {
        None if st.call.is_some() => tr("On a call"),
        _ if st.dictate == Dictate::On => tr("Listening"),
        _ if st.dictate == Dictate::Writing => tr("Writing it down"),
        None => tr("Talk to Drift"),
        Some(t) => match t.phase {
            Phase::Listening if t.muted => tr("You are muted"),
            Phase::Listening => tr("Listening"),
            Phase::Thinking => tr("Thinking"),
            Phase::Working => tr("Working on it"),
            Phase::Asking(_) => tr("May I?"),
            Phase::Done(_) => tr("Done"),
        },
    }
}
fn said(st: &State) -> &str {
    let call = st.call.as_ref().map(|s| s.said.trim());
    call.or(st.talk.as_ref().map(|t| t.said.as_str())).filter(|s| !s.is_empty()).unwrap_or(tr("Press the microphone and say what you want, or type it below. For example: open YouTube."))
}

pub fn size(st: &State, sh: &Shared, ctx: Ctx) -> (f32, f32) {
    let (t, w) = (st.talk.as_ref(), W - 2.0 * PAD);
    let mut h = PAD + HEAD + 34.0 + high(sh, said(st), 15.0, w - 32.0) + GAP;
    if offers(st) {
        h += OFFER + GAP;
    }
    if let Some(t) = t {
        if !t.steps.is_empty() {
            h += t.steps.len() as f32 * STEP + GAP;
        }
        h += match &t.phase {
            Phase::Asking(q) => high(sh, &q.what, 14.0, w - 32.0) + 82.0 + GAP,
            Phase::Done(a) => high(sh, a, 14.0, w) + GAP,
            _ => 0.0,
        };
    }
    (W, (h + FOOT + PAD).min(ctx.h - 24.0))
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let t = st.talk.as_ref();
    let mut a = ui.p.area().inset(PAD, PAD);
    let mut foot = a.cut_bottom(FOOT);
    let mut head = a.cut_top(HEAD);
    ui.icon_button(rect(head.right() - 30.0, head.y - 2.0, 30.0, 30.0), g::CLOSE, tr("Close"), Act::Close);
    head.cut_right(36.0);
    ui.text(title(st), rect(head.x, head.y - 1.0, head.w, 22.0), 17.0, 600, c.text);
    ui.text(&crate::talk::model(st), rect(head.x, head.y + 20.0, head.w, 17.0), 12.0, 400, c.dim);

    let words = said(st);
    let h = high(ui.p.shared(), words, 15.0, a.w - 32.0);
    let card = a.cut_top(34.0 + h);
    a.cut_top(GAP);
    ui.card(card);
    ui.text(tr("You said"), rect(card.x + 16.0, card.y + 9.0, card.w - 32.0, 16.0), 12.0, 400, c.dim);
    ui.para(
        words,
        rect(card.x + 16.0, card.y + 26.0, card.w - 32.0, h),
        15.0,
        if t.is_some_and(|t| !t.said.is_empty()) || st.call.as_ref().is_some_and(|s| !s.said.trim().is_empty()) { c.text } else { c.dim },
    );

    if offers(st) {
        offer(ui, a.cut_top(OFFER));
        a.cut_top(GAP);
    }
    if let Some(t) = t {
        for s in &t.steps {
            let mut r = a.cut_top(STEP);
            let dot = r.cut_left(22.0).center(20.0, 20.0);
            if s.done {
                ui.p.icon(g::CHECK, dot, 13.0, c.good);
            } else {
                ui.p.circle(dot.cx(), dot.cy(), 4.0, c.accent);
            }
            r.cut_left(8.0);
            ui.text(&s.text, r, 14.0, 400, if s.done { c.dim } else { c.text });
        }
        if !t.steps.is_empty() {
            a.cut_top(GAP);
        }
        match &t.phase {
            Phase::Asking(q) => {
                let h = high(ui.p.shared(), &q.what, 14.0, a.w - 32.0);
                let card = a.cut_top(h + 82.0);
                ui.card(card);
                let mut q2 = card.inset(16.0, 12.0);
                ui.para(&q.what, q2.cut_top(h), 14.0, c.text);
                let (hint, yes) = match q.word.filter(|_| q.sure) {
                    Some(w) => (
                        if st.call.is_some() { tr("Sure? Press the button, or say “{}”") } else { tr("Sure? Press the button, or type “{}”") }.replace("{}", w),
                        tr(match w {
                            "delete" => "Delete",
                            "send" => "Send",
                            "post" => "Post",
                            "install" => "Install",
                            _ => "Move",
                        }),
                    ),
                    None => (if st.call.is_some() { tr("Press Allow, or say yes") } else { tr("Press Allow, or type yes") }.to_string(), tr("Allow")),
                };
                ui.text(&hint, q2.cut_top(20.0), 12.0, 400, c.warn);
                let mut row = q2.cut_bottom(34.0);
                ui.button(row.cut_right(100.0), None, yes, Kind::Primary, Act::TalkAnswer(true));
                row.cut_right(8.0);
                ui.button(row.cut_right(80.0), None, tr("No"), Kind::Normal, Act::TalkAnswer(false));
            }
            Phase::Done(s) => {
                let h = high(ui.p.shared(), s, 14.0, a.w);
                ui.para(s, a.cut_top(h), 14.0, c.text);
            }
            _ => {}
        }
    }

    let foot_h = foot.h;
    let asks = t.is_some_and(|t| matches!(t.phase, Phase::Asking(_)));
    if let Some(t) = t {
        let done = matches!(t.phase, Phase::Done(_));
        ui.button(foot.cut_right(86.0), None, if t.busy() { tr("Stop") } else { tr("End") }, if done { Kind::Normal } else { Kind::Primary }, Act::TalkEnd);
        foot.cut_right(8.0);
        if t.voice && !done {
            mute(ui, foot.cut_right(foot_h), t.muted);
        }
        foot.cut_right(8.0);
    }
    // Being asked, it can be answered aloud as well.
    if st.call.is_some() {
        mute(ui, foot.cut_right(foot_h), st.call.as_ref().is_some_and(|s| s.muted));
        foot.cut_right(8.0);
    } else if st.dictate != Dictate::Writing && t.is_none_or(|t| !t.busy() || asks) {
        dictate(ui, foot.cut_right(foot_h));
        foot.cut_right(8.0);
    }
    ui.field(foot, Field::Talk, if asks { tr("Type your answer") } else { tr("Type here and press Enter") }, None, 14.0);
}

/// The microphone to dictate with. It lights up while it listens.
pub fn dictate<'a>(ui: &'a mut Ui, r: Rect) -> &'a mut Spot {
    let (c, on) = (ui.c, ui.st.dictate == Dictate::On);
    ui.p.fill(r, r.h / 2.0, if on { c.bad } else { c.track });
    ui.p.icon(g::MIC, r, (r.h * 0.42).min(16.0), if on { c.on_accent } else { c.text });
    let (label, tip) = if on { (tr("Done talking"), tr("Press when you are done")) } else { (tr("Dictate"), tr("Dictate")) };
    let s = ui.spot(r, label, r.h / 2.0, Act::Dictate);
    (s.role, s.tip) = (Role::Toggle(on), Some(tip.into()));
    s
}

const OFFER: f32 = 86.0;
/// Dictating needs something that is not here yet.
fn offers(st: &State) -> bool {
    st.wants_ears && st.ears != Ears::Ready
}
fn offer(ui: &mut Ui, r: Rect) {
    let (c, st) = (ui.c, ui.st);
    ui.card(r);
    let mut a = r.inset(16.0, 12.0);
    let button = a.cut_right(110.0).center(100.0, 34.0);
    ui.text(tr("Dictating needs a voice model"), a.cut_top(20.0), 14.0, 600, c.text);
    match &st.ears {
        Ears::Fetching(v) => {
            ui.text(&super::bar::percent(*v), a.cut_top(20.0), 12.5, 400, c.dim);
            let b = rect(a.x, a.y + 6.0, a.w, 5.0);
            ui.p.fill(b, 2.5, c.track);
            ui.p.fill(rect(b.x, b.y, (b.w * v).max(5.0), b.h), 2.5, c.accent);
        }
        Ears::Failed(e) => {
            ui.para(e, a, 12.5, c.warn);
            ui.button(button, None, tr("Try again"), Kind::Normal, Act::GetEars);
        }
        _ => {
            ui.para(&tr("A download of {}, once. After that your voice stays on this computer.").replace("{}", &crate::hear::size()), a, 12.5, c.dim);
            ui.button(button, None, tr("Download"), Kind::Primary, Act::GetEars);
        }
    }
}

/// The microphone, crossed out while it is off.
pub fn mute(ui: &mut Ui, r: Rect, muted: bool) {
    let c = ui.c;
    ui.p.fill(r, r.h / 2.0, if muted { c.bad.alpha(0.24) } else { c.track });
    ui.p.icon(if muted { g::MIC_OFF } else { g::MIC }, r, (r.h * 0.42).min(16.0), if muted { c.bad } else { c.text });
    let s = ui.spot(r, if muted { tr("Unmute") } else { tr("Mute") }, r.h / 2.0, Act::TalkMute);
    // The words to say. Muted, it hears none.
    (s.role, s.tip) = (Role::Toggle(muted), Some(if muted { tr("Press to unmute") } else { tr("Go mute") }.into()));
}
