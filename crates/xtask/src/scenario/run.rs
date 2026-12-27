//! One scenario: a fresh home, the setup, the steps and what went wrong.

use std::path::{Path, PathBuf};

use super::file::{Scenario, operations};
use super::proxy::DenyProxy;
use super::server::{Implementation, Slot, sweep, tail};
use super::steps::{Places, Session};
use crate::fake_provider::FakeProvider;

pub struct Options {
    pub checkout: PathBuf,
    pub server: Implementation,
    /// Leaves the logs, folders and home of a passed run too.
    pub keep: bool,
}

fn remove(path: &Path) -> Result<(), String> {
    let mut tries = 0;
    loop {
        match std::fs::remove_dir_all(path) {
            // Windows keeps the files of a stopped process busy for a moment.
            Err(_) if cfg!(windows) && path.exists() && tries < 50 => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                return Err(format!("{}: {error}", path.display()));
            }
            _ => return Ok(()),
        }
    }
}

/// `Err` says what went wrong and where the server's logs are.
pub async fn scenario(options: &Options, scenario: &Scenario) -> Result<(), String> {
    let slot = Slot::claim(&options.checkout)?;
    let run_id = format!(
        "{}-slot{}-{}",
        scenario.name.replace('/', "-"),
        slot.number,
        std::process::id()
    );
    let directory = options.checkout.join("target/scenario").join(&run_id);
    remove(&directory)?;
    remove(&slot.home)?;
    let fake = FakeProvider::start(0).await.map_err(|e| e.to_string())?;
    let proxy = DenyProxy::start().await.map_err(|e| e.to_string())?;
    let places = Places {
        slot,
        project: directory.join("project"),
        user_home: directory.join("home"),
        bin: directory.join("bin"),
        logs: directory.join("logs"),
        proxy: proxy.url.clone(),
        run_id: run_id.clone(),
    };
    for path in [
        &places.project,
        &places.user_home,
        &places.bin,
        &places.logs,
    ] {
        std::fs::create_dir_all(path).map_err(|e| e.to_string())?;
    }
    let result = steps(options, scenario, &places, &fake, &proxy).await;
    sweep(&run_id);
    let kept = result.is_err() || options.keep;
    if kept && places.slot.home.exists() {
        // The next run on this slot starts with an empty home.
        std::fs::rename(&places.slot.home, directory.join("nerve-home"))
            .map_err(|e| e.to_string())?;
    }
    remove(&places.slot.home)?;
    if let Err(error) = result {
        return Err(format!(
            "{error}\nnerve-home, project and logs in {}\n{}",
            directory.display(),
            tail(&places.logs.join("server.log"), 15)
        ));
    }
    if options.keep {
        println!("kept {}", directory.display());
    } else {
        remove(&directory)?;
    }
    Ok(())
}

async fn steps(
    options: &Options,
    scenario: &Scenario,
    places: &Places,
    fake: &FakeProvider,
    proxy: &DenyProxy,
) -> Result<(), String> {
    let mut called = Vec::new();
    operations(&scenario.setup, &mut called);
    operations(&scenario.steps, &mut called);
    called.sort();
    called.dedup();
    fake.reset(scenario.provider.clone());
    let mut session = Session::new(places, fake, options.server.clone(), called);
    session.start().await?;
    let mut done = session
        .run(&scenario.setup)
        .await
        .map_err(|e| format!("setup {e}"));
    if done.is_ok() {
        // The steps start on a home that was closed once.
        session.stop().await?;
        session.start().await?;
        done = session.run(&scenario.steps).await;
    }
    let stopped = session.stop().await;
    if let Some(request) = fake.log().iter().find(|r| r.rule.is_none()) {
        return Err(format!(
            "no provider rule matched {} {}",
            request.path,
            request.body.chars().take(1500).collect::<String>()
        ));
    }
    done.and(stopped)?;
    let refused = proxy.take();
    if !refused.is_empty() {
        return Err(format!(
            "the server tried to reach the outside: {refused:?}"
        ));
    }
    Ok(())
}
