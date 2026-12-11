export interface Session {
  id: number;
  name: string;
  description: string | null;
  is_favorite?: boolean;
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
