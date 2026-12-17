import { describe, expect, it } from "vitest";
import { byteToUtf16, layoutLines } from "../src/source.ts";

describe("byteToUtf16", () => {
  it("matches for ASCII", () => {
    expect(byteToUtf16("let x = 1;", 4)).toBe(4);
  });

  it("counts multi-byte characters once", () => {
    // "µ" is two UTF-8 bytes and one UTF-16 unit; "𝑥" is four bytes and two units.
    expect(byteToUtf16("µs + 𝑥;", 3)).toBe(2);
    expect(byteToUtf16("µs + 𝑥;", 10)).toBe(7);
  });
});

describe("layoutLines", () => {
  const source = "let a = 1[m];\nlet b = a + 2[s];\n";

  it("marks the current line only", () => {
    const lines = layoutLines(source, 1, []);
    expect(lines.map((l) => l.current)).toEqual([false, true, false]);
    expect(lines[0]?.pieces).toEqual([{ text: "let a = 1[m];", error: false }]);
  });

  it("cuts an error range out of its line", () => {
    const start = source.indexOf("a + 2[s]");
    const [, second] = layoutLines(source, null, [{ start, end: start + 8 }]);
    expect(second?.pieces).toEqual([
      { text: "let b = ", error: false },
      { text: "a + 2[s]", error: true },
      { text: ";", error: false },
    ]);
  });

  it("splits a range that crosses lines", () => {
    const start = source.indexOf("1[m]");
    const end = source.indexOf("b");
    const [first, second] = layoutLines(source, null, [{ start, end }]);
    expect(first?.pieces.at(-1)).toEqual({ text: "1[m]; ", error: true });
    expect(second?.pieces[0]).toEqual({ text: "let ", error: true });
  });

  it("shows an empty range at the end of a line as a marked space", () => {
    const end = source.indexOf("\n");
    const [first] = layoutLines(source, null, [{ start: end, end }]);
    expect(first?.pieces.at(-1)).toEqual({ text: " ", error: true });
  });

  it("merges overlapping ranges without repeating text", () => {
    const [first] = layoutLines("abcdef", null, [
      { start: 1, end: 4 },
      { start: 2, end: 3 },
      { start: 3, end: 5 },
    ]);
    expect(first?.pieces.map((p) => p.text).join("")).toBe("abcdef");
    expect(first?.pieces).toEqual([
      { text: "a", error: false },
      { text: "bcd", error: true },
      { text: "e", error: true },
      { text: "f", error: false },
    ]);
  });
});
