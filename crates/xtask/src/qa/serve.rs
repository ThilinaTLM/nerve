//! `xtask qa serve`: a server on a fresh home, with a model, a project and
//! nothing of the developer's.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

use serde_json::{Value, json};

use super::{SLOTS, USAGE, call, flag, option, refuse_developers_slot, runtime};
use crate::dev::{self, Profile};
use crate::fake_provider::{self, FakeProvider, Recorded};
use crate::run::{repository_root, run as run_command};
use crate::slot::Slot;

/// The provider `--live` takes the key of, from `~/.nerve`.
const LIVE_PROVIDER: &str = "opencode-go";
const LIVE_MODEL: &str = "hy4-flash";
const PROJECT_ID: &str = "proj_qa";

struct Options {
    slot: Option<u16>,
    /// The model of `LIVE_PROVIDER`; absent: the scripted one.
    live: Option<String>,
    script: PathBuf,
    resume: bool,
    profile: Profile,
}

impl Options {
    fn parse(mut args: Vec<String>) -> Result<Self, String> {
        let slot = option(&mut args, "--slot")?
            .map(|text| match text.parse() {
                Ok(number) if SLOTS.contains(&number) => Ok(number),
                _ => Err(format!(
                    "serve deletes the slot's home, so it only takes slots {} to {}",
                    SLOTS.start(),
                    SLOTS.end()
                )),
            })
            .transpose()?;
        let live = flag(&mut args, "--live");
        let model = option(&mut args, "--model")?;
        let script = option(&mut args, "--script")?;
        let resume = flag(&mut args, "--resume");
        let profile = if flag(&mut args, "--release") {
            Profile::Release
        } else {
            Profile::Debug
        };
        if !args.is_empty() {
            return Err(format!("unknown argument {}\n{USAGE}", args[0]));
        }
        if live && script.is_some() || !live && model.is_some() {
            return Err("--script is for the scripted model, --model for --live".to_owned());
        }
        if resume && slot.is_none() {
            return Err("--resume needs the --slot whose home to keep".to_owned());
        }
        let script = script.map_or_else(
            || repository_root().join("crates/xtask/scenarios/_qa.json5"),
            PathBuf::from,
        );
        Ok(Self {
            slot,
            live: live.then(|| model.unwrap_or_else(|| LIVE_MODEL.to_owned())),
            script,
            resume,
            profile,
        })
    }
}

/// Files of one slot outside its home.
struct Places {
    /// The project agents work in. Outside this checkout, whose `AGENTS.md` and
    /// Git repository would otherwise count for it.
    project: PathBuf,
    /// One JSON line for each request the scripted model got.
    requests: PathBuf,
}

impl Places {
    fn of(slot: &Slot) -> Result<Self, String> {
        let home = std::env::home_dir().ok_or("no home folder")?;
        let name = format!("slot-{}", slot.number);
        Ok(Self {
            project: home.join(".cache/nerve-qa").join(&name).join("project"),
            requests: repository_root()
                .join("target/qa")
                .join(name)
                .join("requests.jsonl"),
        })
    }
}

/// Keeps other `serve` runs, also of other checkouts, off the slot while it lives.
struct Claim(#[allow(dead_code)] std::fs::File);

fn claim(wanted: Option<u16>) -> Result<(Slot, Claim), String> {
    let root = repository_root();
    let locks = std::env::temp_dir().join("nerve-qa");
    std::fs::create_dir_all(&locks).map_err(|e| e.to_string())?;
    let numbers = wanted.map_or(SLOTS, |number| number..=number);
    let mut reason = String::new();
    for number in numbers {
        let slot = Slot::new(&root, number)?;
        refuse_developers_slot(&slot)?;
        let path = locks.join(format!("slot-{number}.lock"));
        let file = std::fs::File::create(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        if file.try_lock().is_err() {
            reason = format!("slot {number} is in use by another `qa serve`");
            continue;
        }
        match slot.preflight() {
            Ok(false) => return Ok((slot, Claim(file))),
            Ok(true) => reason = format!("a Nerve already runs on slot {number}"),
            Err(error) => reason = error,
        }
    }
    Err(format!("no free QA slot: {reason}"))
}

fn remove(path: &Path) -> Result<(), String> {
    match std::fs::remove_dir_all(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("{}: {error}", path.display()))
        }
        _ => Ok(()),
    }
}

fn write(path: &Path, text: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
}

/// A small Git project with a committed state, so diffs and searches have content.
fn create_project(at: &Path) -> Result<(), String> {
    write(
        &at.join("README.md"),
        "# QA project\n\nA small word counter.\n",
    )?;
    write(&at.join("notes.txt"), "one\ntwo\n")?;
    write(
        &at.join("src/count.py"),
        "def count(text):\n    \"\"\"Return how often each word occurs.\"\"\"\n    \
         words = {}\n    for word in text.split():\n        \
         words[word] = words.get(word, 0) + 1\n    return words\n",
    )?;
    for args in [
        &["init", "--quiet", "--initial-branch=main"][..],
        &["add", "."],
        &[
            "-c",
            "user.name=QA",
            "-c",
            "user.email=qa@localhost",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "--quiet",
            "--message=Start",
        ],
    ] {
        let status = Command::new("git")
            .args(args)
            .current_dir(at)
            .status()
            .map_err(|e| format!("git: {e}"))?;
        if !status.success() {
            return Err(format!("git {args:?} failed in {}", at.display()));
        }
    }
    Ok(())
}

fn copy_live_key(slot: &Slot, profile: Profile) -> Result<(), String> {
    // A server only takes a home it made itself, or an empty one.
    dev::start(slot, profile)?
        .ok_or("the slot was taken meanwhile")?
        .stop();
    let source = std::env::home_dir().ok_or("no home folder")?.join(".nerve");
    let mut copy = Command::new(dev::binary(profile, "nerve-server"));
    copy.args(["storage", "copy-secrets", "--api-key", LIVE_PROVIDER])
        .arg("--from")
        .arg(source)
        .arg("--to")
        .arg(&slot.home);
    run_command(copy)
}

/// Registers the scripted model with the server.
async fn add_fake_provider(slot: &Slot, url: &str) -> Result<(), String> {
    let provider = json!({ "id": "fake", "displayName": "Fake", "api": "openai-completions",
        "baseUrl": format!("{url}/v1") });
    call(slot, "providerCatalog.custom.upsert", provider).await?;
    let model = json!({ "provider": "fake", "modelId": "fake-model", "name": "Fake model",
        "contextWindow": 100_000, "maxTokens": 4000 });
    call(slot, "providerCatalog.model.upsert", model).await?;
    let token = crate::scenario::server::token(&slot.home)?;
    let answer = reqwest::Client::builder()
        .no_proxy()
        .build()
        .map_err(|e| e.to_string())?
        .put(format!("http://127.0.0.1:{}/api/provider-keys", slot.http))
        .bearer_auth(token)
        .header("content-type", "application/json")
        .body(json!({ "provider": "fake", "apiKey": "fake-key" }).to_string())
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !answer.status().is_success() {
        return Err(format!("the fake key was refused: {}", answer.status()));
    }
    Ok(())
}

/// The model for new conversations and sub-agents, and the project.
async fn set_up(slot: &Slot, model: &Value, project: &Path) -> Result<(), String> {
    let scope = json!({ "scope": "user" });
    let current = call(slot, "agentConfiguration.get", json!({ "scope": scope })).await?;
    let save = json!({
        "scope": scope,
        "expectedRevision": current["source"]["revision"],
        "expectedDigest": current["source"]["digest"],
        "changes": { "model": model, "tools": { "subagents": { "enabled": true } } },
        "resets": [],
    });
    call(slot, "agentConfiguration.save", save).await?;
    let project = json!({ "id": PROJECT_ID, "name": "QA", "directory": project });
    call(slot, "project.create", project).await?;
    Ok(())
}

pub fn run(args: Vec<String>) -> Result<(), String> {
    let options = Options::parse(args)?;
    let (slot, _claim) = claim(options.slot)?;
    let places = Places::of(&slot)?;
    dev::build_server(options.profile)?;
    if !options.resume {
        remove(&slot.home)?;
        remove(&places.project)?;
        create_project(&places.project)?;
        if options.live.is_some() {
            copy_live_key(&slot, options.profile)?;
        }
    }
    if !options.resume {
        write(&places.requests, "")?;
    }
    runtime()?.block_on(serve(&options, &slot, &places))
}

async fn serve(options: &Options, slot: &Slot, places: &Places) -> Result<(), String> {
    let mut script = Script::new(&options.script);
    // A fixed port above those of all slots: a resumed home still names it.
    let fake = match options.live {
        Some(_) => None,
        None => {
            let fake = FakeProvider::start(slot.http + 200)
                .await
                .map_err(|e| format!("the scripted model: {e}"))?;
            script.load(&fake)?;
            Some(fake)
        }
    };
    let server = dev::start(slot, options.profile)?.ok_or("the slot was taken meanwhile")?;
    let model = match &options.live {
        Some(model) => json!({ "provider": LIVE_PROVIDER, "modelId": model }),
        None => json!({ "provider": "fake", "modelId": "fake-model" }),
    };
    let ready = async {
        if !options.resume {
            if let Some(fake) = &fake {
                add_fake_provider(slot, &fake.url()).await?;
            }
            set_up(slot, &model, &places.project).await?;
        }
        Ok::<_, String>(())
    };
    if let Err(error) = ready.await {
        server.stop();
        return Err(error);
    }
    println!(
        "model: {}/{}",
        model["provider"].as_str().unwrap_or(""),
        model["modelId"].as_str().unwrap_or("")
    );
    println!("home: {}", slot.home.display());
    println!("project: {}", places.project.display());
    if fake.is_some() {
        println!(
            "script: {} (reloaded when it changes)",
            options.script.display()
        );
        println!("model requests: {}", places.requests.display());
    }
    println!("qa ready: slot {}", slot.number);
    let result = watch(fake.as_ref(), &mut script, &places.requests).await;
    server.stop();
    result
}

/// Until Ctrl-C: writes down the requests the scripted model gets and reloads the
/// script when it changed.
async fn watch(
    fake: Option<&FakeProvider>,
    script: &mut Script,
    requests: &Path,
) -> Result<(), String> {
    let mut stop = std::pin::pin!(tokio::signal::ctrl_c());
    let mut written = 0;
    loop {
        tokio::select! {
            ended = &mut stop => return ended.map_err(|e| e.to_string()),
            () = tokio::time::sleep(Duration::from_millis(200)) => {}
        }
        let Some(fake) = fake else { continue };
        let log = fake.log();
        if log.len() > written {
            append(requests, &log[written..])?;
            written = log.len();
        }
        if script.changed() {
            match script.load(fake) {
                Ok(()) => {
                    written = 0;
                    println!("script reloaded");
                }
                Err(error) => println!("script kept as it was: {error}"),
            }
        }
    }
}

fn append(path: &Path, requests: &[Recorded]) -> Result<(), String> {
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(path)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    for request in requests {
        let body: Value = serde_json::from_str(&request.body).unwrap_or_default();
        if request.rule.is_none() {
            println!(
                "no rule of the script matches a request to {}",
                request.path
            );
        }
        let line = json!({ "rule": request.rule, "path": request.path, "body": body });
        writeln!(file, "{line}").map_err(|e| e.to_string())?;
    }
    Ok(())
}

struct Script {
    path: PathBuf,
    loaded: Option<SystemTime>,
}

impl Script {
    fn new(path: &Path) -> Self {
        Self {
            path: path.to_owned(),
            loaded: None,
        }
    }

    fn modified(&self) -> Option<SystemTime> {
        std::fs::metadata(&self.path).ok()?.modified().ok()
    }

    fn changed(&self) -> bool {
        self.modified()
            .is_some_and(|time| Some(time) != self.loaded)
    }

    fn load(&mut self, fake: &FakeProvider) -> Result<(), String> {
        // Also after a failure, so that a broken file is reported once.
        self.loaded = self.modified();
        fake.reset(fake_provider::rules(&self.path)?);
        fake.open_all_gates();
        Ok(())
    }
}

#[cfg(test)]
#[path = "tests/serve.rs"]
mod tests;
