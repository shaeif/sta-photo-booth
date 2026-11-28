//! Stored file names: what TouchDesigner sends, made safe to use as the last
//! segment of an object key and as a download file name, and unique within a
//! session. The stored name (as recorded in the session's `files`) is the
//! single source of truth: objects live at `{uuid}/{stored name}`.

use std::collections::HashSet;

/// Where a session's file lives in the bucket: `{uuid}/{stored name}`.
pub fn object_key(uuid: &str, stored_name: &str) -> String {
    format!("{uuid}/{stored_name}")
}

/// Longest stored name, in characters (extension included).
const MAX_CHARS: usize = 200;
/// Used when nothing usable is left of the original name.
const FALLBACK: &str = "file";

/// Replaces path separators, control characters and characters Windows
/// forbids in file names with `_`; trims surrounding whitespace and leading
/// dots (no hidden files, no `..`); shortens over-long names, keeping the
/// extension.
pub fn sanitise(original: &str) -> String {
    let replaced: String = original
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '/' | '\\' | '<' | '>' | ':' | '"' | '|' | '?' | '*') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = replaced.trim().trim_start_matches('.').trim();
    if trimmed.is_empty() {
        return FALLBACK.to_string();
    }
    truncate(trimmed)
}

fn truncate(name: &str) -> String {
    if name.chars().count() <= MAX_CHARS {
        return name.to_string();
    }
    let (stem, ext) = split_extension(name);
    let ext_chars = ext.chars().count();
    if ext_chars >= MAX_CHARS / 2 {
        return name.chars().take(MAX_CHARS).collect();
    }
    let stem: String = stem.chars().take(MAX_CHARS - ext_chars).collect();
    format!("{stem}{ext}")
}

/// `"clip.mp4"` → `("clip", ".mp4")`; `"README"` → `("README", "")`.
fn split_extension(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(i) if i > 0 => name.split_at(i),
        _ => (name, ""),
    }
}

/// Hands out names unique within one upload (compared case-insensitively, so
/// they stay distinct on any phone's file system): `clip.mp4`, then
/// `clip (2).mp4`, `clip (3).mp4`, ...
#[derive(Default)]
pub struct UniqueNames {
    taken: HashSet<String>,
}

impl UniqueNames {
    pub fn claim(&mut self, name: String) -> String {
        let mut candidate = name.clone();
        let (stem, ext) = split_extension(&name);
        let mut n = 2;
        while !self.taken.insert(candidate.to_lowercase()) {
            candidate = format!("{stem} ({n}){ext}");
            n += 1;
        }
        candidate
    }
}
