//! `xtask release`: what the release workflows do with versions, tags and
//! files.
//!
//! `list <version>` prints `<name> <version> <tarball>` per npm package in publish
//! order; `checksums <dir> <version>` and `verify <dir> <version>` write and
//! check `SHA256SUMS`; `dist-tag <version> <tag> <current>` prints the tag to
//! publish under; `prepare <version> [--dry-run]` bumps the version in the
//! working tree; `commit <branch> <base> <message>` commits those changes to a
//! new branch through GitHub.

mod packages;
mod prepare;

const USAGE: &str = "usage: xtask release list <version> | checksums <dir> <version> | \
    verify <dir> <version> | dist-tag <version> <tag> <current> | \
    prepare <version> [--dry-run] | commit <branch> <base-sha> <message>";

pub fn run_release(args: &[String]) -> Result<(), String> {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["list", version] => {
            for package in packages::release_packages(version) {
                println!("{} {version} {}", package.name, package.tarball);
            }
            Ok(())
        }
        ["checksums", folder, version] => packages::write_checksums(folder.as_ref(), version),
        ["verify", folder, version] => packages::verify(folder.as_ref(), version),
        ["dist-tag", version, tag, current] => {
            println!("{}", packages::publish_dist_tag(version, tag, current)?);
            Ok(())
        }
        ["prepare", version] => prepare::prepare(version, false),
        ["prepare", version, "--dry-run"] => prepare::prepare(version, true),
        ["commit", branch, base, message] => prepare::commit(branch, base, message),
        _ => Err(USAGE.to_owned()),
    }
}

/// `X.Y.Z` and nothing else: every release channel is an npm dist-tag.
fn plain_version(version: &str) -> Result<[u64; 3], String> {
    let parts: Vec<u64> = version
        .split('.')
        .filter(|part| *part == "0" || !part.starts_with('0'))
        .filter_map(|part| part.parse().ok())
        .collect();
    match <[u64; 3]>::try_from(parts) {
        Ok(parts) if version.split('.').count() == 3 => Ok(parts),
        _ => Err(format!(
            "invalid release version `{version}`: expected X.Y.Z without a leading v or a suffix"
        )),
    }
}
