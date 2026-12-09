/**
 * Skill scanning shared by the job detail panel. Mirrors the Rust
 * `text::contains_phrase` rules so a term only counts when it appears as a
 * whole word ("Go" must not match "algorithms", "Java" must not match
 * "JavaScript").
 */

const WORD_CHAR = /[\p{L}\p{N}_]/u;
const SIMPLE_TERM = /^[\p{L}\p{N}_\- ]+$/u;

function isWordChar(char: string | undefined): boolean {
  return char !== undefined && WORD_CHAR.test(char);
}

/** `text` must already be lowercased (callers batch that for long haystacks). */
function phraseInLowered(text: string, needle: string): boolean {
  const term = needle.trim().toLowerCase();
  if (!term) return false;

  // Terms with punctuation ("C++", "C#", ".NET") fall back to a plain search,
  // exactly like the backend does.
  if (!SIMPLE_TERM.test(term)) return text.includes(term);

  let start = 0;
  for (;;) {
    const index = text.indexOf(term, start);
    if (index < 0) return false;
    const before = index > 0 ? text[index - 1] : undefined;
    const after = text[index + term.length];
    if (!isWordChar(before) && !isWordChar(after)) return true;
    start = index + term.length;
  }
}

export function phraseIn(haystack: string, needle: string): boolean {
  return phraseInLowered(haystack.toLowerCase(), needle);
}

export interface RoleSkills {
  /** Catalog skills mentioned by the posting that are also on the resume. */
  matched: string[];
  /** Catalog skills mentioned by the posting that are absent from the resume. */
  gaps: string[];
}

/**
 * Splits the catalog terms found in a posting into "have" and "gap".
 * The catalog only holds canonical names; alias-only mentions ("golang" for
 * Go) are missed by design — same limitation as the score in the backend.
 *
 * Only call this for the row the user has open: descriptions are long and the
 * catalog has ~150 entries.
 */
export function roleSkills(
  job: { title: string; description?: string | null },
  catalog: readonly string[],
  profileSkills: readonly string[]
): RoleSkills {
  const haystack = `${job.title} ${job.description ?? ''}`.toLowerCase();
  const owned = new Set(
    profileSkills
      .map((skill) => skill.trim().toLowerCase())
      .filter(Boolean)
  );

  const matched: string[] = [];
  const gaps: string[] = [];
  for (const skill of catalog) {
    if (!skill.trim() || !phraseInLowered(haystack, skill)) continue;
    if (owned.has(skill.toLowerCase())) matched.push(skill);
    else gaps.push(skill);
  }

  gaps.sort((a, b) => a.localeCompare(b));
  return { matched, gaps };
}

/** Slices a list and tells the caller how many entries were left out. */
export function clip<T>(items: readonly T[], limit: number): { shown: T[]; hidden: number } {
  return { shown: items.slice(0, limit), hidden: Math.max(0, items.length - limit) };
}
