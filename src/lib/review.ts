/** Helpers for the review screen: reordering, shuffling cards, and the explanation language. */

/** Returns a copy of `items` with the item at `from` moved to `to`. Out-of-range moves return a copy unchanged. */
export function moveItem<T>(items: readonly T[], from: number, to: number): T[] {
  const copy = items.slice();
  if (from < 0 || from >= copy.length || to < 0 || to >= copy.length || from === to) return copy;
  const [item] = copy.splice(from, 1);
  copy.splice(to, 0, item);
  return copy;
}

/** Returns a shuffled copy (Fisher–Yates). `random` is injectable for tests. */
export function shuffled<T>(items: readonly T[], random: () => number = Math.random): T[] {
  const copy = items.slice();
  for (let i = copy.length - 1; i > 0; i--) {
    const j = Math.floor(random() * (i + 1));
    [copy[i], copy[j]] = [copy[j], copy[i]];
  }
  return copy;
}

export const EXPLAIN_LANGUAGES: { code: string; name: string }[] = [
  { code: "ES", name: "Spanish" },
  { code: "EN", name: "English" },
  { code: "FR", name: "French" },
  { code: "IT", name: "Italian" },
  { code: "PT", name: "Portuguese" }
];

/** "EN-US" → "EN", "pt-br" → "PT". */
export function baseLanguage(code: string): string {
  return code.split("-")[0].toUpperCase();
}

export function languageName(code: string): string {
  const base = baseLanguage(code);
  return EXPLAIN_LANGUAGES.find((l) => l.code === base)?.name ?? "English";
}

/**
 * The language the learner reads translations in: the most common translation language
 * among the phrases, as a base code. Falls back to Spanish when there are no translations.
 */
export function mostCommonLanguage(phrases: { translations: { language_code: string }[] }[]): string {
  const counts = new Map<string, number>();
  for (const p of phrases) {
    for (const t of p.translations) {
      const base = baseLanguage(t.language_code);
      counts.set(base, (counts.get(base) ?? 0) + 1);
    }
  }
  let best = "ES";
  let bestCount = 0;
  for (const [code, count] of counts) {
    if (count > bestCount && EXPLAIN_LANGUAGES.some((l) => l.code === code)) {
      best = code;
      bestCount = count;
    }
  }
  return best;
}
