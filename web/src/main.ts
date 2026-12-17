import init, { Session } from "../pkg/unitlang_wasm.js";
import example from "../../examples/projectile.ul?raw";
import { layoutLines, byteToUtf16 } from "./source.ts";
import { decodeProblems, decodeState, type Problem, type State } from "./state.ts";
import { controlsFor, frameRows, statusLine } from "./view.ts";

function element<T extends HTMLElement>(id: string, type: new () => T): T {
  const found = document.getElementById(id);
  if (!(found instanceof type)) throw new Error(`#${id} is missing from index.html`);
  return found;
}

const editor = element("source", HTMLTextAreaElement);
const highlight = element("highlight", HTMLPreElement);
const statusText = element("status", HTMLParagraphElement);
const problemsText = element("problems", HTMLPreElement);
const framesList = element("frames", HTMLOListElement);
const stackList = element("stack", HTMLOListElement);
const globalsList = element("globals", HTMLDListElement);
const outputText = element("output", HTMLPreElement);
const buttons = {
  rewind: element("rewind", HTMLButtonElement),
  backLine: element("back-line", HTMLButtonElement),
  backStep: element("back-step", HTMLButtonElement),
  step: element("step", HTMLButtonElement),
  stepLine: element("step-line", HTMLButtonElement),
  run: element("run", HTMLButtonElement),
};

let session: Session | null = null;
let problems: Problem[] = [];

function open(): void {
  session?.free();
  session = null;
  try {
    session = new Session(editor.value);
    problems = [];
  } catch (thrown) {
    problems = decodeProblems(thrown);
  }
  draw();
}

function item(tag: "li" | "dt" | "dd", text: string): HTMLElement {
  const node = document.createElement(tag);
  node.textContent = text;
  return node;
}

function drawSource(state: State | null, shown: Problem[]): void {
  const source = editor.value;
  const errors = shown.map((p) => ({
    start: byteToUtf16(source, p.start),
    end: byteToUtf16(source, p.end),
  }));
  const current = state?.status === "running" ? state.line : null;
  const lines = layoutLines(source, current, errors).map((line) => {
    const row = document.createElement("span");
    row.className = line.current ? "line line--current" : "line";
    for (const piece of line.pieces) {
      if (piece.error) {
        const mark = document.createElement("mark");
        mark.textContent = piece.text;
        row.append(mark);
      } else {
        row.append(piece.text);
      }
    }
    row.append("\n");
    return row;
  });
  highlight.replaceChildren(...lines);
}

function drawPanels(state: State | null): void {
  framesList.replaceChildren(
    ...(state ? frameRows(state) : []).map((row) => {
      const entry = item("li", row.title);
      const locals = document.createElement("ul");
      locals.replaceChildren(...row.locals.map((text) => item("li", text)));
      entry.append(locals);
      return entry;
    }),
  );
  // Top of the stack first.
  stackList.replaceChildren(...[...(state?.stack ?? [])].reverse().map((v) => item("li", v)));
  globalsList.replaceChildren(
    ...(state?.globals ?? []).flatMap(([name, value]) => [item("dt", name), item("dd", value)]),
  );
  outputText.textContent = state?.output ?? "";
}

function draw(): void {
  const state = session ? decodeState(session.state()) : null;
  const shown = state?.error ? [state.error] : problems;
  drawSource(state, shown);
  drawPanels(state);
  statusText.textContent = state
    ? statusLine(state)
    : `The program has ${problems.length === 1 ? "1 problem" : `${problems.length} problems`}.`;
  problemsText.textContent = shown.map((p) => p.rendered).join("\n");
  const controls = controlsFor(state);
  buttons.step.disabled = buttons.stepLine.disabled = buttons.run.disabled = !controls.forward;
  buttons.backStep.disabled = buttons.backLine.disabled = buttons.rewind.disabled = !controls.back;
}

function onClick(button: HTMLButtonElement, action: (s: Session) => void): void {
  button.addEventListener("click", () => {
    if (session) action(session);
    draw();
  });
}

onClick(buttons.rewind, (s) => s.rewind());
onClick(buttons.backLine, (s) => s.stepBackLine());
onClick(buttons.backStep, (s) => s.stepBack());
onClick(buttons.step, (s) => s.step());
onClick(buttons.stepLine, (s) => s.stepLine());
onClick(buttons.run, (s) => s.runToEnd());

// Reopening checks the whole program, so wait for a pause in typing.
let pending: number | undefined;
editor.addEventListener("input", () => {
  window.clearTimeout(pending);
  pending = window.setTimeout(open, 250);
});
editor.addEventListener("scroll", () => {
  highlight.scrollTop = editor.scrollTop;
  highlight.scrollLeft = editor.scrollLeft;
});

await init();
editor.value = example;
open();
