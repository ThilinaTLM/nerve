//! Finding `ffmpeg` and `ffprobe`. Video and Opus audio decode in a child
//! process, so the binary stays out of our licence boundary.
//!
//! Order: the client setting (`media.ffmpegPath` in `LocalStorage`), a copy
//! bundled with the app (feature `ffmpeg-bundled`), `PATH`, then the
//! well-known install directories of the OS. A candidate counts only when
//! `-version` of both tools exits 0 within two seconds. The first working
//! one is cached for the session; [`clear_cache`] (Retry) forgets it.

use std::ffi::OsString;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use web_time::Instant;

/// `LocalStorage` key of the user's choice (a directory or the binary).
pub const SETTING_KEY: &str = "media.ffmpegPath";

const VERSION_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Mac,
    Windows,
    Linux,
}

impl Os {
    pub fn current() -> Os {
        if cfg!(target_os = "macos") {
            Os::Mac
        } else if cfg!(windows) {
            Os::Windows
        } else {
            Os::Linux
        }
    }
}

/// Where a candidate directory came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    Setting,
    Bundled,
    Path,
    WellKnown,
}

/// Everything the candidate list depends on, so tests can fake it.
#[derive(Debug, Clone, Default)]
pub struct Env {
    pub setting: Option<String>,
    pub bundled_dir: Option<PathBuf>,
    pub path_var: Option<OsString>,
    pub home: Option<PathBuf>,
    pub local_app_data: Option<PathBuf>,
    pub user_profile: Option<PathBuf>,
}

impl Env {
    pub fn from_process(setting: Option<String>) -> Env {
        Env {
            setting,
            bundled_dir: bundled_dir(),
            path_var: std::env::var_os("PATH"),
            home: std::env::var_os("HOME").map(PathBuf::from),
            local_app_data: std::env::var_os("LOCALAPPDATA").map(PathBuf::from),
            user_profile: std::env::var_os("USERPROFILE").map(PathBuf::from),
        }
    }
}

/// Where packaging puts the bundled tools: `ffmpeg/` beside the executable
/// (or in a macOS bundle's `Resources`).
fn bundled_dir() -> Option<PathBuf> {
    if !cfg!(feature = "ffmpeg-bundled") {
        return None;
    }
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    let beside = dir.join("ffmpeg");
    let resources = dir.parent().map(|p| p.join("Resources").join("ffmpeg"));
    [Some(beside.clone()), resources]
        .into_iter()
        .flatten()
        .find(|p| p.is_dir())
        .or(Some(beside))
}

/// Directories to look in, in priority order, without duplicates. The
/// setting may name the binary itself; that becomes its directory.
pub fn candidate_dirs(env: &Env, os: Os) -> Vec<(Origin, PathBuf)> {
    let mut out: Vec<(Origin, PathBuf)> = Vec::new();
    let mut add = |origin: Origin, dir: PathBuf| {
        if !dir.as_os_str().is_empty() && !out.iter().any(|(_, d)| *d == dir) {
            out.push((origin, dir));
        }
    };
    if let Some(setting) = env
        .setting
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        add(Origin::Setting, setting_dir(Path::new(setting)));
    }
    if let Some(dir) = &env.bundled_dir {
        add(Origin::Bundled, dir.clone());
    }
    if let Some(path) = &env.path_var {
        for dir in std::env::split_paths(path) {
            add(Origin::Path, dir);
        }
    }
    let known: Vec<PathBuf> = match os {
        Os::Mac => ["/opt/homebrew/bin", "/usr/local/bin", "/opt/local/bin"]
            .map(PathBuf::from)
            .to_vec(),
        Os::Windows => [
            env.local_app_data
                .as_ref()
                .map(|p| p.join("Microsoft").join("WinGet").join("Links")),
            env.user_profile
                .as_ref()
                .map(|p| p.join("scoop").join("shims")),
            Some(PathBuf::from(r"C:\ProgramData\chocolatey\bin")),
            Some(PathBuf::from(r"C:\ffmpeg\bin")),
        ]
        .into_iter()
        .flatten()
        .collect(),
        Os::Linux => [
            Some(PathBuf::from("/usr/bin")),
            Some(PathBuf::from("/usr/local/bin")),
            Some(PathBuf::from("/snap/bin")),
            env.home.as_ref().map(|h| h.join(".local").join("bin")),
        ]
        .into_iter()
        .flatten()
        .collect(),
    };
    for dir in known {
        add(Origin::WellKnown, dir);
    }
    out
}

/// A setting names a directory or the `ffmpeg` binary.
fn setting_dir(setting: &Path) -> PathBuf {
    let looks_like_binary = setting
        .file_stem()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.eq_ignore_ascii_case("ffmpeg") || s.eq_ignore_ascii_case("ffprobe"));
    if looks_like_binary && !setting.is_dir() {
        setting.parent().map(Path::to_path_buf).unwrap_or_default()
    } else {
        setting.to_path_buf()
    }
}

fn exe(dir: &Path, name: &str, os: Os) -> PathBuf {
    dir.join(if os == Os::Windows {
        format!("{name}.exe")
    } else {
        name.to_string()
    })
}

/// Which codecs the build can decode.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Decoders {
    pub h264: bool,
    pub hevc: bool,
    pub vp9: bool,
    pub av1: bool,
}

#[derive(Debug, Clone)]
pub struct FfmpegTools {
    pub ffmpeg: PathBuf,
    pub ffprobe: PathBuf,
    /// First line of `-version`.
    #[allow(dead_code)] // reported by the Details view
    pub version: String,
    #[allow(dead_code)]
    pub origin: Origin,
    #[allow(dead_code)] // consulted when a codec is missing
    pub decoders: Decoders,
}

/// A command that opens no console window of its own on Windows.
pub fn command(program: &Path) -> Command {
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    command
}

/// Runs `program args`, returning stdout when it exits 0 in time.
fn run_with_timeout(program: &Path, args: &[&str], timeout: Duration) -> Option<String> {
    let mut child = command(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = stdout.read_to_string(&mut text);
        text
    });
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let text = reader.join().ok()?;
                return status.success().then_some(text);
            }
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(10)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

fn parse_decoders(listing: &str) -> Decoders {
    let mut d = Decoders::default();
    for line in listing.lines() {
        // " V....D h264   H.264 / AVC ..."
        let mut parts = line.split_whitespace();
        let (Some(flags), Some(name)) = (parts.next(), parts.next()) else {
            continue;
        };
        if !flags.starts_with('V') {
            continue;
        }
        match name {
            "h264" => d.h264 = true,
            "hevc" => d.hevc = true,
            "vp9" | "libvpx-vp9" => d.vp9 = true,
            n if n.contains("av1") || n.contains("dav1d") => d.av1 = true,
            _ => {}
        }
    }
    d
}

/// Checks one directory: both tools must answer `-version`.
pub fn check_dir(dir: &Path, origin: Origin, os: Os) -> Option<FfmpegTools> {
    let ffmpeg = exe(dir, "ffmpeg", os);
    let ffprobe = exe(dir, "ffprobe", os);
    let version = run_with_timeout(&ffmpeg, &["-version"], VERSION_TIMEOUT)?;
    run_with_timeout(&ffprobe, &["-version"], VERSION_TIMEOUT)?;
    let decoders = run_with_timeout(
        &ffmpeg,
        &["-hide_banner", "-decoders"],
        Duration::from_secs(5),
    )
    .map(|l| parse_decoders(&l))
    .unwrap_or_default();
    Some(FfmpegTools {
        ffmpeg,
        ffprobe,
        version: version.lines().next().unwrap_or("ffmpeg").to_string(),
        origin,
        decoders,
    })
}

/// Walks the candidates for the first working pair.
pub fn find(env: &Env, os: Os) -> Option<FfmpegTools> {
    candidate_dirs(env, os)
        .into_iter()
        .find_map(|(origin, dir)| check_dir(&dir, origin, os))
}

/// Validates a path the user typed (a directory or the binary).
pub fn validate_setting(setting: &str) -> Result<FfmpegTools, String> {
    let dir = setting_dir(Path::new(setting.trim()));
    check_dir(&dir, Origin::Setting, Os::current()).ok_or_else(|| {
        format!(
            "No working ffmpeg and ffprobe in {}. Both must run with -version.",
            dir.display()
        )
    })
}

static CACHE: Mutex<Option<Arc<FfmpegTools>>> = Mutex::new(None);

/// The tools for this session. `setting` is read only on the first call
/// after a [`clear_cache`], and a successful result is kept.
pub fn resolve(setting: Option<String>) -> Option<Arc<FfmpegTools>> {
    if let Some(found) = CACHE.lock().unwrap().clone() {
        return Some(found);
    }
    // Dev hook for checking the "needs ffmpeg" state on a machine that has it.
    if cfg!(debug_assertions) && std::env::var_os("NERVE_GPUI_MEDIA_NO_FFMPEG").is_some() {
        return None;
    }
    let found = Arc::new(find(&Env::from_process(setting), Os::current())?);
    *CACHE.lock().unwrap() = Some(found.clone());
    Some(found)
}

/// Retry, and a changed setting.
pub fn clear_cache() {
    *CACHE.lock().unwrap() = None;
}

#[cfg(test)]
#[path = "tests/ffmpeg.rs"]
mod tests;
