//! Temporary files an export leaves beside its output while it runs, and removing them when
//! the process is interrupted (#1097).
//!
//! A video export writes to a hidden temporary file beside the output and renames it into
//! place, so a failure never destroys an existing file. The failure paths remove the
//! temporary file, but a signal (Ctrl-C in the CLI) ends the process before any of them run,
//! and the hidden file stayed. So an export registers its temporary file here for as long as
//! it exists, and the CLI's signal handler calls [`cleanup_registered`] before it exits.
//! The shell registers too and has no handler: its publish cancel already removes the file,
//! and the registry is empty again once an export ends either way.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

fn registry() -> &'static Mutex<Vec<PathBuf>> {
    static REGISTRY: OnceLock<Mutex<Vec<PathBuf>>> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(Vec::new()))
}

/// A registered temporary file: registered while the guard lives, which is while the file
/// may exist. Dropping the guard only unregisters; removing the file stays the export's own
/// success and failure paths.
pub struct Registered(PathBuf);

/// Registers `path` for removal if the process is interrupted.
pub fn register(path: &Path) -> Registered {
    if let Ok(mut paths) = registry().lock() {
        paths.push(path.to_path_buf());
    }
    Registered(path.to_path_buf())
}

impl Drop for Registered {
    fn drop(&mut self) {
        if let Ok(mut paths) = registry().lock()
            && let Some(i) = paths.iter().position(|p| p == &self.0)
        {
            paths.remove(i);
        }
    }
}

/// Removes every registered temporary file. Called from the CLI's signal handler, after
/// which the process exits: the encoder writing the file is interrupted with it, but on
/// Windows it may hold the file open a moment longer, so removal is retried briefly.
pub fn cleanup_registered() {
    let paths = registry().lock().map(|mut paths| std::mem::take(&mut *paths)).unwrap_or_default();
    cleanup(&paths);
}

fn cleanup(paths: &[PathBuf]) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    let mut left: Vec<&PathBuf> = paths.iter().collect();
    loop {
        left.retain(|path| std::fs::remove_file(path).is_err() && path.exists());
        if left.is_empty() || std::time::Instant::now() >= deadline {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(tag: &str) -> PathBuf {
        std::env::temp_dir().join(format!("anicraft-temp-files-{tag}-{}", std::process::id()))
    }

    #[test]
    fn a_registered_file_is_listed_until_its_guard_drops() {
        let path = temp("guard");
        let guard = register(&path);
        assert!(registry().lock().unwrap().contains(&path));
        drop(guard);
        assert!(!registry().lock().unwrap().contains(&path));
    }

    #[test]
    fn cleanup_removes_the_files_it_is_given_and_leaves_the_rest() {
        let (gone, kept) = (temp("gone"), temp("kept"));
        std::fs::write(&gone, b"x").unwrap();
        std::fs::write(&kept, b"x").unwrap();
        cleanup(std::slice::from_ref(&gone));
        assert!(!gone.exists());
        assert!(kept.exists());
        let _ = std::fs::remove_file(kept);
    }
}
