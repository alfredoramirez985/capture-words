import { describe, expect, it } from "vitest";
import { afterGrade, formatInterval, gradeForKey, GRADES } from "./spaced";

describe("grades", () => {
  it("are numbered 0–3 in button order", () => {
    expect(GRADES.map((g) => [g.grade, g.label])).toEqual([
      [0, "Again"],
      [1, "Hard"],
      [2, "Good"],
      [3, "Easy"]
    ]);
  });

  it("are picked with keys 1–4", () => {
    expect(gradeForKey("1")).toBe(0);
    expect(gradeForKey("4")).toBe(3);
    expect(gradeForKey("5")).toBeNull();
    expect(gradeForKey(" ")).toBeNull();
  });
});

describe("formatInterval", () => {
  it("labels days, months and years", () => {
    expect(formatInterval(0)).toBe("today");
    expect(formatInterval(1)).toBe("1 day");
    expect(formatInterval(6)).toBe("6 days");
    expect(formatInterval(29)).toBe("29 days");
    expect(formatInterval(38)).toBe("1 month");
    expect(formatInterval(95)).toBe("3 months");
    expect(formatInterval(365)).toBe("1 year");
    expect(formatInterval(550)).toBe("1.5 years");
  });
});

describe("afterGrade", () => {
  it("removes a remembered card", () => {
    expect(afterGrade(["a", "b", "c"], 2)).toEqual(["b", "c"]);
    expect(afterGrade(["a"], 3)).toEqual([]);
  });

  it("moves a forgotten card to the end", () => {
    expect(afterGrade(["a", "b", "c"], 0)).toEqual(["b", "c", "a"]);
    expect(afterGrade(["a"], 0)).toEqual(["a"]);
  });

  it("handles an empty queue and leaves the original alone", () => {
    expect(afterGrade([], 0)).toEqual([]);
    const queue = ["a", "b"];
    afterGrade(queue, 0);
    expect(queue).toEqual(["a", "b"]);
  });
});
