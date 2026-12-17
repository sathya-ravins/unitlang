// The JSON contract with the wasm session (ADR 0008). Decoding checks the shape
// once here, so a change on the Rust side fails loudly instead of drawing blanks.

export interface Problem {
  message: string;
  label: string;
  note: string | null;
  /** UTF-8 byte offsets into the source. */
  start: number;
  end: number;
  line: number;
  rendered: string;
}

export interface Frame {
  /** null for the top-level program. */
  function: string | null;
  ip: number;
  locals: string[];
}

export type Status = "running" | "halted" | "failed" | "step_limit";

export interface State {
  status: Status;
  error: Problem | null;
  line: number;
  span: [number, number];
  steps: number;
  frames: Frame[];
  stack: string[];
  globals: [string, string][];
  output: string;
}

const statuses: readonly string[] = ["running", "halted", "failed", "step_limit"];

export class ContractError extends Error {
  override name = "ContractError";
}

function record(value: unknown, what: string): Record<string, unknown> {
  if (typeof value !== "object" || value === null || Array.isArray(value)) {
    throw new ContractError(`${what} is not an object`);
  }
  return value as Record<string, unknown>;
}

function num(value: unknown, what: string): number {
  if (typeof value !== "number" || !Number.isInteger(value) || value < 0) {
    throw new ContractError(`${what} is not a non-negative integer`);
  }
  return value;
}

function str(value: unknown, what: string): string {
  if (typeof value !== "string") throw new ContractError(`${what} is not a string`);
  return value;
}

function list<T>(value: unknown, what: string, item: (v: unknown, w: string) => T): T[] {
  if (!Array.isArray(value)) throw new ContractError(`${what} is not an array`);
  return value.map((v, i) => item(v, `${what}[${i}]`));
}

function pair(value: unknown, what: string): [number, number] {
  const [a, b] = list(value, what, num);
  if (a === undefined || b === undefined) throw new ContractError(`${what} is not a pair`);
  return [a, b];
}

function problem(value: unknown, what: string): Problem {
  const p = record(value, what);
  return {
    message: str(p.message, `${what}.message`),
    label: str(p.label, `${what}.label`),
    note: p.note === null ? null : str(p.note, `${what}.note`),
    start: num(p.start, `${what}.start`),
    end: num(p.end, `${what}.end`),
    line: num(p.line, `${what}.line`),
    rendered: str(p.rendered, `${what}.rendered`),
  };
}

function frame(value: unknown, what: string): Frame {
  const f = record(value, what);
  return {
    function: f.function === null ? null : str(f.function, `${what}.function`),
    ip: num(f.ip, `${what}.ip`),
    locals: list(f.locals, `${what}.locals`, str),
  };
}

function global(value: unknown, what: string): [string, string] {
  const [name, shown] = list(value, what, str);
  if (name === undefined || shown === undefined) throw new ContractError(`${what} is not a pair`);
  return [name, shown];
}

export function decodeState(json: string): State {
  const s = record(JSON.parse(json), "state");
  const status = str(s.status, "state.status");
  if (!statuses.includes(status)) throw new ContractError(`unknown status ${status}`);
  return {
    status: status as Status,
    error: s.error === null ? null : problem(s.error, "state.error"),
    line: num(s.line, "state.line"),
    span: pair(s.span, "state.span"),
    steps: num(s.steps, "state.steps"),
    frames: list(s.frames, "state.frames", frame),
    stack: list(s.stack, "state.stack", str),
    globals: list(s.globals, "state.globals", global),
    output: str(s.output, "state.output"),
  };
}

/** The Session constructor throws a JSON array of problems as a string. */
export function decodeProblems(thrown: unknown): Problem[] {
  if (typeof thrown !== "string") throw thrown;
  return list(JSON.parse(thrown), "problems", problem);
}
