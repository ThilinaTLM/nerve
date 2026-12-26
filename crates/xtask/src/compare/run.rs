//! One scenario: fixture, both sides, way back, comparison, report.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::diff::{Difference, approve, compare, settle_replaced};
use super::normalize::Normalizer;
use super::proxy::DenyProxy;
use super::report::Report;
use super::scenario::{Normalize, Scenario, operations};
use super::server::{Implementation, Slot, sweep, tail};
use super::steps::{Places, Session};
use super::surfaces;
use crate::fake_provider::FakeProvider;

pub struct Options {
    pub checkout: PathBuf,
    pub reference: Implementation,
    pub candidate: Implementation,
    pub candidate_only: bool,
    pub keep: bool,
}

pub enum Outcome {
    Passed,
    NotYet(Vec<String>),
    Failed { summary: String, report: PathBuf },
}

/// Copies a tree with its modes.
fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
    let metadata = std::fs::symlink_metadata(from)?;
    if metadata.is_dir() {
        std::fs::create_dir_all(to)?;
        for entry in std::fs::read_dir(from)? {
            let entry = entry?;
            copy(&entry.path(), &to.join(entry.file_name()))?;
        }
        std::fs::set_permissions(to, metadata.permissions())?;
    } else if metadata.is_file() {
        std::fs::copy(from, to)?;
    } else {
        #[cfg(unix)]
        std::os::unix::fs::symlink(std::fs::read_link(from)?, to)?;
    }
    Ok(())
}

fn remove(path: &Path) -> Result<(), String> {
    match std::fs::remove_dir_all(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("{}: {error}", path.display()))
        }
        _ => Ok(()),
    }
}

/// The folders a side starts from.
fn restore(places: &Places, fixture: &Path) -> Result<(), String> {
    for (name, to) in [
        ("home", &places.slot.home),
        ("project", &places.project),
        ("user-home", &places.user_home),
    ] {
        remove(to)?;
        let from = fixture.join(name);
        copy(&from, to).map_err(|e| format!("{}: {e}", from.display()))?;
    }
    Ok(())
}

pub async fn scenario(options: &Options, scenario: &Scenario) -> Result<Outcome, String> {
    let slot = Slot::claim(&options.checkout)?;
    let run_id = format!(
        "{}-slot{}-{}",
        scenario.name.replace('/', "-"),
        slot.number,
        std::process::id()
    );
    let directory = options.checkout.join("target/compare").join(&run_id);
    remove(&directory)?;
    let work = directory.join("work");
    let fake = FakeProvider::start(0).await.map_err(|e| e.to_string())?;
    let proxy = DenyProxy::start().await.map_err(|e| e.to_string())?;
    let places = Places {
        slot,
        project: work.join("project"),
        user_home: work.join("home"),
        bin: work.join("bin"),
        logs: directory.join("logs"),
        proxy: proxy.url.clone(),
        run_id: run_id.clone(),
    };
    let result = sides(options, scenario, &places, &fake, &proxy, &directory).await;
    sweep(&run_id);
    remove(&places.slot.home)?;
    if matches!(result, Ok(Outcome::Passed | Outcome::NotYet(_))) && !options.keep {
        remove(&directory)?;
    }
    result
}

/// What one side produced.
struct Capture {
    surfaces: Vec<(&'static str, Value)>,
    stopped: Option<String>,
    refused: Vec<String>,
}

async fn sides(
    options: &Options,
    scenario: &Scenario,
    places: &Places,
    fake: &FakeProvider,
    proxy: &DenyProxy,
    directory: &Path,
) -> Result<Outcome, String> {
    for path in [
        &places.project,
        &places.user_home,
        &places.bin,
        &places.logs,
    ] {
        std::fs::create_dir_all(path).map_err(|e| e.to_string())?;
    }
    let mut needs = scenario.needs.clone();
    operations(&scenario.steps, &mut needs);
    needs.sort();
    needs.dedup();
    let mut requested = needs.clone();
    operations(&scenario.setup, &mut requested);
    let way_back = way_back(&options.checkout)?;
    operations(&way_back, &mut requested);
    requested.sort();
    requested.dedup();

    // The fixture: one home that both sides start from, with the same ids.
    remove(&places.slot.home)?;
    let mut setup = Session::new(
        places,
        fake,
        options.reference.clone(),
        options.reference.clone(),
        "setup",
        requested.clone(),
        HashMap::new(),
    );
    fake.reset(scenario.provider.clone());
    setup.start(false).await?;
    if options.candidate_only {
        let missing = setup.missing(&requested_by_setup(scenario, &needs)).await?;
        if !missing.is_empty() {
            setup.stop().await?;
            return Ok(Outcome::NotYet(missing));
        }
    }
    let done = setup.run(&scenario.setup).await;
    let stopped = setup.stop().await;
    done.map_err(|e| format!("setup {e}"))?;
    stopped.map_err(|e| format!("setup: {e}"))?;
    let bindings = setup.bindings.clone();
    let fixture = directory.join("fixture");
    for (name, from) in [
        ("home", &places.slot.home),
        ("project", &places.project),
        ("user-home", &places.user_home),
    ] {
        copy(from, &fixture.join(name)).map_err(|e| format!("fixture {name}: {e}"))?;
    }
    proxy.take();

    let labels: &[&str] = if options.candidate_only {
        &["candidate"]
    } else {
        &["reference", "candidate"]
    };
    let mut captures = Vec::new();
    let mut report = Report {
        name: scenario.name.clone(),
        ..Report::default()
    };
    for &label in labels {
        restore(places, &fixture)?;
        fake.reset(scenario.provider.clone());
        let (own, other) = if label == "reference" {
            (&options.reference, &options.reference)
        } else {
            (&options.candidate, &options.reference)
        };
        let mut session = Session::new(
            places,
            fake,
            own.clone(),
            other.clone(),
            label,
            requested.clone(),
            bindings.clone(),
        );
        if let Err(error) = session.start(false).await {
            if label == "reference" {
                return Err(format!("the reference did not start: {error}"));
            }
            report
                .problems
                .push(format!("the candidate did not start: {error}"));
            return finish(report, directory, places);
        }
        if label == "candidate" {
            let missing = session.missing(&needs).await?;
            if !missing.is_empty() {
                session.stop().await?;
                return Ok(Outcome::NotYet(missing));
            }
        }
        let done = session.run(&scenario.steps).await;
        session.settle().await;
        let received = session.inbox.lock().expect("inbox").clone();
        let log = fake.log();
        let stop = session.stop().await;
        let stopped = done.and(stop).err();
        let mut unmatched = Vec::new();
        for request in log.iter().filter(|r| r.rule.is_none()) {
            unmatched.push(format!(
                "{label}: no provider rule matched {} {}",
                request.path,
                request.body.chars().take(1500).collect::<String>()
            ));
        }
        if let (Some(error), "reference") = (&stopped, label) {
            return Err(format!(
                "scenario error on the reference, {error}\n{}\nserver log:\n{}",
                unmatched.join("\n"),
                tail(&places.logs.join("reference.stderr.log"), 15)
            ));
        }
        let disk = session.snapshot()?;
        report.problems.extend(unmatched);
        captures.push(Capture {
            surfaces: vec![
                ("replies", Value::Array(session.replies.clone())),
                ("events", surfaces::events(&received)),
                ("provider", surfaces::provider(log)),
                ("files", disk["files"].clone()),
                ("database", disk["database"].clone()),
                ("project", disk["project"].clone()),
                ("snapshots", Value::Object(session.snapshots.clone())),
            ],
            stopped,
            refused: proxy.take(),
        });
        let kept = directory.join(label);
        std::fs::create_dir_all(&kept).map_err(|e| e.to_string())?;
        copy(&places.slot.home, &kept.join("home")).map_err(|e| e.to_string())?;

        // The reference must read everything the candidate's home holds.
        if label == "candidate" && !options.candidate_only && !way_back.is_empty() {
            fake.reset(Vec::new());
            let mut back = Session::new(
                places,
                fake,
                options.reference.clone(),
                options.reference.clone(),
                "way-back",
                requested.clone(),
                bindings.clone(),
            );
            let done = match back.start(false).await {
                Ok(()) => back.run(&way_back).await,
                Err(error) => Err(error),
            };
            back.stop().await?;
            if let Err(error) = done {
                report.problems.push(format!(
                    "way back: the reference cannot read the home: {error}"
                ));
            }
            proxy.take();
        }
    }

    let normalize = [common_rules(&options.checkout)?, scenario.normalize.clone()].concat();
    let mut normalized = Vec::new();
    for (index, capture) in captures.iter().enumerate() {
        let label = labels[index];
        if let Some(error) = &capture.stopped {
            report.problems.push(format!(
                "{label} stopped at {error}\nserver log:\n{}",
                tail(&places.logs.join(format!("{label}.stderr.log")), 15)
            ));
        }
        if !capture.refused.is_empty() {
            report.problems.push(format!(
                "{label} tried to reach the outside: {:?}",
                capture.refused
            ));
        }
        let mut literals = vec![
            (places.run_id.clone(), "<run>".to_owned()),
            (fake.url(), "<provider>".to_owned()),
        ];
        for implementation in [&options.reference, &options.candidate] {
            literals.push((
                implementation.skills().display().to_string(),
                "<skills>".to_owned(),
            ));
        }
        let mut normalizer = Normalizer::new(literals, normalize.len());
        let surfaces: Vec<(&str, Value)> = capture
            .surfaces
            .iter()
            .map(|(name, value)| (*name, normalizer.value(value, name, &normalize)))
            .collect();
        let text: serde_json::Map<String, Value> = surfaces
            .iter()
            .map(|(name, value)| ((*name).to_owned(), value.clone()))
            .collect();
        std::fs::write(
            directory.join(label).join("capture.json"),
            serde_json::to_string_pretty(&Value::Object(text)).unwrap_or_default(),
        )
        .map_err(|e| e.to_string())?;
        normalized.push(surfaces);
    }
    if let [reference, candidate] = normalized.as_mut_slice() {
        for ((name, left), (_, right)) in reference.iter_mut().zip(candidate.iter_mut()) {
            if *name == "events" {
                settle_replaced(left, right);
            }
        }
        let mut differences: Vec<Difference> = Vec::new();
        for ((name, left), (_, right)) in reference.iter().zip(candidate.iter()) {
            compare(name, left, right, &mut differences);
        }
        let before = differences.len();
        let stale = approve(&mut differences, &scenario.approved);
        report.approvals_used = before - differences.len();
        for approval in stale {
            report
                .problems
                .push(format!("approval `{}` matched nothing", approval.at));
        }
        report.differences = differences;
    }
    finish(report, directory, places)
}

fn requested_by_setup(scenario: &Scenario, needs: &[String]) -> Vec<String> {
    let mut all = needs.to_vec();
    operations(&scenario.setup, &mut all);
    all.sort();
    all.dedup();
    all
}

fn finish(report: Report, directory: &Path, places: &Places) -> Result<Outcome, String> {
    if !report.failed() {
        return Ok(Outcome::Passed);
    }
    // Homes of compared servers hold only fake credentials, but tokens are
    // still kept out of the report.
    let path = directory.join("report.md");
    let full = format!(
        "# {}\n\nRaw captures and homes: {}\nServer logs: {}\nApproved differences seen: {}\n\n{}",
        report.name,
        directory.display(),
        places.logs.display(),
        report.approvals_used,
        report.render(200),
    );
    std::fs::write(&path, full).map_err(|e| e.to_string())?;
    Ok(Outcome::Failed {
        summary: report.render(8),
        report: path,
    })
}

fn common_rules(checkout: &Path) -> Result<Vec<Normalize>, String> {
    let path = checkout.join("crates/xtask/scenarios/_normalize.json5");
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    json5::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

fn way_back(checkout: &Path) -> Result<Vec<Value>, String> {
    let path = checkout.join("crates/xtask/scenarios/_way-back.json5");
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    json5::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

/// Operations of the reference that no scenario calls.
pub fn coverage(checkout: &Path, scenarios: &[Scenario]) -> Result<(), String> {
    let path = checkout.join("target/inventory/reference/operations.json");
    let text = std::fs::read_to_string(&path)
        .map_err(|_| format!("{} is missing; run `xtask inventory`", path.display()))?;
    let inventory: Value = serde_json::from_str(&text).unwrap_or(json!({}));
    let mut called = Vec::new();
    for scenario in scenarios {
        operations(&scenario.setup, &mut called);
        operations(&scenario.steps, &mut called);
    }
    operations(&way_back(checkout)?, &mut called);
    let called: HashSet<String> = called.into_iter().collect();
    let missing: Vec<&str> = inventory["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| item["name"].as_str())
        .filter(|name| !called.contains(*name))
        .collect();
    for name in &missing {
        println!("{name}");
    }
    println!("{} operations in no scenario", missing.len());
    Ok(())
}
