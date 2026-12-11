//! File helpers: every write is atomic (temporary file, then rename) and errors name the path.

use crate::error::{JdwError, Result};
use serde::{de::DeserializeOwned, Serialize};
use std::fs;
use std::io::Write;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

fn io_err(action: &str, path: &Path, e: std::io::Error) -> JdwError {
    JdwError::new(format!("could not {action} {}: {e}", path.display()))
}

fn nanos() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

pub fn read(path: &Path) -> Result<Vec<u8>> {
    fs::read(path).map_err(|e| io_err("read", path, e))
}

pub fn read_string(path: &Path) -> Result<String> {
    fs::read_to_string(path).map_err(|e| io_err("read", path, e))
}

pub fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T> {
    let text = read_string(path)?;
    serde_json::from_str(&text)
        .map_err(|e| JdwError::new(format!("{} is not valid: {e}", path.display())))
}

pub fn create_dir(path: &Path) -> Result<()> {
    fs::create_dir_all(path).map_err(|e| io_err("create folder", path, e))
}

/// Writes through a temporary file in the same folder, then renames it into place.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let dir = path
        .parent()
        .ok_or_else(|| JdwError::new(format!("{} has no parent folder", path.display())))?;
    create_dir(dir)?;
    let nanos = nanos();
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let tmp = dir.join(format!(".{name}.{}.{nanos}.tmp", std::process::id()));
    {
        let mut f = fs::File::create(&tmp).map_err(|e| io_err("write", &tmp, e))?;
        f.write_all(bytes).map_err(|e| io_err("write", &tmp, e))?;
        f.sync_all().map_err(|e| io_err("write", &tmp, e))?;
    }
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        io_err("write", path, e)
    })
}

pub fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    let mut text = serde_json::to_string_pretty(value)?;
    text.push('\n');
    write_atomic(path, text.as_bytes())
}

/// Appends one line (a JSON event) to a log file with a single write, so that lines appended by
/// several processes at once never run into each other.
pub fn append_line(path: &Path, line: &str) -> Result<()> {
    if let Some(dir) = path.parent() {
        create_dir(dir)?;
    }
    let mut f = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|e| io_err("append to", path, e))?;
    let mut bytes = Vec::with_capacity(line.len() + 1);
    bytes.extend_from_slice(line.as_bytes());
    bytes.push(b'\n');
    f.write_all(&bytes)
        .map_err(|e| io_err("append to", path, e))
}

/// Writes a file only if nothing has that name yet: Ok(false) when it exists. The content appears
/// complete (written beside it, then linked into place); where links are not supported the file is
/// created in place instead.
pub fn write_new(path: &Path, bytes: &[u8]) -> Result<bool> {
    let dir = path
        .parent()
        .ok_or_else(|| JdwError::new(format!("{} has no parent folder", path.display())))?;
    create_dir(dir)?;
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let tmp = dir.join(format!(".{name}.{}.{}.tmp", std::process::id(), nanos()));
    let written = fs::File::create(&tmp).and_then(|mut f| {
        f.write_all(bytes)?;
        f.sync_all()
    });
    if let Err(e) = written {
        let _ = fs::remove_file(&tmp);
        return Err(io_err("write", &tmp, e));
    }
    let linked = fs::hard_link(&tmp, path);
    let _ = fs::remove_file(&tmp);
    match linked {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(false),
        Err(_) => match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
        {
            Ok(mut f) => f
                .write_all(bytes)
                .and_then(|()| f.sync_all())
                .map(|()| true)
                .map_err(|e| io_err("write", path, e)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(false),
            Err(e) => Err(io_err("write", path, e)),
        },
    }
}

pub fn copy(from: &Path, to: &Path) -> Result<()> {
    let bytes = read(from)?;
    write_atomic(to, &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::tests::temp_root;

    #[test]
    fn parallel_appends_keep_their_lines() {
        let root = temp_root("fsx-append");
        let log = root.join("events.jsonl");
        let line = format!("{{\"kind\":\"x\",\"pad\":\"{}\"}}", "p".repeat(300));
        std::thread::scope(|s| {
            for _ in 0..8 {
                s.spawn(|| {
                    for _ in 0..200 {
                        append_line(&log, &line).unwrap();
                    }
                });
            }
        });
        let text = read_string(&log).unwrap();
        assert_eq!(text.lines().count(), 1600);
        assert!(text.lines().all(|l| l == line));
    }

    #[test]
    fn write_new_never_replaces() {
        let root = temp_root("fsx-new");
        let f = root.join("a.png");
        assert!(write_new(&f, b"first").unwrap());
        assert!(!write_new(&f, b"second").unwrap());
        assert_eq!(read(&f).unwrap(), b"first");
        // Nothing but the file is left in the folder.
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 1);
    }
}
