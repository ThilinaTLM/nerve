//! ONNX Runtime shared by the speech and transcription domains: one environment per process.
use ort::environment::Environment;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// ONNX Runtime can be initialised once per process; later loads must use the same library.
static RUNTIME: Mutex<Option<(PathBuf, Environment)>> = Mutex::new(None);

#[allow(dead_code)] // Used by the facade that replaces the N-API adapter (area 09).
/// Intra-op threads for a local model: min(4, ceil(cores / 2)).
pub fn default_threads() -> usize {
    let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
    4.min(cores.div_ceil(2)).max(1)
}

pub fn init_runtime(library: &Path) -> Result<Environment, String> {
    let mut guard = RUNTIME.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((path, env)) = guard.as_ref() {
        return if path == library {
            Ok(env.clone())
        } else {
            Err(format!(
                "ONNX Runtime is already loaded from {}; it cannot be switched to {} in this process",
                path.display(),
                library.display()
            ))
        };
    }
    let env = ort::init_from(library)
        .map_err(|e| format!("Cannot load ONNX Runtime from {}: {e}", library.display()))?
        .with_name("nerve")
        .with_telemetry(false)
        .build()
        .map_err(|e| format!("Cannot initialise ONNX Runtime: {e}"))?;
    *guard = Some((library.to_path_buf(), env.clone()));
    Ok(env)
}
