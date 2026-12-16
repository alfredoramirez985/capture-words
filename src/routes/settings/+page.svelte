<script lang="ts">
  import { appSettings } from "$lib/settings.svelte";
  import { goto } from "$app/navigation";
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";

  // "keyring" or "database"; empty until known.
  let secretStorage = $state("");
  let logsPath = $state("");
  let logsError = $state("");

  async function openLogs() {
    logsError = "";
    try {
      logsPath = await invoke("open_logs_folder");
    } catch (err) {
      logsError = `Could not open the logs folder: ${err}`;
    }
  }

  onMount(async () => {
    try {
      secretStorage = await invoke("get_secret_storage");
    } catch {
      secretStorage = "";
    }
  });
</script>

<main class="container">
  <h2>Settings</h2>
  
  <div class="row" style="margin-bottom: 20px; justify-content: center; display: flex; gap: 15px;">
    <label for="delay-input" style="align-self: center;">Auto-capture delay (sec):</label>
    <input id="delay-input" type="number" min="1" max="120" bind:value={appSettings.captureDelaySeconds} style="width: 80px; text-align: center;" />
  </div>

  <div class="row" style="margin-bottom: 20px; justify-content: center; display: flex; gap: 15px;">
    <label for="provider-select" style="align-self: center;">Translate with:</label>
    <select id="provider-select" bind:value={appSettings.translationProvider} style="width: 160px;">
      <option value="gemini">Gemini</option>
      <option value="claude">Claude</option>
    </select>
  </div>

  {#if appSettings.translationProvider === "claude"}
    <div class="row" style="margin-bottom: 30px; justify-content: center; display: flex; gap: 15px;">
      <label for="claude-token-input" style="align-self: center;">Claude API Key:</label>
      <input id="claude-token-input" type="password" placeholder="sk-ant-api…" bind:value={appSettings.claudeToken} style="width: 320px; text-align: center;" />
    </div>
  {:else}
    <div class="row" style="margin-bottom: 30px; justify-content: center; display: flex; gap: 15px;">
      <label for="gemini-token-input" style="align-self: center;">Gemini API Token:</label>
      <input id="gemini-token-input" type="password" placeholder="Paste token here" bind:value={appSettings.geminiToken} style="width: 320px; text-align: center;" />
    </div>
  {/if}

  {#if secretStorage === "keyring"}
    <p class="storage-note">🔒 API keys are stored in your system keyring.</p>
  {:else if secretStorage === "database"}
    <p class="storage-note warning">
      ⚠️ No system keyring was found, so API keys are saved unencrypted in the app's database.
      Install GNOME Keyring or enable KWallet to store them securely.
    </p>
  {/if}

  <div class="logs">
    <p class="storage-note">Translation errors and other problems are written to the app's log file.</p>
    <button type="button" onclick={openLogs}>Open Logs Folder</button>
    {#if logsPath}
      <p class="storage-note"><code>{logsPath}</code></p>
    {/if}
    {#if logsError}
      <p class="storage-note warning">{logsError}</p>
    {/if}
  </div>

  <div class="row" style="margin-top: 20px; justify-content: center; display: flex;">
    <button type="button" onclick={() => goto('/')}>&larr; Back to Home</button>
  </div>
</main>

<style>
.container {
  margin: 0;
  padding-top: 10vh;
  display: flex;
  flex-direction: column;
  justify-content: center;
  text-align: center;
}
h2 {
  text-align: center;
}
.storage-note {
  max-width: 460px;
  margin: 0 auto;
  font-size: 0.9em;
  opacity: 0.8;
}
.logs {
  margin-top: 24px;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 8px;
}
.storage-note.warning {
  color: #fbbf24;
  opacity: 1;
}
</style>
