//! Other models than Claude: Google, DeepSeek, and one on this computer with Ollama. They get the same tools, and nothing
//! they want happens without the same questions. Nothing in here connects; whoever does hands over the answers.
use crate::brain::Hands;
use crate::config::Brains;
use crate::deeds::{tools, Deed};
use serde_json::{json, Value};

/// A task that needs more steps than that goes round in circles.
const STEPS: usize = 40;
/// How much of the conversation is sent along, in letters.
const LONG: usize = 160_000;
const LONG_LOCAL: usize = 34_000;
/// What a local model has to keep in mind: the rules, the tools and the conversation. Ollama takes far less by itself, and
/// then forgets its tools.
const ROOM: u32 = 24_576;
/// Where Ollama listens.
pub const LOCAL: &str = "http://127.0.0.1:11434";

/// The address, and the model unless the user chose one.
pub fn service(b: Brains) -> (&'static str, &'static str) {
    match b {
        Brains::Google => ("https://generativelanguage.googleapis.com/v1beta/openai/chat/completions", "gemini-3.8-flash"),
        Brains::DeepSeek => ("https://api.deepseek.com/chat/completions", "deepseek-flash"),
        Brains::Ollama => ("http://127.0.0.1:11434/api/chat", ""),
        Brains::Claude | Brains::ChatGpt => ("", ""),
    }
}

pub struct Agent {
    who: Brains,
    model: String,
    said: Vec<Value>,
}
impl Agent {
    pub fn new(who: Brains, model: &str, rules: &str) -> Agent {
        Agent { who, model: model.into(), said: vec![json!({"role": "system", "content": rules})] }
    }
    /// What the service gets next.
    fn body(&self) -> String {
        let tools: Vec<Value> =
            tools().as_array().into_iter().flatten().map(|t| json!({"type": "function", "function": {"name": t["name"], "description": t["description"], "parameters": t["inputSchema"]}})).collect();
        let mut b = json!({"model": self.model, "messages": self.said, "tools": tools, "stream": false});
        match self.who {
            // Quick answers matter more here than long thoughts.
            Brains::Google => b["reasoning_effort"] = "low".into(),
            Brains::DeepSeek => b["thinking"] = json!({"type": "disabled"}),
            Brains::Ollama => {
                b["think"] = false.into();
                b["keep_alive"] = "15m".into();
                b["options"] = json!({"num_ctx": ROOM, "num_predict": 2048, "temperature": 0.2});
            }
            Brains::Claude | Brains::ChatGpt => {}
        }
        b.to_string()
    }
    /// Work on that until there is an answer. `post` sends a body and brings back what the service says to it.
    pub fn ask(&mut self, text: &str, mut post: impl FnMut(&str) -> Result<String, String>, hands: &mut dyn Hands, alive: impl Fn() -> bool) {
        self.said.push(json!({"role": "user", "content": text}));
        let mut last = String::new();
        let mut same = 0;
        for _ in 0..STEPS {
            self.shorten();
            let answer = match post(&self.body()).and_then(|a| message(&a)) {
                Ok(m) => m,
                Err(e) => {
                    // The next request must not begin after one that was never answered.
                    self.said.push(json!({"role": "assistant", "content": "That did not work."}));
                    return hands.answer(Err(e));
                }
            };
            if !alive() {
                return;
            }
            // As it came: some of what is in it has to go back unchanged.
            self.said.push(answer.clone());
            let calls = answer["tool_calls"].as_array().cloned().unwrap_or_default();
            if calls.is_empty() {
                return hands.answer(Ok(plain(answer["content"].as_str().unwrap_or_default())));
            }
            for c in calls {
                let f = &c["function"];
                let name = f["name"].as_str().unwrap_or_default();
                // Written as text by some and as an object by others.
                let args = f["arguments"].as_str().map_or_else(|| Ok(f["arguments"].clone()), serde_json::from_str::<Value>);
                let this = format!("{name} {}", f["arguments"]);
                same = if this == last { same + 1 } else { 0 };
                last = this;
                let done = match args {
                    _ if same > 2 => Err("You have done exactly that three times. Do something else, or tell the user what went wrong.".into()),
                    Ok(a) => Deed::read(name, &a).and_then(|d| hands.act(d)),
                    Err(e) => Err(format!("The arguments cannot be read: {e}")),
                };
                if !alive() {
                    return;
                }
                let (Ok(t) | Err(t)) = &done;
                let t = if done.is_err() { format!("It did not work: {t}") } else { t.clone() };
                self.said.push(json!({"role": "tool", "tool_call_id": c["id"], "tool_name": name, "content": if t.is_empty() { "Done" } else { &t }}));
            }
            if same > 5 {
                break;
            }
        }
        self.said.push(json!({"role": "assistant", "content": "I stopped, because it took too many steps."}));
        hands.answer(Err("It took too many steps, so I stopped. Try it in smaller parts.".into()));
    }
    /// Old pages and lists go first, and then whole old requests.
    fn shorten(&mut self) {
        let most = if self.who == Brains::Ollama { LONG_LOCAL } else { LONG };
        let long = |v: &[Value]| v.iter().map(|m| m.to_string().len()).sum::<usize>();
        let results: Vec<usize> = (0..self.said.len()).filter(|i| self.said[*i]["role"] == "tool").collect();
        for i in results.iter().take(results.len().saturating_sub(2)) {
            if long(&self.said) <= most {
                return;
            }
            self.said[*i]["content"] = "(left out, because it is old)".into();
        }
        while long(&self.said) > most {
            // Everything up to the request after the oldest one.
            let Some(next) = (2..self.said.len()).find(|i| self.said[*i]["role"] == "user") else { return };
            self.said.drain(1..next);
        }
    }
}
/// The message in an answer, or what the service complains about.
fn message(answer: &str) -> Result<Value, String> {
    let v: Value = serde_json::from_str(answer).map_err(|_| "The answer cannot be read".to_string())?;
    let v = if v.is_array() { v[0].clone() } else { v };
    let e = &v["error"];
    if let Some(e) = e.as_str().or(e["message"].as_str()) {
        return Err(e.into());
    }
    let mut m = if v["message"].is_object() { v["message"].clone() } else { v["choices"][0]["message"].clone() };
    if !m.is_object() {
        return Err("The answer is empty".into());
    }
    m["role"] = "assistant".into();
    Ok(m)
}
/// It may be read aloud, and nobody wants to hear what it thought.
fn plain(t: &str) -> String {
    let t = t.rsplit("</think>").next().unwrap_or(t);
    t.replace(['*', '`', '#'], "").trim().to_string()
}
/// The model for whoever has a graphics card of 8 to 12 GB, and none yet.
pub const SUGGESTED: &str = "qwen3.5:9b";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Trouble {
    Key,
    Money,
    Limit,
    /// Ollama does not run.
    Absent,
    /// It does not have this model.
    NoModel,
    /// The model cannot use tools.
    NoTools,
    Other,
}
/// Why a request failed. `code` is 0 when nothing answered at all.
pub fn trouble(who: Brains, code: u32, text: &str) -> Trouble {
    let t = text.to_lowercase();
    let has = |w: &[&str]| w.iter().any(|w| t.contains(w));
    match code {
        0 if who == Brains::Ollama => Trouble::Absent,
        _ if who == Brains::Ollama && has(&["does not support tools"]) => Trouble::NoTools,
        404 if who == Brains::Ollama => Trouble::NoModel,
        401 | 403 => Trouble::Key,
        _ if has(&["api key not valid", "invalid api key", "api_key_invalid"]) => Trouble::Key,
        402 => Trouble::Money,
        _ if has(&["insufficient balance"]) => Trouble::Money,
        429 => Trouble::Limit,
        _ => Trouble::Other,
    }
}
/// What a service wrote when it refused.
pub fn complaint(answer: &str) -> String {
    message(answer).err().unwrap_or_default()
}
/// How far a download of Ollama is, from one line it writes: a part between 0 and 1, `None` for a line without one.
pub fn pulled(line: &str) -> Result<Option<f32>, String> {
    let v: Value = serde_json::from_str(line).unwrap_or_default();
    if let Some(e) = v["error"].as_str() {
        return Err(e.into());
    }
    Ok(v["total"].as_f64().filter(|t| *t > 1e8).map(|t| (v["completed"].as_f64().unwrap_or(0.0) / t) as f32))
}
/// “Switch to DeepSeek”: who shall do the work from now on. It is understood here, because whoever does it now may have run
/// out. Anything more in it, such as something to do or an app, is a request like any other.
pub fn swap(said: &str) -> Option<Brains> {
    let said = said.to_lowercase().replace(['\'', '’'], "").replace('-', " ").replace("chat gpt", "chatgpt").replace("deep seek", "deepseek").replace("open ai", "openai");
    const VERBS: [&str; 6] = ["switch", "swap", "change", "shift", "move", "use"];
    const REST: [&str; 38] = [
        "to",
        "the",
        "ai",
        "brain",
        "model",
        "mode",
        "over",
        "back",
        "please",
        "now",
        "for",
        "this",
        "work",
        "me",
        "my",
        "can",
        "could",
        "you",
        "lets",
        "let",
        "us",
        "i",
        "want",
        "just",
        "from",
        "assistant",
        "instead",
        "drift",
        "of",
        "with",
        "it",
        "on",
        "a",
        "that",
        "does",
        "who",
        "and",
        "ok",
    ];
    let (mut verb, mut to) = (false, None);
    for w in said.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()) {
        let who = match w {
            // What the ear makes of it.
            "claude" | "cloud" | "claud" => Some(Brains::Claude),
            "chatgpt" | "gpt" | "openai" => Some(Brains::ChatGpt),
            "gemini" => Some(Brains::Google),
            "deepseek" => Some(Brains::DeepSeek),
            "ollama" | "olama" | "offline" | "local" => Some(Brains::Ollama),
            _ => None,
        };
        match who {
            // From one to the other: the last one counts.
            Some(b) => to = Some(b),
            None if VERBS.contains(&w) => verb = true,
            None if REST.contains(&w) => {}
            None => return None,
        }
    }
    to.filter(|_| verb)
}
/// The models Ollama has, from its list.
pub fn local_models(answer: &str) -> Vec<String> {
    let v: Value = serde_json::from_str(answer).unwrap_or_default();
    v["models"].as_array().into_iter().flatten().filter_map(|m| Some(m["name"].as_str()?.to_string())).filter(|n| !n.contains("embed")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Default)]
    struct Pretend(Vec<String>);
    impl Hands for Pretend {
        fn act(&mut self, d: Deed) -> Result<String, String> {
            self.0.push(d.step());
            Ok(String::new())
        }
        fn model(&mut self, _: String) {}
        fn answer(&mut self, t: Result<String, String>) {
            self.0.push(format!("{t:?}"));
        }
    }
    fn talk(who: Brains, answers: &[Value]) -> (Vec<String>, Vec<Value>) {
        let (mut hands, mut sent, mut i) = (Pretend::default(), vec![], 0);
        let mut a = Agent::new(who, "m", "rules");
        let post = |b: &str| {
            sent.push(serde_json::from_str::<Value>(b).unwrap());
            i += 1;
            answers.get(i - 1).or(answers.last()).map(|a| a.to_string()).ok_or("nothing".into())
        };
        a.ask("open Spotify", post, &mut hands, || true);
        (hands.0, sent)
    }
    fn call(args: Value) -> Value {
        json!({"id": "c1", "type": "function", "function": {"name": "open_app", "arguments": args}, "extra_content": {"google": {"thought_signature": "s"}}})
    }
    #[test]
    fn it_works_until_there_is_an_answer() {
        let open = |a| json!({"choices": [{"message": {"content": null, "tool_calls": [call(a)]}}]});
        let done = json!({"choices": [{"message": {"content": "**Spotify** is open."}}]});
        let (did, sent) = talk(Brains::Google, &[open(json!("{\"name\": \"Spotify\"}")), done]);
        assert_eq!(did, ["Opening Spotify", "Ok(\"Spotify is open.\")"]);
        let m = &sent[1]["messages"];
        assert_eq!((&m[2]["tool_calls"][0]["extra_content"]["google"]["thought_signature"], &m[3]["tool_call_id"], &m[3]["content"]), (&json!("s"), &json!("c1"), &json!("Done")));
        assert!(sent[0]["tools"].as_array().unwrap().len() > 20 && sent[0]["reasoning_effort"] == "low");
    }
    #[test]
    fn a_local_one_answers_in_its_own_way() {
        let (did, sent) = talk(Brains::Ollama, &[json!({"message": {"content": "", "tool_calls": [call(json!({"name": "Spotify"}))]}}), json!({"message": {"content": "<think>hm</think> Done."}})]);
        assert_eq!(did, ["Opening Spotify", "Ok(\"Done.\")"]);
        assert_eq!((&sent[0]["think"], sent[0]["options"]["num_ctx"].as_u64()), (&json!(false), Some(ROOM as u64)));
    }
    #[test]
    fn it_does_not_go_round_in_circles() {
        let (did, sent) = talk(Brains::DeepSeek, &[json!({"choices": [{"message": {"tool_calls": [call(json!("{\"name\": \"Spotify\"}"))]}}]})]);
        assert_eq!(did.iter().filter(|d| *d == "Opening Spotify").count(), 3);
        assert!(did.last().unwrap().contains("too many steps") && sent.len() < 10);
    }
    #[test]
    fn what_goes_wrong_is_told() {
        let (did, _) = talk(Brains::DeepSeek, &[json!({"error": {"message": "Insufficient Balance"}})]);
        assert_eq!(did, ["Err(\"Insufficient Balance\")"]);
        assert_eq!(message("[{\"error\": {\"code\": 429, \"message\": \"quota\"}}]"), Err("quota".into()));
        assert!(message("<html>").is_err() && message("{}").is_err());
        assert_eq!(trouble(Brains::Ollama, 0, ""), Trouble::Absent);
        assert_eq!(trouble(Brains::Ollama, 400, "gemma does not support tools"), Trouble::NoTools);
        assert_eq!(trouble(Brains::Google, 400, "API key not valid. Please pass a valid API key."), Trouble::Key);
        assert_eq!((trouble(Brains::DeepSeek, 402, ""), trouble(Brains::Google, 429, "")), (Trouble::Money, Trouble::Limit));
        assert_eq!(pulled(r#"{"status": "pulling", "total": 200000000, "completed": 50000000}"#), Ok(Some(0.25)));
        assert_eq!((pulled(r#"{"status": "success"}"#), pulled(r#"{"error": "no"}"#)), (Ok(None), Err("no".into())));
        assert_eq!(local_models(r#"{"models": [{"name": "qwen3.5:9b"}, {"name": "nomic-embed-text"}]}"#), ["qwen3.5:9b"]);
    }
    #[test]
    fn who_does_the_work_can_be_changed_by_word() {
        for (said, to) in [
            ("Switch to DeepSeek.", Brains::DeepSeek),
            ("switch from Claude to deep seek", Brains::DeepSeek),
            ("Can you change the AI back to Cloud?", Brains::Claude),
            ("Use Chat GPT instead, please", Brains::ChatGpt),
            ("Let’s use Gemini for now", Brains::Google),
            ("Switch to offline mode", Brains::Ollama),
        ] {
            assert_eq!(swap(said), Some(to), "{said}");
        }
        for said in ["Switch to Edge", "Switch to the Claude window", "Open Claude", "Use Claude to open YouTube", "What is DeepSeek?", "Claude", "switch", "Go offline", "Change the volume", ""] {
            assert_eq!(swap(said), None, "{said}");
        }
    }
    #[test]
    fn long_conversations_are_shortened() {
        let mut a = Agent::new(Brains::Ollama, "m", "rules");
        for i in 0..12 {
            a.said.push(json!({"role": "user", "content": format!("request {i}")}));
            a.said.push(json!({"role": "assistant", "tool_calls": [call(json!({}))]}));
            a.said.push(json!({"role": "tool", "content": "x".repeat(15_000)}));
        }
        a.shorten();
        let text = json!(a.said).to_string();
        assert!(text.len() <= LONG_LOCAL + 100 && a.said[0]["content"] == "rules" && a.said[1]["role"] == "user" && text.contains("request 11"));
    }
}
