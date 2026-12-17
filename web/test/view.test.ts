import { describe, expect, it } from "vitest";
import type { State } from "../src/state.ts";
import { controlsFor, frameRows, statusLine } from "../src/view.ts";

const base: State = {
  status: "running",
  error: null,
  line: 0,
  span: [0, 0],
  steps: 0,
  frames: [
    { function: null, ip: 9, locals: [] },
    { function: "range", ip: 3, locals: ["20 m/s", "1"] },
  ],
  stack: [],
  globals: [],
  output: "",
};

describe("controlsFor", () => {
  it("disables everything before a program checks", () => {
    expect(controlsFor(null)).toEqual({ forward: false, back: false });
  });

  it("allows only forward steps at the start", () => {
    expect(controlsFor(base)).toEqual({ forward: true, back: false });
  });

  it("allows only backward steps once the program has stopped", () => {
    expect(controlsFor({ ...base, status: "failed", steps: 12 })).toEqual({
      forward: false,
      back: true,
    });
  });
});

describe("statusLine", () => {
  it("names the next line while paused", () => {
    expect(statusLine({ ...base, line: 4, steps: 1 })).toBe(
      "Paused before line 5, after 1 instruction.",
    );
  });

  it("drops the line once finished", () => {
    expect(statusLine({ ...base, status: "halted", steps: 31 })).toBe(
      "Finished, after 31 instructions.",
    );
  });
});

describe("frameRows", () => {
  it("lists the innermost frame first with locals by slot", () => {
    expect(frameRows(base)).toEqual([
      { title: "range at instruction 3", locals: ["slot 0 = 20 m/s", "slot 1 = 1"] },
      { title: "program at instruction 9", locals: [] },
    ]);
  });
});
