/** Helpers for spaced review: grade buttons, interval labels and the order of the queue. */

export type Grade = 0 | 1 | 2 | 3;

/** In the order the backend expects (0–3), with the key that picks each one. */
export const GRADES: { grade: Grade; label: string; key: string }[] = [
  { grade: 0, label: "Again", key: "1" },
  { grade: 1, label: "Hard", key: "2" },
  { grade: 2, label: "Good", key: "3" },
  { grade: 3, label: "Easy", key: "4" }
];

/** The grade a key picks ("1"–"4"), or null for any other key. */
export function gradeForKey(key: string): Grade | null {
  return GRADES.find((g) => g.key === key)?.grade ?? null;
}

/** A short label for a wait: "today", "1 day", "6 days", "2 months", "1.5 years". */
export function formatInterval(days: number): string {
  if (days <= 0) return "today";
  if (days === 1) return "1 day";
  if (days < 30) return `${days} days`;
  if (days < 365) {
    const months = Math.round(days / 30);
    return months === 1 ? "1 month" : `${months} months`;
  }
  const years = Math.round((days / 365) * 10) / 10;
  return years === 1 ? "1 year" : `${years} years`;
}

/**
 * The queue after grading its first card. A card graded Again is still due today, so it
 * goes to the end to be seen again in this sitting; any other grade removes it.
 */
export function afterGrade<T>(queue: readonly T[], grade: Grade): T[] {
  if (queue.length === 0) return [];
  const [current, ...rest] = queue;
  return grade === 0 ? [...rest, current] : rest;
}
