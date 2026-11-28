//! The shared full-name rule (also enforced by the web app in
//! `frontend/src/app/name-entry/full-name.ts` — keep the two in step):
//! trimmed; 1–60 characters; Unicode letters (any script), combining marks,
//! spaces, hyphens and apostrophes (ASCII `'` or the typographic `’` that
//! iPad smart punctuation inserts). Anything else is rejected.

use std::sync::LazyLock;

use regex::Regex;

pub const MAX_CHARS: usize = 60;

static ALLOWED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[\p{L}\p{M} '\u{2019}-]+$").expect("valid regex"));

/// Returns the trimmed name if it satisfies the rule.
pub fn parse(raw: &str) -> Option<String> {
    let name = raw.trim();
    let len = name.chars().count();
    if (1..=MAX_CHARS).contains(&len) && ALLOWED.is_match(name) {
        Some(name.to_owned())
    } else {
        None
    }
}
