// Lays out the editor's highlight layer: the source split into lines, with the
// current line marked and error ranges cut out as separate pieces.

const encoder = new TextEncoder();
const decoder = new TextDecoder();

/** Rust spans are UTF-8 byte offsets; DOM strings index UTF-16 code units. */
export function byteToUtf16(source: string, byteOffset: number): number {
  return decoder.decode(encoder.encode(source).subarray(0, byteOffset)).length;
}

export interface Range {
  /** UTF-16 offsets into the source. */
  start: number;
  end: number;
}

export interface Piece {
  text: string;
  error: boolean;
}

export interface Line {
  current: boolean;
  pieces: Piece[];
}

/**
 * Splits `source` into lines and marks the parts covered by `errors`. An empty
 * range (an error at the end of input, say) still shows: it covers one
 * character, or a space added after the end of the line.
 */
export function layoutLines(source: string, currentLine: number | null, errors: Range[]): Line[] {
  const lines: Line[] = [];
  let lineStart = 0;
  for (const [index, text] of source.split("\n").entries()) {
    const lineEnd = lineStart + text.length;
    const cuts = errors
      .map(({ start, end }) => ({ start, end: Math.max(end, start + 1) }))
      .filter(({ start, end }) => start <= lineEnd && end > lineStart)
      .map(({ start, end }) => ({
        start: Math.max(start, lineStart) - lineStart,
        end: Math.min(end, lineEnd + 1) - lineStart,
      }))
      .sort((a, b) => a.start - b.start);
    lines.push({ current: index === currentLine, pieces: cutLine(text, cuts) });
    lineStart = lineEnd + 1;
  }
  return lines;
}

function cutLine(text: string, cuts: { start: number; end: number }[]): Piece[] {
  // A range may run one past the end of the line, onto the newline; pad with a
  // space so it has something to underline.
  const padded = cuts.some(({ end }) => end > text.length) ? `${text} ` : text;
  const pieces: Piece[] = [];
  let at = 0;
  for (const { start, end } of cuts) {
    const from = Math.max(start, at);
    if (end <= from) continue;
    if (from > at) pieces.push({ text: padded.slice(at, from), error: false });
    pieces.push({ text: padded.slice(from, end), error: true });
    at = end;
  }
  if (at < text.length) pieces.push({ text: text.slice(at), error: false });
  return pieces;
}
