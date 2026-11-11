/**
 * The shared full-name rule (also enforced by the backend in
 * `backend/src/full_name.rs` — keep the two in step): trimmed; 1–60
 * characters; Unicode letters (any script), combining marks, spaces, hyphens
 * and apostrophes (ASCII ' or the typographic ’ that iPad smart punctuation
 * inserts). Anything else is rejected.
 */
export const FULL_NAME_MAX_CHARS = 60;

const ALLOWED = /^[\p{L}\p{M} '’-]+$/u;

export type FullNameCheck =
  | { valid: true; name: string }
  | { valid: false; problem: 'empty' | 'tooLong' | 'disallowed' };

export function checkFullName(raw: string): FullNameCheck {
  const name = raw.trim();
  // Count code points, like the backend does (not UTF-16 units).
  const length = [...name].length;
  if (length === 0) return { valid: false, problem: 'empty' };
  if (length > FULL_NAME_MAX_CHARS) return { valid: false, problem: 'tooLong' };
  if (!ALLOWED.test(name)) return { valid: false, problem: 'disallowed' };
  return { valid: true, name };
}
