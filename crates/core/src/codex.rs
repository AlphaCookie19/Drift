//! ChatGPT with the login of the user, through the Codex of OpenAI: a program of its own that is spoken to line by line.
//! It gets the tools of Drift and none of its own, or it is not used at all.
use crate::brain::Hands;
use crate::deeds::{tools, Deed};
use serde_json::{json, Value};
use std::io::{BufRead, Write};

/// What to start it with. The login stays in a file in its own folder, so that nothing the user set up elsewhere comes along.
pub const ARGUMENTS: [&str; 3] = ["app-server", "-c", "cli_auth_credentials_store=\"file\""];

#[derive(Clone, Debug, PartialEq)]
pub enum Wrong {
    SignIn,
    Limit,
    Old,
    Other(String),
}
type Done<T> = Result<T, Wrong>;

pub struct Codex<R, W> {
    from: R,
    to: W,
    asked: i64,
    thread: String,
    pub model: String,
    /// The newest limits it told of.
    pub limits: Option<Value>,
}
impl<R: BufRead, W: Write> Codex<R, W> {
    pub fn new(from: R, to: W) -> Done<Self> {
        let mut c = Codex { from, to, asked: 0, thread: String::new(), model: String::new(), limits: None };
        c.ask_for("initialize", json!({"clientInfo": {"name": "drift", "title": "Drift", "version": env!("CARGO_PKG_VERSION")}, "capabilities": {"experimentalApi": true}}))?;
        c.write(json!({"method": "initialized"}))?;
        Ok(c)
    }
    fn write(&mut self, m: Value) -> Done<()> {
        writeln!(self.to, "{m}").and_then(|_| self.to.flush()).map_err(|_| gone())
    }
    fn next(&mut self) -> Done<Value> {
        loop {
            let mut line = vec![];
            if self.from.read_until(b'\n', &mut line).unwrap_or(0) == 0 {
                return Err(gone());
            }
            if let Ok(v) = serde_json::from_slice::<Value>(&line) {
                let l = &v["params"]["rateLimits"];
                // Between two real ones it also says nothing at all.
                if v["method"] == "account/rateLimits/updated" && (l["primary"].is_object() || l["secondary"].is_object()) {
                    // It leaves out what has not changed.
                    let kept = self.limits.get_or_insert_with(|| json!({}));
                    for k in ["primary", "secondary"].into_iter().filter(|k| l[*k].is_object()) {
                        kept[k] = l[k].clone();
                    }
                }
                return Ok(v);
            }
        }
    }
    /// Ask something and wait for the answer to that.
    fn ask_for(&mut self, method: &str, params: Value) -> Done<Value> {
        self.asked += 1;
        let id = self.asked;
        self.write(json!({"method": method, "id": id, "params": params}))?;
        loop {
            let m = self.next()?;
            if m["method"].is_null() && m["id"] == id {
                return match m["error"]["message"].as_str() {
                    Some(e) => Err(wrong(e, &Value::Null)),
                    None => Ok(m["result"].clone()),
                };
            }
            self.refuse(&m)?;
        }
    }
    /// Whatever else it wants to do itself, it may not.
    fn refuse(&mut self, m: &Value) -> Done<()> {
        if m["id"].is_null() || m["method"].is_null() {
            return Ok(());
        }
        let answer = match m["method"].as_str().unwrap_or_default() {
            "item/commandExecution/requestApproval" | "item/fileChange/requestApproval" => json!({"id": m["id"], "result": {"decision": "decline"}}),
            _ => json!({"id": m["id"], "error": {"code": -32601, "message": "Only the tools of Drift can be used here"}}),
        };
        self.write(answer)
    }
    /// Let the user sign in, on a page that `open` shows.
    pub fn sign_in(&mut self, open: impl Fn(&str)) -> Done<()> {
        let r = self.ask_for("account/login/start", json!({"type": "chatgpt"}))?;
        open(r["authUrl"].as_str().filter(|u| u.starts_with("https://")).ok_or(Wrong::Old)?);
        loop {
            let m = self.next()?;
            if m["method"] == "account/login/completed" {
                let p = &m["params"];
                return if p["success"] == true { Ok(()) } else { Err(Wrong::Other(p["error"].as_str().unwrap_or_default().into())) };
            }
            self.refuse(&m)?;
        }
    }
    /// Ask how much of the plan is left.
    pub fn look(&mut self) -> Done<()> {
        let l = self.ask_for("account/rateLimits/read", json!({}))?["rateLimits"].take();
        self.limits = l.is_object().then_some(l);
        Ok(())
    }
    /// Begin a conversation.
    pub fn begin(&mut self, rules: &str, folder: &str, provider: Option<&str>) -> Done<()> {
        if provider.is_none() && self.ask_for("account/read", json!({}))?["account"].is_null() {
            return Err(Wrong::SignIn);
        }
        let tools: Vec<Value> =
            tools().as_array().into_iter().flatten().map(|t| json!({"type": "function", "name": t["name"], "description": t["description"], "inputSchema": t["inputSchema"]})).collect();
        let mut p = json!({"cwd": folder, "sandbox": "read-only", "approvalPolicy": "untrusted", "ephemeral": true, "environments": [], "isolatedDynamicTools": true, "baseInstructions": rules, "developerInstructions": "", "dynamicTools": tools});
        if let Some(n) = provider {
            p["modelProvider"] = n.into();
        }
        let r = self.ask_for("thread/start", p)?;
        // One that does not know this would bring its own tools, which can run anything.
        if r["isolatedDynamicTools"] != true {
            return Err(Wrong::Old);
        }
        self.thread = r["thread"]["id"].as_str().unwrap_or_default().into();
        self.model = r["model"].as_str().unwrap_or_default().into();
        Ok(())
    }
    pub fn ask(&mut self, text: &str, hands: &mut dyn Hands) -> Done<String> {
        let turn = json!({"threadId": self.thread, "effort": "low", "input": [{"type": "text", "text": text}]});
        self.asked += 1;
        self.write(json!({"method": "turn/start", "id": self.asked, "params": turn}))?;
        let mut said = String::new();
        loop {
            let m = self.next()?;
            let p = &m["params"];
            match m["method"].as_str() {
                None if m["id"] == self.asked => {
                    if let Some(e) = m["error"]["message"].as_str() {
                        return Err(wrong(e, &Value::Null));
                    }
                }
                Some("item/tool/call") => {
                    let done = Deed::read(p["tool"].as_str().unwrap_or_default(), &p["arguments"]).and_then(|d| hands.act(d));
                    let ok = done.is_ok();
                    let (Ok(t) | Err(t)) = done;
                    self.write(json!({"id": m["id"], "result": {"success": ok, "contentItems": [{"type": "inputText", "text": if t.is_empty() { "Done".into() } else { t }}]}}))?;
                }
                Some("item/completed") if p["item"]["type"] == "agentMessage" => said = p["item"]["text"].as_str().unwrap_or_default().replace(['*', '`', '#'], "").trim().into(),
                Some("turn/completed") => {
                    let t = &p["turn"];
                    return if t["status"] == "completed" { Ok(said) } else { Err(wrong(t["error"]["message"].as_str().unwrap_or_default(), &t["error"]["codexErrorInfo"])) };
                }
                _ => self.refuse(&m)?,
            }
        }
    }
}
fn gone() -> Wrong {
    Wrong::Other(String::new())
}
fn wrong(text: &str, info: &Value) -> Wrong {
    let t = text.to_lowercase();
    match info.as_str() {
        Some("usageLimitExceeded" | "rateLimitExceeded" | "sessionBudgetExceeded") => Wrong::Limit,
        Some("unauthorized") => Wrong::SignIn,
        _ if t.contains("usage limit") => Wrong::Limit,
        _ if t.contains("not logged in") || t.contains("unauthorized") => Wrong::SignIn,
        _ if t.contains("experimentalapi") || t.contains("unknown variant") => Wrong::Old,
        _ => Wrong::Other(text.into()),
    }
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
        fn answer(&mut self, _: Result<String, String>) {}
    }
    fn from(lines: &[Value]) -> std::io::Cursor<Vec<u8>> {
        std::io::Cursor::new(lines.iter().map(|l| format!("{l}\n")).collect::<String>().into_bytes())
    }
    fn hello() -> Value {
        json!({"id": 1, "result": {}})
    }
    #[test]
    fn a_whole_conversation() {
        let lines = [
            hello(),
            json!({"method": "configWarning", "params": {}}),
            json!({"id": 2, "result": {"account": {"type": "chatgpt"}}}),
            json!({"id": 3, "result": {"isolatedDynamicTools": true, "thread": {"id": "t"}, "model": "gpt-6"}}),
            json!({"id": 4, "result": {"turn": {}}}),
            json!({"method": "item/commandExecution/requestApproval", "id": 0, "params": {"command": "del"}}),
            json!({"method": "item/tool/call", "id": 1, "params": {"tool": "open_app", "arguments": {"name": "Spotify"}}}),
            json!({"method": "item/tool/call", "id": 2, "params": {"tool": "format_disk", "arguments": {}}}),
            json!({"method": "account/rateLimits/updated", "params": {"rateLimits": {"primary": {"usedPercent": 7}}}}),
            json!({"method": "account/rateLimits/updated", "params": {"rateLimits": {"primary": null}}}),
            json!({"method": "item/completed", "params": {"item": {"type": "agentMessage", "text": "**Spotify** is open."}}}),
            json!({"method": "turn/completed", "params": {"turn": {"status": "completed"}}}),
        ];
        let (mut out, mut hands) = (vec![], Pretend::default());
        let mut c = Codex::new(from(&lines), &mut out).unwrap();
        c.begin("rules", "C:\\x", None).unwrap();
        assert_eq!((c.ask("open Spotify", &mut hands), c.model.as_str()), (Ok("Spotify is open.".into()), "gpt-6"));
        assert_eq!(c.limits.take().unwrap()["primary"]["usedPercent"], 7);
        drop(c);
        assert_eq!(hands.0, ["Opening Spotify"]);
        let out: Vec<Value> = String::from_utf8(out).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        let said = |id: i64| out.iter().find(|m| m["id"] == id && m["method"].is_null()).unwrap();
        assert_eq!((&said(0)["result"]["decision"], &said(1)["result"]["success"], &said(2)["result"]["success"]), (&json!("decline"), &json!(true), &json!(false)));
    }
    #[test]
    fn one_with_tools_of_its_own_is_not_used() {
        let account = json!({"id": 2, "result": {"account": {"type": "chatgpt"}}});
        let mut c = Codex::new(from(&[hello(), account, json!({"id": 3, "result": {"thread": {"id": "t"}}})]), vec![]).unwrap();
        assert_eq!(c.begin("", "", None), Err(Wrong::Old));
        let mut c = Codex::new(from(&[hello(), json!({"id": 2, "result": {"account": null}})]), vec![]).unwrap();
        assert_eq!(c.begin("", "", None), Err(Wrong::SignIn));
    }
    #[test]
    fn signing_in() {
        let lines = [hello(), json!({"id": 2, "result": {"authUrl": "https://auth.openai.com/x"}}), json!({"method": "account/login/completed", "params": {"success": true}})];
        let shown = std::cell::RefCell::new(String::new());
        let mut c = Codex::new(from(&lines), vec![]).unwrap();
        assert_eq!(c.sign_in(|u| *shown.borrow_mut() = u.into()), Ok(()));
        assert_eq!(*shown.borrow(), "https://auth.openai.com/x");
        assert_eq!(wrong("You've hit your usage limit.", &Value::Null), Wrong::Limit);
    }
}
