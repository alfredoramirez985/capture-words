import { describe, expect, it } from "vitest";
import { baseLanguage, languageName, mostCommonLanguage, moveItem, shuffled } from "./review";

describe("moveItem", () => {
  it("moves an item down and up", () => {
    expect(moveItem(["a", "b", "c", "d"], 0, 2)).toEqual(["b", "c", "a", "d"]);
    expect(moveItem(["a", "b", "c", "d"], 3, 1)).toEqual(["a", "d", "b", "c"]);
  });

  it("does not change the original list", () => {
    const list = ["a", "b", "c"];
    moveItem(list, 0, 2);
    expect(list).toEqual(["a", "b", "c"]);
  });

  it("returns an unchanged copy for out-of-range or no-op moves", () => {
    expect(moveItem(["a", "b"], -1, 1)).toEqual(["a", "b"]);
    expect(moveItem(["a", "b"], 0, 5)).toEqual(["a", "b"]);
    expect(moveItem(["a", "b"], 1, 1)).toEqual(["a", "b"]);
  });
});

describe("shuffled", () => {
  it("keeps every item exactly once", () => {
    const items = [1, 2, 3, 4, 5, 6];
    expect(shuffled(items).slice().sort()).toEqual(items);
  });

  it("is deterministic with an injected random source", () => {
    // random() = 0 always swaps with index 0: [1,2,3] → [2,3,1]
    expect(shuffled([1, 2, 3], () => 0)).toEqual([2, 3, 1]);
  });

  it("does not change the original list", () => {
    const items = [1, 2, 3];
    shuffled(items, () => 0);
    expect(items).toEqual([1, 2, 3]);
  });
});

describe("languages", () => {
  it("reduces regional codes to the base language", () => {
    expect(baseLanguage("EN-US")).toBe("EN");
    expect(baseLanguage("pt-br")).toBe("PT");
    expect(languageName("PT-BR")).toBe("Portuguese");
    expect(languageName("XX")).toBe("English");
  });

  it("picks the most common translation language", () => {
    const phrases = [
      { translations: [{ language_code: "EN-US" }] },
      { translations: [{ language_code: "ES" }] },
      { translations: [{ language_code: "EN-US" }] },
      { translations: [] }
    ];
    expect(mostCommonLanguage(phrases)).toBe("EN");
  });

  it("falls back to Spanish without translations", () => {
    expect(mostCommonLanguage([{ translations: [] }])).toBe("ES");
    expect(mostCommonLanguage([])).toBe("ES");
  });
});
