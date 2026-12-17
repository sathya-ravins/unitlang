// What the panels and buttons show for a given state, kept apart from the DOM
// so it can be tested without a browser.

import type { State } from "./state.ts";

export interface Controls {
  forward: boolean;
  back: boolean;
}

export function controlsFor(state: State | null): Controls {
  if (state === null) return { forward: false, back: false };
  return { forward: state.status === "running", back: state.steps > 0 };
}

const statusText = {
  running: "Paused",
  halted: "Finished",
  failed: "Stopped on an error",
  step_limit: "Stopped at the step limit",
} as const;

export function statusLine(state: State): string {
  const steps = state.steps === 1 ? "1 instruction" : `${state.steps} instructions`;
  const where = state.status === "running" ? ` before line ${state.line + 1}` : "";
  return `${statusText[state.status]}${where}, after ${steps}.`;
}

export interface FrameRow {
  title: string;
  locals: string[];
}

/** Innermost frame first, as a call stack is usually read. */
export function frameRows(state: State): FrameRow[] {
  return state.frames
    .map((frame) => ({
      title: `${frame.function ?? "program"} at instruction ${frame.ip}`,
      // Locals have no names in the VM's snapshot yet (ADR 0008), only slots.
      locals: frame.locals.map((value, slot) => `slot ${slot} = ${value}`),
    }))
    .reverse();
}
