use super::*;

fn graph() -> Graph {
    let edges: [(&str, &[&str]); 5] = [
        ("nerve-contracts", &[]),
        ("nerve-client", &["nerve-contracts"]),
        ("nerve-server", &["nerve-contracts", "nerve-pi"]),
        ("nerve-pi", &[]),
        ("nerve-web", &["nerve-client"]),
    ];
    edges
        .into_iter()
        .map(|(name, needs)| {
            (
                name.to_owned(),
                needs.iter().map(|n| (*n).to_owned()).collect(),
            )
        })
        .collect()
}

fn of(paths: &[&str]) -> Plan {
    let paths: Vec<String> = paths.iter().map(|p| (*p).to_owned()).collect();
    plan(&paths, &graph())
}

fn names(plan: &Plan) -> Vec<&str> {
    plan.crates.iter().map(String::as_str).collect()
}

#[test]
fn a_crate_selects_itself_and_its_dependents() {
    let pi = of(&["crates/nerve-pi/src/lib.rs"]);
    assert_eq!(names(&pi), ["nerve-pi", "nerve-server"]);
    assert!(pi.rust && !pi.desktop && !pi.web && !pi.js);
    let contracts = of(&["crates/nerve-contracts/src/lib.rs"]);
    assert!(contracts.rust && contracts.desktop && contracts.web);
}

#[test]
fn javascript_prose_and_the_website() {
    let sidecar = of(&["crates/nerve-pi/sidecar/src/main.ts"]);
    assert!(sidecar.js && sidecar.rust && !sidecar.packages);
    let launcher = of(&["packages/launcher/web.js"]);
    assert!(launcher.js && !launcher.rust && !launcher.packages);
    let api = of(&["packages/extension-api/src/index.ts"]);
    assert!(api.packages && api.js);
    assert!(of(&["crates/nerve-extensions/js/build.mjs"]).js);
    assert_eq!(of(&["docs/a.md"]), Plan::default());
    let website = of(&["website/src/a.ts"]);
    assert!(website.website && !website.rust);
}

#[test]
fn build_inputs_select_everything() {
    for path in [
        "Cargo.lock",
        ".github/workflows/ci.yml",
        "crates/xtask/src/a.rs",
    ] {
        assert_eq!(of(&[path]), Plan::everything(&graph()), "{path}");
    }
}

/// `part system: crates` of each job.
fn jobs(plan: &Plan, platform: Option<&[&str]>) -> Vec<String> {
    let platform = platform.map(|names| names.iter().map(|n| (*n).to_owned()).collect());
    rust_matrix(plan, platform.as_ref(), &SYSTEMS)["include"]
        .as_array()
        .unwrap()
        .iter()
        .map(|job| {
            let text = |key: &str| job[key].as_str().unwrap_or_default().to_owned();
            format!("{} {}: {}", text("part"), text("os"), text("crates"))
        })
        .collect()
}

#[test]
fn a_change_tests_everything_affected_on_linux_and_platform_code_elsewhere() {
    let pi = of(&["crates/nerve-pi/src/lib.rs"]);
    assert_eq!(
        jobs(&pi, Some(&[])),
        [
            "backend ubuntu-latest: nerve-pi nerve-server",
            "backend lint ubuntu-latest: "
        ]
    );
    assert_eq!(
        jobs(&pi, Some(&["nerve-pi"]))[1..3],
        [
            "backend macos-latest: nerve-pi",
            "backend windows-latest: nerve-pi"
        ]
    );
    assert!(jobs(&of(&["docs/a.md"]), Some(&[])).is_empty());
}

/// A cache saved with other crates would fit no later run.
#[test]
fn only_a_partial_backend_run_differs_from_the_full_one() {
    let plan = Plan::everything(&graph());
    let platform = BTreeSet::from(["nerve-pi".to_owned(), "nerve-app".to_owned()]);
    let matrix = rust_matrix(&plan, Some(&platform), &SYSTEMS);
    let job = |part: &str, os: &str| {
        let mut jobs = matrix["include"].as_array().unwrap().iter();
        jobs.find(|job| job["part"] == part && job["os"] == os)
            .unwrap()
            .clone()
    };
    let clients = job("clients", "windows-latest");
    assert_eq!(
        clients["crates"],
        "nerve-app nerve-client nerve-desktop nerve-ui"
    );
    assert_eq!(clients["partial"], false);
    assert_eq!(job("backend", "windows-latest")["partial"], true);
    assert_eq!(job("backend", "ubuntu-latest")["partial"], false);
}

#[test]
fn a_run_of_everything_tests_every_crate_on_every_system() {
    let all = jobs(&Plan::everything(&graph()), None);
    for os in SYSTEMS {
        let backend = format!("backend {os}: nerve-contracts nerve-pi nerve-server");
        assert!(all.contains(&backend), "{all:?}");
        assert!(all.contains(&format!("clients {os}: nerve-client")));
    }
    assert_eq!(js_systems(None, &SYSTEMS), SYSTEMS);
}

#[test]
fn a_pull_request_waits_for_no_macos_runner() {
    let systems = ["ubuntu-latest", "windows-latest"];
    let platform = BTreeSet::from(["nerve-pi".to_owned()]);
    let plan = Plan::everything(&graph());
    let matrix = rust_matrix(&plan, Some(&platform), &systems).to_string();
    assert!(matrix.contains("windows-latest") && !matrix.contains("macos"));
    let launcher = ["packages/launcher/web.js".to_owned()];
    assert_eq!(js_systems(Some(&launcher), &systems), systems);
}

#[test]
fn platform_code_is_found_in_the_changed_files() {
    let graph = ["nerve-files", "nerve-server", "nerve-ui", "nerve-pi"]
        .map(|name| (name.to_owned(), BTreeSet::new()))
        .into();
    let read = |path: &str| match path {
        "crates/nerve-server/src/env.rs" => Some("    #[cfg(unix)]\n".to_owned()),
        "crates/nerve-ui/src/a.rs" => Some("cfg!(target_family = \"wasm\")".to_owned()),
        _ => None,
    };
    let of = |paths: &[&str]| -> Vec<String> {
        let paths: Vec<String> = paths.iter().map(|p| (*p).to_owned()).collect();
        platform_crates(&paths, &graph, read).into_iter().collect()
    };
    assert_eq!(
        of(&[
            "crates/nerve-server/src/env.rs",
            "crates/nerve-ui/src/a.rs",
            "crates/nerve-pi/src/gone.rs",
        ]),
        ["nerve-server"]
    );
    assert_eq!(of(&["crates/nerve-files/src/a.rs"]), ["nerve-files"]);
    assert_eq!(of(&["Cargo.lock"]), ["nerve-files"]);
    assert!(of(&["docs/a.md"]).is_empty());
}
