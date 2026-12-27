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
        let everything = Plan {
            package: false,
            ..Plan::everything(&graph())
        };
        assert_eq!(of(&[path]), everything, "{path}");
    }
}

#[test]
fn packaging_paths_select_the_tarball_check() {
    assert!(of(&["packages/launcher/src/desktop.js"]).package);
    assert!(of(&["about.toml"]).package);
    assert!(of(&["Cargo.lock", "crates/xtask/src/pack.rs"]).package);
    assert!(!of(&["crates/nerve-storage/migrator/src/main.ts"]).package);
}

#[test]
fn only_selected_rust_jobs_get_a_runner() {
    let jobs = |paths: &[&str]| -> Vec<String> {
        rust_matrix(&of(paths), &SYSTEMS)["include"]
            .as_array()
            .unwrap()
            .iter()
            .map(|job| format!("{} {}", job["part"], job["os"]).replace('"', ""))
            .collect()
    };
    assert_eq!(
        jobs(&["crates/nerve-pi/src/lib.rs"]),
        [
            "backend ubuntu-latest",
            "backend macos-latest",
            "backend windows-latest",
            "backend server windows-latest",
            "backend lint ubuntu-latest"
        ]
    );
    // The backend's Windows tests are split once both halves have a crate.
    assert_eq!(jobs(&["crates/nerve-contracts/src/lib.rs"]).len(), 10);
    assert!(jobs(&["docs/a.md"]).is_empty());
}

#[test]
fn only_changed_backend_crates_are_tested() {
    let jobs = |path: &str, os: &str| backend_jobs(&of(&[path]), os);
    let job = |part, crates: &str| (part, crates.to_owned());
    let server = "crates/nerve-server/src/main.rs";
    assert_eq!(
        jobs(server, "ubuntu-latest"),
        [job("backend", "nerve-server")]
    );
    assert_eq!(
        jobs(server, "windows-latest"),
        [job("backend server", "nerve-server")]
    );
    assert_eq!(
        jobs("Cargo.lock", "ubuntu-latest"),
        [job("backend", "nerve-contracts nerve-pi nerve-server")]
    );
    assert_eq!(
        jobs("Cargo.lock", "windows-latest"),
        [
            job("backend", "nerve-contracts nerve-pi"),
            job("backend server", "nerve-server")
        ]
    );
}
