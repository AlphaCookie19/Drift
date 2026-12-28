//! Talks to a real Codex, which talks to a stand-in for OpenAI at `DRIFT_PROVIDER`.
//! `DRIFT_CODEX=…/codex DRIFT_PROVIDER=http://127.0.0.1:8765/v1 cargo test -p drift-core --test codex -- --ignored --nocapture`
#![allow(clippy::zombie_processes)] // It ends before a failed test is reported.
use drift_core::brain::Hands;
use drift_core::codex::{Codex, ARGUMENTS};
use drift_core::deeds::Deed;
use std::io::BufReader;
use std::process::{Command, Stdio};

#[derive(Default)]
struct Pretend(Vec<String>);
impl Hands for Pretend {
    fn act(&mut self, d: Deed) -> Result<String, String> {
        self.0.push(d.step());
        Ok("Done".into())
    }
    fn model(&mut self, _: String) {}
    fn answer(&mut self, _: Result<String, String>) {}
}
#[test]
#[ignore = "needs Codex and a stand-in for OpenAI"]
fn it_uses_our_tools() {
    let at = std::env::var("DRIFT_PROVIDER").unwrap();
    let home = std::env::temp_dir().join("drift-codex");
    std::fs::create_dir_all(&home).unwrap();
    let provider = format!("model_providers.standin={{name=\"standin\",base_url=\"{at}\",wire_api=\"responses\"}}");
    let mut p = Command::new(std::env::var("DRIFT_CODEX").unwrap()).args(ARGUMENTS).args(["-c", &provider]).env("CODEX_HOME", &home).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let mut c = Codex::new(BufReader::new(p.stdout.take().unwrap()), p.stdin.take().unwrap()).unwrap();
    c.begin("You are Drift.", &home.to_string_lossy(), Some("standin")).unwrap();
    // Without a login it says no, and goes on.
    println!("{:?}", c.look());
    let mut h = Pretend::default();
    let said = c.ask("Open Spotify", &mut h);
    println!("{} {said:?} {:?}", c.model, h.0);
    let _ = p.kill();
    let _ = p.wait();
    assert_eq!((h.0, said), (vec!["Opening Spotify".to_string()], Ok("Spotify is open.".into())));
}
