<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  import { goto } from "$app/navigation";
  import { page } from "$app/state";
  import { fly, fade } from "svelte/transition";
  import { error as logError } from "@tauri-apps/plugin-log";
  import { appSettings, activeApiKey } from "$lib/settings.svelte";
  import { EXPLAIN_LANGUAGES, languageName, mostCommonLanguage, moveItem, shuffled } from "$lib/review";
  import SpacedReview from "$lib/SpacedReview.svelte";

  type Translation = { id: number; language_code: string; translated_text: string };
  type ReviewPhrase = { id: number; phrase: string; translation_error: string | null; context: string | null; translations: Translation[] };
  type StudyGuide = {
    phrase_tips: { phrase: string; ways_to_use: string[] }[];
    study_topics: { title: string; description: string; related_phrases: string[] }[];
  };
  type StudyGuideResponse = { guide: StudyGuide; provider: string; created_at: string };

  let tab: "reading" | "cards" | "spaced" | "guide" = $state("reading");
  let phrases: ReviewPhrase[] = $state([]);
  let loadError = $state("");

  // Reading: drag-and-drop reordering, saved after each move.
  let dragFrom: number | null = $state(null);
  let saveError = $state("");

  // Cards
  let deck: ReviewPhrase[] = $state([]);
  let cardIndex = $state(0);
  let flipped = $state(false);

  // Study guide
  let guide: StudyGuideResponse | null = $state(null);
  let explainLang = $state("ES");
  let generating = $state(false);
  let guideError = $state("");

  // "/review?scope=all" is today's spaced review across every session; otherwise one session.
  const allSessions = page.url.searchParams.get("scope") === "all";
  const session = appSettings.activeSession;
  const providerName = $derived(appSettings.translationProvider === "claude" ? "Claude" : "Gemini");

  onMount(async () => {
    if (allSessions) return;
    if (!session) {
      goto("/");
      return;
    }
    try {
      phrases = await invoke("get_review_phrases", { sessionId: session.id });
      deck = phrases.slice();
      explainLang = mostCommonLanguage(phrases);
      guide = await invoke("get_study_guide", { sessionId: session.id });
    } catch (err) {
      loadError = `Could not load the session: ${err}`;
      logError(loadError);
    }
  });

  function translationOf(p: ReviewPhrase): string | null {
    return p.translations[0]?.translated_text ?? null;
  }

  async function applyOrder(next: ReviewPhrase[]) {
    if (!session) return;
    const previous = phrases;
    phrases = next;
    saveError = "";
    try {
      await invoke("reorder_phrases", { sessionId: session.id, orderedIds: next.map((p) => p.id) });
    } catch (err) {
      phrases = previous;
      saveError = `Could not save the new order: ${err}`;
      logError(saveError);
    }
  }

  function move(from: number, to: number) {
    if (to < 0 || to >= phrases.length) return;
    applyOrder(moveItem(phrases, from, to));
  }

  function onDragStart(event: DragEvent, index: number) {
    dragFrom = index;
    event.dataTransfer?.setData("text/plain", String(index));
    if (event.dataTransfer) event.dataTransfer.effectAllowed = "move";
  }

  function onDrop(event: DragEvent, index: number) {
    event.preventDefault();
    if (dragFrom !== null) move(dragFrom, index);
    dragFrom = null;
  }

  // Cards
  function startCards(shuffle: boolean) {
    deck = shuffle ? shuffled(phrases) : phrases.slice();
    cardIndex = 0;
    flipped = false;
  }

  function nextCard(step: number) {
    if (deck.length === 0) return;
    cardIndex = (cardIndex + step + deck.length) % deck.length;
    flipped = false;
  }

  function onKeyDown(event: KeyboardEvent) {
    if (tab !== "cards" || deck.length === 0) return;
    const target = event.target as HTMLElement | null;
    if (target && ["INPUT", "SELECT", "TEXTAREA"].includes(target.tagName)) return;
    if (event.key === "ArrowRight") nextCard(1);
    else if (event.key === "ArrowLeft") nextCard(-1);
    else if (event.key === " ") {
      event.preventDefault();
      flipped = !flipped;
    }
  }

  // Study guide
  async function generateGuide() {
    if (!session) return;
    generating = true;
    guideError = "";
    try {
      guide = await invoke("generate_study_guide", {
        sessionId: session.id,
        explainLanguage: languageName(explainLang),
        provider: appSettings.translationProvider,
        apiKey: activeApiKey()
      });
    } catch (err) {
      guideError = String(err);
    } finally {
      generating = false;
    }
  }
</script>

<svelte:window onkeydown={onKeyDown} />

<main class="container" in:fly={{ y: 30, duration: 400 }} out:fade={{ duration: 200 }}>
  {#if allSessions}
    <nav class="navbar">
      <button class="back-btn" onclick={() => goto("/")}>&larr; Home</button>
      <h2 class="session-title">Today's review</h2>
    </nav>
    <p class="subtitle">Phrases due from every session</p>
    <SpacedReview sessionId={null} />
  {:else if session}
    <nav class="navbar">
      <button class="back-btn" onclick={() => goto("/")}>&larr; Home</button>
      <h2 class="session-title">{session.name}</h2>
      <button type="button" onclick={() => goto("/capture")}>Keep capturing</button>
    </nav>

    <p class="subtitle">Session finished · {phrases.length} phrase{phrases.length === 1 ? "" : "s"}</p>

    <div class="tabs" role="tablist">
      <button role="tab" class:active={tab === "reading"} aria-selected={tab === "reading"} onclick={() => (tab = "reading")}>Reading</button>
      <button role="tab" class:active={tab === "cards"} aria-selected={tab === "cards"} onclick={() => { tab = "cards"; startCards(false); }}>Cards</button>
      <button role="tab" class:active={tab === "spaced"} aria-selected={tab === "spaced"} onclick={() => (tab = "spaced")}>Spaced review</button>
      <button role="tab" class:active={tab === "guide"} aria-selected={tab === "guide"} onclick={() => (tab = "guide")}>Study guide</button>
    </div>

    {#if loadError}
      <p class="error">{loadError}</p>
    {:else if phrases.length === 0}
      <p class="muted">This session has no phrases yet.</p>
    {:else if tab === "reading"}
      <p class="muted hint">Drag phrases (or use the arrows) to arrange them for your next read. The order is saved.</p>
      {#if saveError}<p class="error">{saveError}</p>{/if}
      <ol class="reading-list">
        {#each phrases as p, i (p.id)}
          <li
            class="reading-item"
            class:dragging={dragFrom === i}
            draggable="true"
            ondragstart={(e) => onDragStart(e, i)}
            ondragover={(e) => e.preventDefault()}
            ondrop={(e) => onDrop(e, i)}
            ondragend={() => (dragFrom = null)}
          >
            <span class="handle" aria-hidden="true">⋮⋮</span>
            <div class="reading-text">
              <strong>{p.phrase}</strong>
              {#if p.context}<span class="context">“{p.context}”</span>{/if}
              {#if translationOf(p)}
                <span class="translation">{translationOf(p)}</span>
              {:else if p.translation_error}
                <span class="error small">Not translated: {p.translation_error}</span>
              {/if}
            </div>
            <div class="move-buttons">
              <button type="button" aria-label="Move up" disabled={i === 0} onclick={() => move(i, i - 1)}>↑</button>
              <button type="button" aria-label="Move down" disabled={i === phrases.length - 1} onclick={() => move(i, i + 1)}>↓</button>
            </div>
          </li>
        {/each}
      </ol>
    {:else if tab === "spaced"}
      <SpacedReview sessionId={session.id} />
    {:else if tab === "cards"}
      <div class="cards">
        <div class="card-controls">
          <button type="button" onclick={() => startCards(false)}>In order</button>
          <button type="button" onclick={() => startCards(true)}>Shuffle</button>
        </div>
        {#if deck.length > 0}
          {@const card = deck[cardIndex]}
          <button type="button" class="card" class:flipped onclick={() => (flipped = !flipped)} aria-label="Flip card">
            {#if !flipped}
              <span class="card-front">{card.phrase}</span>
            {:else}
              <span class="card-back">{translationOf(card) ?? "No translation yet"}</span>
              <small class="card-original">{card.phrase}</small>
              {#if card.context}<small class="card-context">“{card.context}”</small>{/if}
            {/if}
          </button>
          <div class="card-nav">
            <button type="button" onclick={() => nextCard(-1)}>&larr; Previous</button>
            <span class="muted">{cardIndex + 1} / {deck.length}</span>
            <button type="button" onclick={() => nextCard(1)}>Next &rarr;</button>
          </div>
          <p class="muted hint">Click the card or press Space to flip · ← → to move</p>
        {/if}
      </div>
    {:else}
      <div class="guide">
        <div class="guide-controls">
          <label for="explain-lang">Explain in:</label>
          <select id="explain-lang" bind:value={explainLang}>
            {#each EXPLAIN_LANGUAGES as l}
              <option value={l.code}>{l.name}</option>
            {/each}
          </select>
          <button type="button" onclick={generateGuide} disabled={generating}>
            {generating ? "Generating…" : guide ? "Regenerate" : "Generate study guide"}
          </button>
        </div>
        <p class="muted hint">Uses {providerName}. Each generation costs a small amount on your API account.</p>
        {#if guideError}<p class="error">{guideError}</p>{/if}

        {#if guide}
          <p class="muted small">Generated with {guide.provider === "claude" ? "Claude" : "Gemini"} · {guide.created_at}</p>

          <h3>Study topics</h3>
          <div class="topics">
            {#each guide.guide.study_topics as topic}
              <section class="topic">
                <h4>{topic.title}</h4>
                <p>{topic.description}</p>
                {#if topic.related_phrases.length}
                  <div class="chips">
                    {#each topic.related_phrases as rp}<span class="chip">{rp}</span>{/each}
                  </div>
                {/if}
              </section>
            {/each}
          </div>

          <h3>Ways to use each phrase</h3>
          <div class="tips">
            {#each guide.guide.phrase_tips as tip}
              <section class="tip">
                <strong>{tip.phrase}</strong>
                <ul>
                  {#each tip.ways_to_use as way}<li>{way}</li>{/each}
                </ul>
              </section>
            {/each}
          </div>
        {:else if !generating}
          <p class="muted">No study guide yet. Generate one to get study topics and ideas for using your phrases.</p>
        {/if}
      </div>
    {/if}
  {/if}
</main>

<style>
.container {
  margin: 0;
  padding: 5vh 16px 40px;
  display: flex;
  flex-direction: column;
  align-items: center;
  min-height: 100vh;
}
.navbar {
  display: flex;
  justify-content: space-between;
  align-items: center;
  gap: 12px;
  width: 100%;
  max-width: 800px;
}
.session-title { flex-grow: 1; margin: 0; text-align: center; }
.subtitle { margin: 6px 0 20px; color: var(--text-muted); }
.tabs { display: flex; gap: 8px; margin-bottom: 20px; flex-wrap: wrap; justify-content: center; }
.tabs button.active {
  border-color: var(--purple-highlight);
  color: var(--purple-highlight);
}
.muted { color: var(--text-muted); }
.hint { font-size: 0.9em; text-align: center; }
.small { font-size: 0.85em; }
.error { color: #f87171; }

.reading-list { list-style: none; padding: 0; width: 100%; max-width: 640px; margin: 0; }
.reading-item {
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 12px 14px;
  margin-bottom: 10px;
  border-radius: 12px;
  border: 1px solid var(--purple-border);
  background: var(--purple-panel);
  cursor: grab;
}
.reading-item.dragging { opacity: 0.4; }
.handle { color: var(--text-muted); user-select: none; }
.reading-text { display: flex; flex-direction: column; gap: 4px; flex-grow: 1; text-align: left; }
.translation { color: var(--text-bright); opacity: 0.85; }
.move-buttons { display: flex; flex-direction: column; gap: 4px; }
.move-buttons button { padding: 2px 10px; }

.cards { display: flex; flex-direction: column; align-items: center; gap: 16px; width: 100%; max-width: 560px; }
.card-controls, .card-nav { display: flex; gap: 12px; align-items: center; }
.card {
  width: 100%;
  min-height: 220px;
  padding: 24px;
  border-radius: 16px;
  border: 1px solid var(--purple-border);
  background: var(--purple-panel);
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 12px;
  font-size: 1.5em;
}
.card.flipped { border-color: var(--purple-highlight); }
.card-back { color: var(--purple-highlight); }
.card-original { font-size: 0.55em; color: var(--text-muted); }
.card-context { font-size: 0.5em; font-style: italic; color: var(--text-muted); max-width: 90%; }
.context { font-size: 0.85em; font-style: italic; color: var(--text-muted); }

.guide { width: 100%; max-width: 720px; display: flex; flex-direction: column; gap: 8px; }
.guide-controls { display: flex; gap: 10px; align-items: center; justify-content: center; flex-wrap: wrap; }
.guide h3 { margin: 20px 0 8px; }
.topics, .tips { display: flex; flex-direction: column; gap: 12px; }
.topic, .tip {
  padding: 14px 16px;
  border-radius: 12px;
  border: 1px solid var(--purple-border);
  background: var(--purple-panel);
  text-align: left;
}
.topic h4 { margin: 0 0 6px; color: var(--purple-highlight); }
.topic p { margin: 0; }
.tip ul { margin: 8px 0 0; padding-left: 20px; }
.tip li { margin-bottom: 4px; }
.chips { display: flex; flex-wrap: wrap; gap: 6px; margin-top: 10px; }
.chip {
  font-size: 0.8em;
  padding: 2px 8px;
  border-radius: 999px;
  background: rgba(199, 125, 255, 0.12);
  color: var(--purple-highlight);
}
</style>
