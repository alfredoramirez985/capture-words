import { invoke } from "@tauri-apps/api/core";
import { error as logError } from "@tauri-apps/plugin-log";

export interface Session {
  id: number;
  name: string;
  description: string | null;
  is_favorite?: boolean;
  finished_at?: string | null;
  created_at: string;
}

export type TranslationProvider = "gemini" | "claude";

interface Settings {
  captureDelaySeconds: number;
  activeSession: Session | null;
  translationProvider: TranslationProvider;
  geminiToken: string;
  claudeToken: string;
}

export const appSettings: Settings = $state({
  captureDelaySeconds: 10,
  activeSession: null,
  translationProvider: "gemini",
  geminiToken: "",
  claudeToken: ""
});

export function activeApiKey(): string {
  return appSettings.translationProvider === "claude" ? appSettings.claudeToken : appSettings.geminiToken;
}

/** The settings that are saved to the database, as strings. activeSession is not saved. */
export function persistedSettings(): Record<string, string> {
  return {
    captureDelaySeconds: String(appSettings.captureDelaySeconds),
    translationProvider: appSettings.translationProvider,
    geminiToken: appSettings.geminiToken,
    claudeToken: appSettings.claudeToken
  };
}

export async function loadSettings(): Promise<void> {
  try {
    const stored: Record<string, string> = await invoke("get_settings");
    const delay = Number(stored.captureDelaySeconds);
    if (Number.isFinite(delay) && delay >= 1) appSettings.captureDelaySeconds = delay;
    if (stored.translationProvider === "gemini" || stored.translationProvider === "claude") {
      appSettings.translationProvider = stored.translationProvider;
    }
    if (stored.geminiToken !== undefined) appSettings.geminiToken = stored.geminiToken;
    if (stored.claudeToken !== undefined) appSettings.claudeToken = stored.claudeToken;
  } catch (err) {
    logError(`Failed to load settings: ${err}`);
  }
}

export async function saveSettings(values: Record<string, string>): Promise<void> {
  try {
    await invoke("save_settings", { values });
  } catch (err) {
    logError(`Failed to save settings: ${err}`);
  }
}
