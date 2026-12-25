//! Rust unit tests live in `tests/<source stem>.rs` beside the source file, so
//! that reading the source does not load its tests.

const HOW: &str = r#"declare it as #[cfg(test)] #[path = "tests/<source stem>.rs"] mod tests;"#;

pub fn violations(file: &str, text: &str) -> Vec<String> {
    let is_crate = file.starts_with("crates/") || file.starts_with("packages/");
    if !is_crate || !file.ends_with(".rs") {
        return Vec::new();
    }
    let mut found = Vec::new();
    let mut lines = text.lines().enumerate();
    while let Some((number, line)) = lines.next() {
        if line != "#[cfg(test)]" {
            continue;
        }
        let mut path = false;
        for (_, next) in lines.by_ref() {
            if next.starts_with("#[") {
                path |= next.starts_with(r#"#[path = "tests/"#);
                continue;
            }
            // Shared fixtures are not tests.
            if let Some(name) = next.strip_prefix("mod ")
                && name != "test_support;"
            {
                if name.ends_with('{') {
                    found.push(format!("line {}: inline test module; {HOW}", number + 1));
                } else if !path {
                    found.push(format!(
                        "line {}: test module outside tests/; {HOW}",
                        number + 1
                    ));
                }
            }
            break;
        }
    }
    found
}

#[cfg(test)]
#[path = "tests/test_modules.rs"]
mod tests;
