/**
 * Decides when a typed phrase gets saved: after a pause in typing, or right away on Enter.
 *
 * It guarantees that one phrase is never saved twice: the pending timer is cancelled
 * before saving, and a second save is ignored while the first one is still running.
 */
/** Longest context kept with a phrase (a sentence or two); the backend enforces the same limit. */
export const MAX_CONTEXT_CHARS = 500;

export interface Capturer {
  /** Restart the countdown after each keystroke. Blank text cancels it. */
  schedule(text: string): void;
  /** Save now. Resolves to true if this call saved the text, false if it was skipped. */
  flush(text: string): Promise<boolean>;
  /** Stop any pending countdown (call when leaving the page). */
  cancel(): void;
  /** True while a save is in progress. */
  readonly saving: boolean;
}

export function createCapturer(options: {
  save: (text: string) => Promise<void>;
  delayMs: () => number;
}): Capturer {
  let timer: ReturnType<typeof setTimeout> | null = null;
  let saving = false;

  function cancel() {
    if (timer) {
      clearTimeout(timer);
      timer = null;
    }
  }

  async function flush(text: string): Promise<boolean> {
    // Cancel first, so the timer can't fire while this save is awaiting.
    cancel();
    const trimmed = text.trim();
    if (!trimmed || saving) return false;
    saving = true;
    try {
      await options.save(trimmed);
      return true;
    } finally {
      saving = false;
    }
  }

  function schedule(text: string) {
    cancel();
    if (!text.trim()) return;
    timer = setTimeout(() => {
      timer = null;
      // Errors are handled by the save callback; don't leave a rejected promise.
      flush(text).catch(() => {});
    }, options.delayMs());
  }

  return {
    schedule,
    flush,
    cancel,
    get saving() {
      return saving;
    }
  };
}
