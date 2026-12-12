<script lang="ts">
  import '../app.css';
  import { onMount, type Snippet } from 'svelte';
  import { loadSettings, saveSettings, persistedSettings } from '$lib/settings.svelte';

  let { children }: { children: Snippet } = $props();

  // Stays false until stored settings are loaded, so the defaults never overwrite them.
  let settingsLoaded = $state(false);

  onMount(async () => {
    await loadSettings();
    settingsLoaded = true;
  });

  // Save automatically whenever a persisted setting changes (debounced while typing).
  $effect(() => {
    const values = persistedSettings();
    if (!settingsLoaded) return;
    const timer = setTimeout(() => saveSettings(values), 400);
    return () => clearTimeout(timer);
  });
</script>

{@render children()}
