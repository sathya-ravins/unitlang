// Drives the real wasm module through the decoders, so a change to the JSON on
// the Rust side fails here. Needs `make wasm` first.
import { readFileSync } from "node:fs";
import { beforeAll, describe, expect, it } from "vitest";
import { initSync, Session } from "../pkg/unitlang_wasm.js";
import { decodeProblems, decodeState } from "../src/state.ts";

const example = readFileSync(new URL("../../examples/projectile.ul", import.meta.url), "utf8");

beforeAll(() => {
  initSync({ module: readFileSync(new URL("../pkg/unitlang_wasm_bg.wasm", import.meta.url)) });
});

describe("Session through the decoders", () => {
  it("steps the example by line and back to the start", () => {
    const session = new Session(example);
    const lines = [decodeState(session.state()).line];
    while (decodeState(session.state()).status === "running") {
      session.stepLine();
      lines.push(decodeState(session.state()).line);
    }
    const end = decodeState(session.state());
    expect(end.status).toBe("halted");
    expect(end.output).toMatch(/^past the fence: 40\.7/);
    expect(new Set(lines).size).toBeGreaterThan(5);

    while (session.stepBackLine()) {
      // Back to the first instruction.
    }
    expect(decodeState(session.state()).steps).toBe(0);
    session.free();
  });

  it("throws problems that decode, with spans on the offending text", () => {
    const source = "let d = 1[m] + 2[s];\n";
    let thrown: unknown;
    try {
      new Session(source);
    } catch (error) {
      thrown = error;
    }
    const [first] = decodeProblems(thrown);
    expect(first?.line).toBe(0);
    expect(source.slice(first?.start, first?.end)).toContain("2[s]");
  });
});
