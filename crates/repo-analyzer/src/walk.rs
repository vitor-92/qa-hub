//! Walking and reading an untrusted tree.
//!
//! The walk honors `.gitignore` (and `.ignore`, `.git/info/exclude`) inside
//! the root only: parent directories and the user's global excludes are not
//! consulted, so the result depends on the tree alone. Symlinks are never
//! followed. Every file is canonicalized and checked to be inside the root
//! before it is opened, which also catches Windows junctions.

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use ignore::WalkBuilder;

use crate::model::SkippedFiles;

/// Directory names never descended into: dependencies, build output, caches.
pub const SKIPPED_DIRS: &[&str] = &[
    ".git",
    ".hg",
    ".svn",
    "node_modules",
    "bower_components",
    "target",
    "dist",
    "build",
    ".venv",
    "venv",
    "vendor",
    "__pycache__",
    ".pytest_cache",
    ".mypy_cache",
    ".ruff_cache",
    ".tox",
    ".nox",
    ".next",
    ".nuxt",
    ".turbo",
    ".gradle",
    ".idea",
    ".cache",
    ".terraform",
    ".dart_tool",
    "obj",
    "Pods",
    "lcov-report",
    "htmlcov",
];

/// Bytes inspected for a NUL to decide a file is binary.
const BINARY_SNIFF: usize = 8 * 1024;

#[derive(Debug, Clone)]
pub struct Entry {
    /// Relative to the root, with `/` separators.
    pub rel: String,
    pub abs: PathBuf,
    pub size: u64,
}

#[derive(Debug, Default)]
pub struct Walk {
    pub entries: Vec<Entry>,
    pub skipped: SkippedFiles,
    pub warnings: Vec<String>,
}

/// Lists the regular files under `root`, sorted by relative path.
///
/// `root` must already be canonical.
pub fn walk(root: &Path) -> Walk {
    let mut out = Walk::default();
    let walker = WalkBuilder::new(root)
        .hidden(false)
        .parents(false)
        .git_global(false)
        .git_ignore(true)
        .git_exclude(true)
        .ignore(true)
        .require_git(false)
        .follow_links(false)
        .filter_entry(|entry| {
            let is_dir = entry.file_type().is_some_and(|t| t.is_dir());
            !(is_dir
                && entry.depth() > 0
                && SKIPPED_DIRS.contains(&entry.file_name().to_string_lossy().as_ref()))
        })
        .build();

    for result in walker {
        let entry = match result {
            Ok(entry) => entry,
            Err(err) => {
                out.warnings.push(format!("walk: {err}"));
                continue;
            }
        };
        let Some(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_symlink() {
            out.skipped.symlink += 1;
            continue;
        }
        if !file_type.is_file() {
            continue;
        }
        let Some(rel) = relative(root, entry.path()) else {
            out.skipped.outside_root += 1;
            continue;
        };
        let size = match entry.metadata() {
            Ok(meta) => meta.len(),
            Err(err) => {
                out.skipped.unreadable += 1;
                out.warnings.push(format!("{rel}: {err}"));
                continue;
            }
        };
        out.entries.push(Entry {
            rel,
            abs: entry.into_path(),
            size,
        });
    }
    out.entries.sort_by(|a, b| a.rel.cmp(&b.rel));
    out
}

/// `path` relative to `root`, with `/` separators, or `None` if it is not
/// under `root`.
pub fn relative(root: &Path, path: &Path) -> Option<String> {
    let rel = path.strip_prefix(root).ok()?;
    let parts: Vec<_> = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    if parts.is_empty() || parts.iter().any(|p| p == "..") {
        return None;
    }
    Some(parts.join("/"))
}

#[derive(Debug)]
pub enum ReadOutcome {
    Text(String),
    TooLarge,
    Binary,
    Symlink,
    OutsideRoot,
    Unreadable(String),
}

/// Reads a file if it is a regular, non-binary file of at most `max_size`
/// bytes whose real path is inside `root`. Never follows a final symlink.
pub fn read_confined(root: &Path, path: &Path, max_size: u64) -> ReadOutcome {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => return ReadOutcome::Symlink,
        Ok(meta) if !meta.is_file() => return ReadOutcome::Unreadable("not a regular file".into()),
        Ok(meta) if meta.len() > max_size => return ReadOutcome::TooLarge,
        Ok(_) => {}
        Err(err) => return ReadOutcome::Unreadable(err.to_string()),
    }
    match std::fs::canonicalize(path) {
        Ok(real) if real.starts_with(root) => {}
        Ok(_) => return ReadOutcome::OutsideRoot,
        Err(err) => return ReadOutcome::Unreadable(err.to_string()),
    }
    let file = match File::open(path) {
        Ok(file) => file,
        Err(err) => return ReadOutcome::Unreadable(err.to_string()),
    };
    // Read one byte past the limit, in case the file grew since the stat.
    let mut bytes = Vec::new();
    if let Err(err) = file.take(max_size + 1).read_to_end(&mut bytes) {
        return ReadOutcome::Unreadable(err.to_string());
    }
    if bytes.len() as u64 > max_size {
        return ReadOutcome::TooLarge;
    }
    if bytes[..bytes.len().min(BINARY_SNIFF)].contains(&0) {
        return ReadOutcome::Binary;
    }
    ReadOutcome::Text(String::from_utf8_lossy(&bytes).into_owned())
}

/// Reads raw bytes with the same confinement, for coverage reports.
pub fn read_bytes_confined(root: &Path, path: &Path, max_size: u64) -> Result<Vec<u8>, String> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => return Err("is a symlink".into()),
        Ok(meta) if !meta.is_file() => return Err("not a regular file".into()),
        Ok(meta) if meta.len() > max_size => {
            return Err(format!("larger than {max_size} bytes"));
        }
        Ok(_) => {}
        Err(err) => return Err(err.to_string()),
    }
    match std::fs::canonicalize(path) {
        Ok(real) if real.starts_with(root) => {}
        Ok(_) => return Err("resolves outside the root".into()),
        Err(err) => return Err(err.to_string()),
    }
    read_limited(path, max_size)
}

/// Reads at most `max_size` bytes, failing if the file is larger.
pub fn read_limited(path: &Path, max_size: u64) -> Result<Vec<u8>, String> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    file.take(max_size + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > max_size {
        return Err(format!("larger than {max_size} bytes"));
    }
    Ok(bytes)
}
