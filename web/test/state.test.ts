import { describe, expect, it } from "vitest";
import { ContractError, decodeProblems, decodeState } from "../src/state.ts";

const running = {
  status: "running",
  error: null,
  line: 3,
  span: [40, 52],
  steps: 2,
  frames: [{ function: null, ip: 2, locals: [] }],
  stack: ["9.81 m/s^2"],
  globals: [["g", "9.81 m/s^2"]],
  output: "",
};

const problem = {
  message: "cannot add [m] to [s]",
  label: "here",
  note: null,
  start: 8,
  end: 13,
  line: 0,
  rendered: "Error: cannot add [m] to [s]",
};

describe("decodeState", () => {
  it("reads the state the session serialises", () => {
    const state = decodeState(JSON.stringify(running));
    expect(state.span).toEqual([40, 52]);
    expect(state.globals).toEqual([["g", "9.81 m/s^2"]]);
    expect(state.frames[0]?.function).toBeNull();
  });

  it("reads a failed state with its problem", () => {
    const state = decodeState(JSON.stringify({ ...running, status: "failed", error: problem }));
    expect(state.error?.message).toBe("cannot add [m] to [s]");
  });

  it.each([
    ["an unknown status", { ...running, status: "paused" }, /unknown status/],
    ["a missing field", { ...running, output: undefined }, /state.output/],
    ["a negative line", { ...running, line: -1 }, /state.line/],
    ["a short span", { ...running, span: [1] }, /state.span/],
    ["a bad local", { ...running, frames: [{ function: "f", ip: 0, locals: [1] }] }, /locals\[0\]/],
    ["a one-sided global", { ...running, globals: [["g"]] }, /globals\[0\]/],
    ["a non-object", [], /state is not an object/],
  ])("rejects %s", (_, value, message) => {
    expect(() => decodeState(JSON.stringify(value))).toThrow(message);
    expect(() => decodeState(JSON.stringify(value))).toThrow(ContractError);
  });
});

describe("decodeProblems", () => {
  it("reads the array the constructor throws", () => {
    const [first] = decodeProblems(JSON.stringify([{ ...problem, note: "units differ" }]));
    expect(first?.note).toBe("units differ");
  });

  it("rethrows anything that is not the JSON string", () => {
    const failure = new RangeError("out of memory");
    expect(() => decodeProblems(failure)).toThrow(failure);
  });
});
