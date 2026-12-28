//! Talks to the Ollama of this computer, with hands that only write down what they were asked to do.
//! `DRIFT_MODEL=qwen3.5:9b cargo test -p drift-core --test local -- --ignored --nocapture`
use drift_core::agent::{service, Agent};
use drift_core::brain::{instructions, words, Hands};
use drift_core::config::Brains;
use drift_core::deeds::Deed;
use std::io::Write;
use std::process::{Command, Stdio};

#[derive(Default)]
struct Pretend(Vec<String>, Vec<String>);
impl Hands for Pretend {
    fn act(&mut self, d: Deed) -> Result<String, String> {
        println!("  {}", d.step());
        self.0.push(format!("{d:?}"));
        Ok(match d {
            Deed::Volume(..) => "The volume is 40% now".into(),
            Deed::List(_) => "setup.exe  3 MB  2024-01-02\nold.zip  9 MB  2023-05-01".into(),
            Deed::OpenSite(..) => "Window: YouTube - Brave\n1. field: Search\n2. link: Home\n".into(),
            _ => "Done".into(),
        })
    }
    fn model(&mut self, _: String) {}
    fn answer(&mut self, t: Result<String, String>) {
        println!("  {t:?}");
        self.1.push(t.unwrap());
    }
}
fn post(body: &str) -> Result<String, String> {
    let mut c = Command::new("curl").args(["-s", "--noproxy", "*", service(Brains::Ollama).0, "-d", "@-"]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    c.stdin.take().unwrap().write_all(body.as_bytes()).unwrap();
    Ok(String::from_utf8(c.wait_with_output().unwrap().stdout).unwrap())
}

#[test]
#[ignore = "needs Ollama"]
fn it_does_simple_things() {
    let model = std::env::var("DRIFT_MODEL").unwrap_or("qwen3.5:9b".into());
    let mut a = Agent::new(Brains::Ollama, &model, &instructions("Jay", &[("Downloads", r"C:\Users\Jay\Downloads".into())]));
    let mut right = 0;
    let wanted = [
        ("Open Spotify", "OpenApp(\"Spotify\""),
        ("Set a timer for 5 minutes", "Timer(300"),
        ("Go to youtube.com", "OpenSite(\"https://"),
        ("Start work", "StartSetup("),
        ("Turn the volume down a bit", "Volume("),
    ];
    for (r, w) in wanted {
        println!("{r}");
        let t = std::time::Instant::now();
        let mut h = Pretend::default();
        a.ask(&words(r, "Monday, 2026-12-28 14:40", &["start work"]), post, &mut h, || true);
        let ok = h.0.iter().any(|d| d.contains(w));
        println!("  {ok} {:?} {:?}", h.0, t.elapsed());
        right += ok as usize;
    }
    assert!(right > 3, "{right} of {}", wanted.len());
}
