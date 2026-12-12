import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createCapturer } from "./capture";

/** A save function that stays pending until release() is called. */
function deferredSave() {
  let release: () => void = () => {};
  const save = vi.fn(
    () =>
      new Promise<void>((resolve) => {
        release = resolve;
      })
  );
  return { save, release: () => release() };
}

beforeEach(() => {
  vi.useFakeTimers();
});

afterEach(() => {
  vi.useRealTimers();
});

describe("createCapturer", () => {
  it("saves after the typing pause", async () => {
    const save = vi.fn(async () => {});
    const capturer = createCapturer({ save, delayMs: () => 1000 });

    capturer.schedule("hola");
    await vi.advanceTimersByTimeAsync(999);
    expect(save).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1);
    expect(save).toHaveBeenCalledExactlyOnceWith("hola");
  });

  it("restarts the countdown on every keystroke and saves the latest text", async () => {
    const save = vi.fn(async () => {});
    const capturer = createCapturer({ save, delayMs: () => 1000 });

    capturer.schedule("ho");
    await vi.advanceTimersByTimeAsync(800);
    capturer.schedule("hola");
    await vi.advanceTimersByTimeAsync(800);
    expect(save).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(200);
    expect(save).toHaveBeenCalledExactlyOnceWith("hola");
  });

  it("does not save twice when the timer fires during an Enter save", async () => {
    const { save, release } = deferredSave();
    const capturer = createCapturer({ save, delayMs: () => 1000 });

    capturer.schedule("hola");
    const enter = capturer.flush("hola"); // Enter pressed, save still running
    await vi.advanceTimersByTimeAsync(5000); // the old timer would have fired here
    release();

    expect(await enter).toBe(true);
    expect(save).toHaveBeenCalledTimes(1);
  });

  it("ignores a second save while the first is still running", async () => {
    const { save, release } = deferredSave();
    const capturer = createCapturer({ save, delayMs: () => 1000 });

    const first = capturer.flush("hola");
    expect(capturer.saving).toBe(true);
    expect(await capturer.flush("hola")).toBe(false);
    release();

    expect(await first).toBe(true);
    expect(capturer.saving).toBe(false);
    expect(save).toHaveBeenCalledTimes(1);
  });

  it("does not save after cancel (leaving the page)", async () => {
    const save = vi.fn(async () => {});
    const capturer = createCapturer({ save, delayMs: () => 1000 });

    capturer.schedule("hola");
    capturer.cancel();
    await vi.advanceTimersByTimeAsync(5000);
    expect(save).not.toHaveBeenCalled();
  });

  it("trims the text and skips blank input", async () => {
    const save = vi.fn(async () => {});
    const capturer = createCapturer({ save, delayMs: () => 1000 });

    expect(await capturer.flush("   ")).toBe(false);
    capturer.schedule("  ");
    await vi.advanceTimersByTimeAsync(5000);
    expect(save).not.toHaveBeenCalled();

    await capturer.flush("  hola  ");
    expect(save).toHaveBeenCalledExactlyOnceWith("hola");
  });

  it("can save again after a failed save", async () => {
    const save = vi.fn().mockRejectedValueOnce(new Error("offline")).mockResolvedValueOnce(undefined);
    const capturer = createCapturer({ save, delayMs: () => 1000 });

    await expect(capturer.flush("hola")).rejects.toThrow("offline");
    expect(capturer.saving).toBe(false);
    expect(await capturer.flush("hola")).toBe(true);
  });

  it("reads the delay when scheduling, so changes in Settings apply", async () => {
    let delay = 1000;
    const save = vi.fn(async () => {});
    const capturer = createCapturer({ save, delayMs: () => delay });

    delay = 3000;
    capturer.schedule("hola");
    await vi.advanceTimersByTimeAsync(2999);
    expect(save).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1);
    expect(save).toHaveBeenCalledOnce();
  });
});
