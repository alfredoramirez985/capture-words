import { beforeEach, describe, expect, it, vi } from "vitest";

// The Tauri bridge does not exist outside the app, so replace it with mocks.
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/plugin-log", () => ({ error: vi.fn() }));

import { invoke } from "@tauri-apps/api/core";
import { error as logError } from "@tauri-apps/plugin-log";
import {
  activeApiKey,
  appSettings,
  loadSettings,
  persistedSettings,
  saveSettings
} from "./settings.svelte";

const invokeMock = vi.mocked(invoke);

function resetSettings() {
  appSettings.captureDelaySeconds = 10;
  appSettings.activeSession = null;
  appSettings.translationProvider = "gemini";
  appSettings.geminiToken = "";
  appSettings.claudeToken = "";
}

beforeEach(() => {
  vi.clearAllMocks();
  resetSettings();
});

describe("activeApiKey", () => {
  it("returns the Gemini token when Gemini is selected", () => {
    appSettings.geminiToken = "gem-key";
    appSettings.claudeToken = "claude-key";
    expect(activeApiKey()).toBe("gem-key");
  });

  it("returns the Claude key when Claude is selected", () => {
    appSettings.translationProvider = "claude";
    appSettings.geminiToken = "gem-key";
    appSettings.claudeToken = "claude-key";
    expect(activeApiKey()).toBe("claude-key");
  });
});

describe("persistedSettings", () => {
  it("returns every saved setting as a string and leaves out the active session", () => {
    appSettings.captureDelaySeconds = 7;
    appSettings.activeSession = { id: 1, name: "S", description: null, created_at: "" };
    appSettings.claudeToken = "k";
    expect(persistedSettings()).toEqual({
      captureDelaySeconds: "7",
      translationProvider: "gemini",
      geminiToken: "",
      claudeToken: "k"
    });
  });
});

describe("loadSettings", () => {
  it("applies stored values", async () => {
    invokeMock.mockResolvedValue({
      captureDelaySeconds: "5",
      translationProvider: "claude",
      geminiToken: "g",
      claudeToken: "c"
    });
    await loadSettings();
    expect(invokeMock).toHaveBeenCalledWith("get_settings");
    expect(appSettings.captureDelaySeconds).toBe(5);
    expect(appSettings.translationProvider).toBe("claude");
    expect(appSettings.geminiToken).toBe("g");
    expect(appSettings.claudeToken).toBe("c");
  });

  it("keeps the defaults when nothing is stored", async () => {
    invokeMock.mockResolvedValue({});
    await loadSettings();
    expect(appSettings.captureDelaySeconds).toBe(10);
    expect(appSettings.translationProvider).toBe("gemini");
  });

  it("ignores invalid stored values", async () => {
    invokeMock.mockResolvedValue({ captureDelaySeconds: "abc", translationProvider: "openai" });
    await loadSettings();
    expect(appSettings.captureDelaySeconds).toBe(10);
    expect(appSettings.translationProvider).toBe("gemini");
  });

  it("ignores a delay below one second", async () => {
    invokeMock.mockResolvedValue({ captureDelaySeconds: "0" });
    await loadSettings();
    expect(appSettings.captureDelaySeconds).toBe(10);
  });

  it("logs and keeps the defaults when loading fails", async () => {
    invokeMock.mockRejectedValue("database locked");
    await loadSettings();
    expect(logError).toHaveBeenCalledWith(expect.stringContaining("database locked"));
    expect(appSettings.translationProvider).toBe("gemini");
  });
});

describe("saveSettings", () => {
  it("sends the values to the backend", async () => {
    invokeMock.mockResolvedValue(undefined);
    await saveSettings({ translationProvider: "claude" });
    expect(invokeMock).toHaveBeenCalledWith("save_settings", { values: { translationProvider: "claude" } });
  });

  it("logs instead of throwing when saving fails", async () => {
    invokeMock.mockRejectedValue("Unknown setting 'x'");
    await expect(saveSettings({ x: "1" })).resolves.toBeUndefined();
    expect(logError).toHaveBeenCalledWith(expect.stringContaining("Unknown setting"));
  });
});
