<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  import { error as logError } from "@tauri-apps/plugin-log";
  import { afterGrade, formatInterval, gradeForKey, GRADES, type Grade } from "$lib/spaced";

  type Translation = { id: number; language_code: string; translated_text: string };
  type DueReview = {
    id: number;
    phrase: string;
    context: string | null;
    translations: Translation[];
    session_name: string;
    is_new: boolean;
    next_intervals: [number, number, number, number];
  };

  /** One session's phrases, or null for every session (then each card names its session). */
  let { sessionId }: { sessionId: number | null } = $props();

  let queue: DueReview[] = $state([]);
  let loading = $state(true);
  let error = $state("");
  let revealed = $state(false);
  let grading = $state(false);
  let reviewed = $state(0);

  const card = $derived(queue[0] ?? null);

  onMount(load);

  async function load() {
    loading = true;
    error = "";
    try {
      queue = await invoke("get_due_reviews", { sessionId, limit: null });
    } catch (err) {
      error = `Could not load the phrases to review: ${err}`;
      logError(error);
    } finally {
      loading = false;
    }
  }

  async function grade(g: Grade) {
    if (!card || !revealed || grading) return;
    grading = true;
    error = "";
    try {
      await invoke("grade_review", { phraseId: card.id, grade: g });
      queue = afterGrade(queue, g);
      reviewed += 1;
      revealed = false;
    } catch (err) {
      error = `Could not save the review: ${err}`;
      logError(error);
    } finally {
      grading = false;
    }
  }

  function onKeyDown(event: KeyboardEvent) {
    if (!card || event.repeat) return;
    const target = event.target as HTMLElement | null;
    if (target && ["INPUT", "SELECT", "TEXTAREA"].includes(target.tagName)) return;
    if (!revealed && (event.key === " " || event.key === "Enter")) {
      event.preventDefault();
      revealed = true;
      return;
    }
    const g = revealed ? gradeForKey(event.key) : null;
    if (g !== null) {
      event.preventDefault();
      grade(g);
    }
  }
</script>

<svelte:window onkeydown={onKeyDown} />

<div class="spaced">
  {#if loading}
    <p class="muted">Loading…</p>
  {:else if card}
    <p class="muted small">{queue.length} left{reviewed ? ` · ${reviewed} reviewed` : ""}</p>
    <div class="card" class:revealed>
      <div class="badges">
        {#if card.is_new}<span class="badge">New</span>{/if}
        {#if sessionId === null}<span class="badge session">{card.session_name}</span>{/if}
      </div>
      <span class="front">{card.phrase}</span>
      {#if revealed}
        <span class="answer">{card.translations[0]?.translated_text}</span>
        {#if card.context}<small class="context">“{card.context}”</small>{/if}
      {/if}
    </div>

    {#if !revealed}
      <button type="button" class="reveal" onclick={() => (revealed = true)}>Show answer</button>
      <p class="muted hint">Try to remember the meaning, then press Space</p>
    {:else}
      <div class="grades">
        {#each GRADES as g}
          <button type="button" class="grade grade-{g.grade}" disabled={grading} onclick={() => grade(g.grade)}>
            <span>{g.label}</span>
            <small>{formatInterval(card.next_intervals[g.grade])}</small>
          </button>
        {/each}
      </div>
      <p class="muted hint">Keys 1–4 · the time is when you will see it again</p>
    {/if}
  {:else if !error}
    <div class="done">
      <h3>{reviewed ? "Done for today!" : "Nothing to review today"}</h3>
      <p class="muted">
        {#if reviewed}
          You reviewed {reviewed} phrase{reviewed === 1 ? "" : "s"}. Come back tomorrow for the next ones.
        {:else}
          Phrases show up here once they are translated, and again on the day they are due.
        {/if}
      </p>
    </div>
  {/if}
  {#if error}<p class="error">{error}</p>{/if}
</div>

<style>
.spaced { display: flex; flex-direction: column; align-items: center; gap: 16px; width: 100%; max-width: 560px; }
.muted { color: var(--text-muted); margin: 0; }
.small { font-size: 0.85em; }
.hint { font-size: 0.9em; text-align: center; }
.error { color: #f87171; }
.card {
  width: 100%;
  min-height: 220px;
  padding: 24px;
  box-sizing: border-box;
  border-radius: 16px;
  border: 1px solid var(--purple-border);
  background: var(--purple-panel);
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 12px;
  position: relative;
  text-align: center;
}
.card.revealed { border-color: var(--purple-highlight); }
.badges { position: absolute; top: 12px; left: 12px; display: flex; gap: 6px; }
.badge {
  font-size: 0.75em;
  padding: 2px 8px;
  border-radius: 999px;
  background: rgba(199, 125, 255, 0.12);
  color: var(--purple-highlight);
}
.badge.session { color: var(--text-muted); }
.front { font-size: 1.5em; color: var(--text-bright); }
.answer { font-size: 1.3em; color: var(--purple-highlight); }
.context { font-style: italic; color: var(--text-muted); max-width: 90%; }
.reveal { min-width: 200px; }
.grades { display: grid; grid-template-columns: repeat(4, 1fr); gap: 10px; width: 100%; }
.grade { display: flex; flex-direction: column; align-items: center; gap: 2px; padding: 0.6em 0.4em; }
.grade small { font-weight: 400; opacity: 0.8; font-size: 0.8em; }
.grade-0 { background: linear-gradient(135deg, #b4436c 0%, #8c2f53 100%); }
.grade-1 { background: linear-gradient(135deg, #8a6bb0 0%, #6a4f8c 100%); }
.done { text-align: center; }
.done h3 { margin: 0 0 8px; }
</style>
