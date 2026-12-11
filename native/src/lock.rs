//! One writer at a time per project: an advisory lock on `<project>/.lock`, held until the guard
//! is dropped. Every read-modify-write of project state (events, sources index, rounds, concepts,
//! feedback, checks, showcase names) takes it, so the gallery, the hook and CLI commands cannot
//! lose each other's writes.

use crate::error::{JdwError, Result};
use std::fs::{self, File};
use std::path::Path;

/// Released when dropped (and by the system if the process dies).
pub struct ProjectLock {
    _file: File,
}

/// Waits for the project's lock. Take it once, at the outermost read-modify-write: it is not
/// re-entrant.
pub fn project(dir: &Path) -> Result<ProjectLock> {
    let path = dir.join(".lock");
    let err = |e: std::io::Error| JdwError::new(format!("could not lock {}: {e}", path.display()));
    fs::create_dir_all(dir).map_err(err)?;
    let file = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
        .map_err(err)?;
    file.lock().map_err(err)?;
    Ok(ProjectLock { _file: file })
}
