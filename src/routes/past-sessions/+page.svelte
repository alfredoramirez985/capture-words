<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  import { appSettings, type Session } from "$lib/settings.svelte";
  import { goto } from "$app/navigation";
  import { fly, fade } from "svelte/transition";
  import { error as logError } from "@tauri-apps/plugin-log";

  let savedSessions: Session[] = $state([]);

  onMount(async () => {
    await loadSessions();
  });

  async function loadSessions() {
    try {
      savedSessions = await invoke("get_sessions");
    } catch (err) {
      logError(`Failed to load sessions: ${err}`);
      console.error("Failed to load sessions:", err);
    }
  }

  async function toggleFavorite(session: Session, event: Event) {
    event.stopPropagation();
    try {
      const newState = !session.is_favorite;
      await invoke("toggle_favorite", { sessionId: session.id, isFavorite: newState });
      await loadSessions();
    } catch (err) {
      logError(`Failed to toggle favorite: ${err}`);
      console.error("Failed to toggle favorite:", err);
    }
  }

  function reviewSession(session: Session, event: Event) {
    event.stopPropagation();
    appSettings.activeSession = session;
    goto('/review');
  }

  // Editing and deleting sessions
  let editingId: number | null = $state(null);
  let editName = $state("");
  let editDescription = $state("");
  let confirmDeleteId: number | null = $state(null);
  let actionError = $state("");

  function startEdit(session: Session, event: Event) {
    event.stopPropagation();
    editingId = session.id;
    editName = session.name;
    editDescription = session.description ?? "";
    confirmDeleteId = null;
    actionError = "";
  }

  function askDelete(session: Session, event: Event) {
    event.stopPropagation();
    confirmDeleteId = session.id;
    editingId = null;
    actionError = "";
  }

  async function saveEdit(session: Session) {
    const name = editName.trim();
    if (!name) return;
    const description = editDescription.trim() || null;
    try {
      await invoke("update_session", { sessionId: session.id, name, description });
      if (appSettings.activeSession?.id === session.id) {
        appSettings.activeSession = { ...appSettings.activeSession, name, description };
      }
      editingId = null;
      await loadSessions();
    } catch (err) {
      actionError = `Could not save the session: ${err}`;
      logError(actionError);
    }
  }

  function handleEditKeyDown(event: KeyboardEvent, session: Session) {
    if (event.key === "Enter") {
      event.preventDefault();
      saveEdit(session);
    } else if (event.key === "Escape") {
      editingId = null;
    }
  }

  async function deleteSession(session: Session) {
    try {
      await invoke("delete_session", { sessionId: session.id });
      if (appSettings.activeSession?.id === session.id) appSettings.activeSession = null;
      confirmDeleteId = null;
      await loadSessions();
    } catch (err) {
      actionError = `Could not delete the session: ${err}`;
      logError(actionError);
    }
  }

  function autofocus(node: HTMLInputElement) {
    node.focus();
    node.select();
  }

  function selectSession(session: Session) {
    // Clicking the card while editing or confirming a delete should not leave the page.
    if (editingId === session.id || confirmDeleteId === session.id) return;
    appSettings.activeSession = session;
    goto('/capture');
  }
</script>

<main class="container" in:fly={{ y: -50, duration: 400 }} out:fade={{ duration: 200 }}>
  <nav class="navbar">
    <button class="back-btn" onclick={() => goto('/')}>&larr; Back to Home</button>
    <div style="width: 100px;"></div> <!-- Spacer -->
  </nav>

  <h2>Past Sessions</h2>
  {#if actionError}<p class="action-error" role="alert">{actionError}</p>{/if}
  {#if savedSessions.length === 0}
    <p style="color: #666; font-style: italic;">No sessions found. Go back and create one!</p>
  {:else}
    <ul class="session-list">
      {#each savedSessions as session (session.id)}
        <!-- svelte-ignore a11y_click_events_have_key_events -->
        <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
        <li class="session-card" class:static={editingId === session.id || confirmDeleteId === session.id} onclick={() => selectSession(session)}>
          {#if editingId === session.id}
            <div class="edit-form">
              <input aria-label="Session name" placeholder="Session name" bind:value={editName} onkeydown={(e) => handleEditKeyDown(e, session)} use:autofocus />
              <input aria-label="Session description" placeholder="Description (optional)" bind:value={editDescription} onkeydown={(e) => handleEditKeyDown(e, session)} />
              <div class="form-buttons">
                <button type="button" class="small-btn" onclick={() => saveEdit(session)} disabled={!editName.trim()}>Save</button>
                <button type="button" class="small-btn" onclick={() => (editingId = null)}>Cancel</button>
              </div>
            </div>
          {:else}
          <div class="session-info">
            <div class="session-name">
              <strong>{session.name}</strong>
              <small class="date-badge">{new Date(session.created_at + 'Z').toLocaleDateString()}</small>
              {#if session.finished_at}<small class="finished-badge">Finished</small>{/if}
            </div>
            {#if session.description}
              <p class="session-desc">{session.description}</p>
            {/if}
          </div>
          <button type="button" class="review-btn" onclick={(e) => reviewSession(session, e)}>Review</button>
          <button type="button" class="icon-btn" title="Edit session" aria-label="Edit session" onclick={(e) => startEdit(session, e)}>✎</button>
          <button type="button" class="icon-btn" title="Delete session" aria-label="Delete session" onclick={(e) => askDelete(session, e)}>🗑</button>
          <button type="button" class="star-btn" onclick={(e) => toggleFavorite(session, e)} title={session.is_favorite ? "Remove from favorites" : "Add to favorites"}>
            {#if session.is_favorite}
              <span style="color: #fbbf24; font-size: 1.5em; line-height: 1;">★</span>
            {:else}
              <span style="color: #ccc; font-size: 1.5em; line-height: 1;">☆</span>
            {/if}
          </button>
          {/if}
          {#if confirmDeleteId === session.id}
            <div class="confirm-row" role="alert">
              <span>Delete "{session.name}" with all its phrases, translations and study guide? This cannot be undone.</span>
              <button type="button" class="small-btn danger" onclick={(e) => { e.stopPropagation(); deleteSession(session); }}>Delete</button>
              <button type="button" class="small-btn" onclick={(e) => { e.stopPropagation(); confirmDeleteId = null; }}>Cancel</button>
            </div>
          {/if}
        </li>
      {/each}
    </ul>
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
.session-list {
  list-style-type: none;
  padding: 0;
  width: 100%;
  max-width: 600px;
  margin: 0 auto 40px auto;
  text-align: left;
}
.session-card {
  display: flex;
  flex-wrap: wrap;
  gap: 4px;
  justify-content: space-between;
  align-items: center;
  padding: 15px 20px;
  margin-bottom: 12px;
  cursor: pointer;
}
.session-name {
  display: flex;
  align-items: baseline;
  gap: 12px;
  font-size: 1.1em;
}
.finished-badge {
  color: #34d399;
  font-size: 0.75em;
  background-color: rgba(52, 211, 153, 0.12);
  padding: 2px 6px;
  border-radius: 4px;
}
.review-btn {
  margin-left: auto;
  margin-right: 8px;
  padding: 4px 12px;
  font-size: 0.9em;
}
.date-badge {
  color: var(--purple-highlight);
  font-size: 0.75em;
  background-color: rgba(199, 125, 255, 0.1);
  padding: 2px 6px;
  border-radius: 4px;
}
.session-card.static { cursor: default; }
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
.edit-form { display: flex; flex-direction: column; gap: 8px; width: 100%; }
.form-buttons { display: flex; gap: 8px; justify-content: flex-end; }
.small-btn { padding: 4px 12px; font-size: 0.9em; flex-shrink: 0; }
.danger { border-color: rgba(248, 113, 113, 0.6); color: #f87171; }
.confirm-row {
  width: 100%;
  margin-top: 10px;
  display: flex;
  align-items: center;
  gap: 8px;
  font-size: 0.9em;
  color: #f87171;
}
.confirm-row span { flex-grow: 1; }
.action-error { color: #f87171; }
.session-desc {
  margin: 5px 0 0 0;
  font-size: 0.9em;
  color: rgba(255, 255, 255, 0.6);
}
</style>
