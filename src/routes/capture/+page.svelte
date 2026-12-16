<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { onMount, onDestroy } from "svelte";
  import { appSettings, activeApiKey } from "$lib/settings.svelte";
  import { createCapturer } from "$lib/capture";
  import { goto } from "$app/navigation";
  import { fly, fade } from "svelte/transition";
  import { error as logError, info } from "@tauri-apps/plugin-log";

  type Translation = { id: number, phrase_id: number, language_code: string, translated_text: string, created_at: string };
  type PhraseWithTranslations = { id: number, session_id: number, phrase: string, created_at: string, translation_error: string | null, translations: Translation[] };

  let phrase = $state("");
  let savedPhrases: Array<PhraseWithTranslations> = $state([]);
  let unlisten: () => void;
  
  let sourceLang = $state("ES");
  let targetLang = $state("EN-US");
  // Languages are remembered per session; this is set once they are loaded, so the
  // defaults above are never saved over the session's own languages.
  let savedLangs: string | null = $state(null);

  async function loadLanguages(sessionId: number) {
    try {
      const langs: { source_lang: string; target_lang: string } = await invoke("get_session_languages", { sessionId });
      sourceLang = langs.source_lang;
      targetLang = langs.target_lang;
    } catch (err) {
      logError(`Failed to load session languages: ${err}`);
    }
    savedLangs = `${sourceLang}|${targetLang}`;
  }

  $effect(() => {
    const current = `${sourceLang}|${targetLang}`;
    const session = appSettings.activeSession;
    if (savedLangs === null || !session || current === savedLangs) return;
    savedLangs = current;
    invoke("set_session_languages", { sessionId: session.id, sourceLang, targetLang })
      .catch((err) => logError(`Failed to save session languages: ${err}`));
  });

  onMount(async () => {
    if (!appSettings.activeSession) {
      goto('/');
    } else {
      // Remember this session for "Continue With the Last Session".
      invoke("set_last_session", { sessionId: appSettings.activeSession.id })
        .catch((err) => logError(`Failed to save last session: ${err}`));
      await Promise.all([loadLanguages(appSettings.activeSession.id), loadPhrases()]);
      unlisten = await listen('translations-ready', () => {
        loadPhrases();
      });
    }
  });

  onDestroy(() => {
    if (unlisten) unlisten();
    // Without this, a pending countdown would still save after leaving the page.
    capturer.cancel();
  });

  async function loadPhrases() {
    if (!appSettings.activeSession) return;
    try {
      savedPhrases = await invoke("get_phrases", { sessionId: appSettings.activeSession.id });
    } catch (err) {
      logError(`Failed to load phrases: ${err}`);
      console.error("Failed to load phrases:", err);
    }
  }

  const capturer = createCapturer({
    delayMs: () => appSettings.captureDelaySeconds * 1000,
    save: async (text) => {
      if (!appSettings.activeSession) return;
      try {
        await invoke("save_phrase", {
          sessionId: appSettings.activeSession.id,
          phrase: text,
          sourceLang,
          targetLang,
          provider: appSettings.translationProvider,
          apiKey: activeApiKey()
        });
        info(`Successfully captured phrase`);
        // Clear the input only if the user hasn't started typing something new meanwhile.
        if (phrase.trim() === text) phrase = "";
        await loadPhrases();
      } catch (err) {
        logError(`Failed to save phrase: ${err}`);
        console.error("Failed to save phrase:", err);
      }
    }
  });

  function handleKeyDown(event: KeyboardEvent) {
    if (event.key === 'Enter') {
      event.preventDefault();
      capturer.flush(phrase);
    }
  }

  function handleTyping() {
    capturer.schedule(phrase);
  }

  const providerName = $derived(appSettings.translationProvider === "claude" ? "Claude" : "Gemini");
  const missingKey = $derived(!activeApiKey().trim());
  let retrying: Set<number> = $state(new Set());

  async function retryTranslation(phraseId: number) {
    retrying = new Set(retrying).add(phraseId);
    try {
      await invoke("retry_translation", {
        phraseId,
        sourceLang,
        targetLang,
        provider: appSettings.translationProvider,
        apiKey: activeApiKey()
      });
      await loadPhrases();
    } catch (err) {
      logError(`Failed to retry translation: ${err}`);
    } finally {
      const next = new Set(retrying);
      next.delete(phraseId);
      retrying = next;
    }
  }

  // Editing and deleting phrases
  let editingId: number | null = $state(null);
  let editText = $state("");
  let confirmDeleteId: number | null = $state(null);
  let actionError = $state("");

  function startEdit(sp: PhraseWithTranslations) {
    editingId = sp.id;
    editText = sp.phrase;
    confirmDeleteId = null;
    actionError = "";
  }

  function cancelEdit() {
    editingId = null;
    editText = "";
  }

  async function saveEdit(sp: PhraseWithTranslations) {
    const text = editText.trim();
    if (!text) return;
    if (text === sp.phrase) {
      cancelEdit();
      return;
    }
    try {
      // The phrase is translated again with the current languages and provider.
      await invoke("update_phrase", {
        phraseId: sp.id,
        text,
        sourceLang,
        targetLang,
        provider: appSettings.translationProvider,
        apiKey: activeApiKey()
      });
      cancelEdit();
      await loadPhrases();
    } catch (err) {
      actionError = `Could not save the change: ${err}`;
      logError(actionError);
    }
  }

  function handleEditKeyDown(event: KeyboardEvent, sp: PhraseWithTranslations) {
    if (event.key === "Enter") {
      event.preventDefault();
      saveEdit(sp);
    } else if (event.key === "Escape") {
      cancelEdit();
    }
  }

  async function deletePhrase(phraseId: number) {
    try {
      await invoke("delete_phrase", { phraseId });
      confirmDeleteId = null;
      await loadPhrases();
    } catch (err) {
      actionError = `Could not delete the phrase: ${err}`;
      logError(actionError);
    }
  }

  /** Focuses an element when it appears (the inline edit field). */
  function autofocus(node: HTMLInputElement) {
    node.focus();
    node.select();
  }

  async function finishSession() {
    if (!appSettings.activeSession) return;
    // Save what is still in the input before leaving.
    if (phrase.trim()) await capturer.flush(phrase);
    capturer.cancel();
    try {
      await invoke("finish_session", { sessionId: appSettings.activeSession.id });
    } catch (err) {
      logError(`Failed to finish session: ${err}`);
    }
    goto('/review');
  }

  function goBack() {
    goto('/');
  }
</script>

<main class="container" in:fly={{ x: 50, duration: 400 }} out:fade={{ duration: 200 }}>
  {#if appSettings.activeSession}
    <nav class="navbar">
      <button class="back-btn" onclick={goBack}>&larr; Sessions</button>
      <h2 class="session-title">{appSettings.activeSession.name}</h2>
      <button type="button" class="finish-btn" onclick={finishSession}>Finish Session</button>
    </nav>

    {#if missingKey}
      <div class="key-warning" role="alert">
        No {providerName} API key is set, so phrases will be saved but not translated.
        <button type="button" onclick={() => goto('/settings')}>Open Settings</button>
      </div>
    {/if}

    <div class="lang-selector-row">
      <div class="lang-group">
        <label for="source-lang">From:</label>
        <select id="source-lang" bind:value={sourceLang}>
          <option value="ES">Spanish</option>
          <option value="EN">English</option>
          <option value="FR">French</option>
          <option value="IT">Italian</option>
          <option value="PT">Portuguese</option>
        </select>
      </div>
      <div class="lang-group" style="margin-left: 20px;">
        <label for="target-lang">To:</label>
        <select id="target-lang" bind:value={targetLang}>
          <option value="EN-US">English</option>
          <option value="ES">Spanish</option>
          <option value="FR">French</option>
          <option value="IT">Italian</option>
          <option value="PT-BR">Portuguese</option>
        </select>
      </div>
      <!-- Same setting as in Settings; saved automatically and used for new phrases and Retry. -->
      <div class="lang-group" style="margin-left: 20px;">
        <label for="provider-select">With:</label>
        <select id="provider-select" bind:value={appSettings.translationProvider}>
          <option value="claude">Claude</option>
          <option value="gemini">Gemini</option>
        </select>
      </div>
    </div>

    <div class="row" style="margin-top: 40px;">
      <input id="phrase-input" placeholder="Start typing a phrase..." bind:value={phrase} oninput={handleTyping} onkeydown={handleKeyDown} style="width: 400px; padding: 1em; font-size: 1.2em;" />
    </div>
    
    <div style="margin-top: 40px; text-align: left; max-width: 500px; margin-left: auto; margin-right: auto;">
      <h3 style="text-align: center;">Captured so far:</h3>
      {#if actionError}<p class="action-error" role="alert">{actionError}</p>{/if}
      {#if savedPhrases.length === 0}
        <p style="color: #666; text-align: center;">Waiting for input...</p>
      {:else}
        <ul style="list-style-type: none; padding: 0;">
          {#each savedPhrases as sp (sp.id)}
            <li class="phrase-item">
              {#if editingId === sp.id}
                <div class="edit-row">
                  <input
                    class="edit-input"
                    aria-label="Edit phrase"
                    bind:value={editText}
                    onkeydown={(e) => handleEditKeyDown(e, sp)}
                    use:autofocus
                  />
                  <button type="button" class="small-btn" onclick={() => saveEdit(sp)} disabled={!editText.trim()}>Save</button>
                  <button type="button" class="small-btn" onclick={cancelEdit}>Cancel</button>
                </div>
                <small class="edit-hint">Enter to save · Esc to cancel · It will be translated again</small>
              {:else}
                <div class="phrase-header">
                  <strong>{sp.phrase}</strong>
                  <div class="phrase-actions">
                    <small style="color: #888;">{sp.created_at}</small>
                    <button type="button" class="icon-btn" title="Edit phrase" aria-label="Edit phrase" onclick={() => startEdit(sp)}>✎</button>
                    <button type="button" class="icon-btn" title="Delete phrase" aria-label="Delete phrase" onclick={() => { confirmDeleteId = sp.id; editingId = null; }}>🗑</button>
                  </div>
                </div>
              {/if}
              {#if confirmDeleteId === sp.id}
                <div class="confirm-row" role="alert">
                  <span>Delete this phrase and its translation?</span>
                  <button type="button" class="small-btn danger" onclick={() => deletePhrase(sp.id)}>Delete</button>
                  <button type="button" class="small-btn" onclick={() => (confirmDeleteId = null)}>Cancel</button>
                </div>
              {/if}
              {#if sp.translations && sp.translations.length > 0}
                <div class="translations">
                  {#each sp.translations as t}
                    <div class="translation-line">
                      <span class="lang-badge">{t.language_code}</span> {t.translated_text}
                    </div>
                  {/each}
                </div>
              {:else if sp.translation_error && !retrying.has(sp.id)}
                <div class="translation-error" role="alert">
                  <span>⚠️ {sp.translation_error}</span>
                  <button type="button" class="retry-btn" onclick={() => retryTranslation(sp.id)}>Retry</button>
                </div>
              {:else}
                <div class="translating-text">Translating...</div>
              {/if}
            </li>
          {/each}
        </ul>
      {/if}
    </div>
  {/if}
</main>

<style>
.container {
  margin: 0;
  padding-top: 5vh;
  display: flex;
  flex-direction: column;
  align-items: center;
  text-align: center;
  min-height: 100vh;
}
.navbar {
  display: flex;
  justify-content: space-between;
  align-items: center;
  padding: 10px 20px;
  width: 100%;
  max-width: 800px;
  margin: 0 auto 40px auto;
}
.session-title { flex-grow: 1; margin: 0; }
.lang-selector-row { display: flex; flex-wrap: wrap; justify-content: center; gap: 20px; margin-top: 20px; }
.lang-group { display: flex; align-items: center; gap: 8px; }
.lang-group select { min-width: 120px; }
.row { display: flex; justify-content: center; }
.phrase-item {
  padding: 16px;
  border-bottom: 1px solid var(--purple-border);
  background: var(--purple-panel);
  margin-bottom: 12px;
  border-radius: 12px;
  box-shadow: 0 4px 14px rgba(0,0,0,0.2);
  backdrop-filter: blur(8px);
}
.translations {
  margin-top: 10px;
  padding-top: 10px;
  border-top: 1px solid rgba(255, 255, 255, 0.05);
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.translation-line {
  display: flex;
  align-items: center;
  font-size: 0.95em;
  color: var(--text-bright);
}
.lang-badge {
  background-color: rgba(199, 125, 255, 0.15);
  color: var(--purple-highlight);
  font-size: 0.75em;
  font-weight: 600;
  padding: 2px 8px;
  border-radius: 4px;
  margin-right: 12px;
  width: 40px;
  text-align: center;
  display: inline-block;
}
.translating-text {
  margin-top: 10px;
  font-size: 0.9em;
  color: var(--purple-highlight);
  font-style: italic;
  animation: pulse 1.5s infinite alternate;
}
.key-warning {
  max-width: 560px;
  margin: 0 auto 10px auto;
  padding: 10px 14px;
  border-radius: 10px;
  border: 1px solid rgba(251, 191, 36, 0.4);
  background: rgba(251, 191, 36, 0.1);
  color: #fbbf24;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  text-align: left;
}
.translation-error {
  margin-top: 10px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  font-size: 0.9em;
  color: #f87171;
}
.retry-btn {
  flex-shrink: 0;
  padding: 4px 12px;
  font-size: 0.9em;
}
.phrase-header { display: flex; justify-content: space-between; align-items: baseline; gap: 12px; }
.phrase-actions { display: flex; align-items: center; gap: 6px; flex-shrink: 0; }
.icon-btn {
  padding: 2px 6px;
  font-size: 0.9em;
  line-height: 1;
  background: transparent;
  border-color: transparent;
  box-shadow: none;
  opacity: 0.55;
}
.icon-btn:hover { opacity: 1; border-color: var(--purple-border); }
.edit-row { display: flex; gap: 8px; align-items: center; }
.edit-input { flex-grow: 1; padding: 0.5em 0.8em; }
.edit-hint { display: block; margin-top: 6px; color: var(--text-muted); }
.small-btn { padding: 4px 12px; font-size: 0.9em; flex-shrink: 0; }
.danger { border-color: rgba(248, 113, 113, 0.6); color: #f87171; }
.confirm-row {
  margin-top: 10px;
  display: flex;
  align-items: center;
  gap: 8px;
  font-size: 0.9em;
  color: #f87171;
}
.confirm-row span { flex-grow: 1; }
.action-error { color: #f87171; text-align: center; }
@keyframes pulse {
  from { opacity: 0.6; }
  to { opacity: 1; }
}
</style>
