//! File calls with the error messages Node gives, which models read.

use std::io::{ErrorKind, Read};
use std::path::Path;

use nerve_compat::fs_error::node_fs_error;

use crate::ToolError;

pub fn failed(error: &std::io::Error, syscall: &str, path: Option<&Path>) -> ToolError {
    let path = path.map(|p| p.to_string_lossy());
    ToolError::message(node_fs_error(error, syscall, path.as_deref(), None))
}

/// `readFile`; `None` if there is no such file.
pub fn read(path: &Path) -> Result<Option<Vec<u8>>, ToolError> {
    let mut file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(failed(&error, "open", Some(path))),
    };
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)
        .map_err(|error| failed(&error, "read", None))?;
    Ok(Some(bytes))
}
