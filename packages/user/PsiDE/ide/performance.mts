export type PerformanceCounters = Record<
  | "actions" | "actionBytes" | "queries" | "requestBytes" | "responseBytes"
  | "schemaBytes" | "repeated" | "repeatedBytes" | "jsonCandidates"
  | "scans" | "visited" | "rows" | "readBytes" | "writeBytes" | "storedBytes",
  number
>;
export interface PerformanceReport {
  version: 1;
  totals: PerformanceCounters;
  groups: (PerformanceCounters & { name: string })[];
}

type Sample = Partial<PerformanceCounters>;
type Observer = (name: string, sample: Readonly<Sample>) => void;
interface CachedQuery {
  name: string;
  request: Uint8Array;
  answer: Uint8Array;
  size: number;
}

// The same meter runs in the preview broker and isolated browser tests.
// Keep the function self-contained. The test frame receives its source only.
export function createMeter(observe?: Observer) {
  const zero = (): PerformanceCounters => ({
    actions: 0, actionBytes: 0, queries: 0, requestBytes: 0, responseBytes: 0,
    schemaBytes: 0, repeated: 0, repeatedBytes: 0, jsonCandidates: 0,
    scans: 0, visited: 0, rows: 0, readBytes: 0, writeBytes: 0, storedBytes: 0,
  });
  const totals = zero(), groups = new Map<string, PerformanceCounters>();
  const keys = Object.keys(totals) as (keyof PerformanceCounters)[];
  // Compare exact bytes only within one session. The bounded cache never
  // crosses a worker boundary and is deliberately absent from snapshots.
  const previous = new Set<CachedQuery>();
  let held = 0;
  const limit = 512 * 1024;
  const same = (a: Uint8Array, b: Uint8Array) =>
    a.length === b.length && a.every((x, i) => b[i] === x);
  const data = (value: Uint8Array) => {
    if (!(value instanceof Uint8Array)) throw TypeError("Expected encoded bytes");
    return value;
  };
  const add = (name: string, sample: Sample) => {
    if (typeof name !== "string" || !name.length || name.length > 120 ||
        /[\x00-\x1f\x7f]/.test(name)) throw Error("Invalid measurement label");
    if (groups.size >= 127 && !groups.has(name)) name = "Other";
    const row = groups.get(name) ?? zero();
    for (const k of keys) {
      const n = sample[k] ?? 0;
      if (!Number.isSafeInteger(n) || n < 0 || !Number.isSafeInteger(totals[k] + n))
        throw Error("Invalid performance counter");
    }
    for (const k of keys) {
      row[k] += sample[k] ?? 0;
      totals[k] += sample[k] ?? 0;
    }
    groups.set(name, row);
    observe?.(name, sample);
  };

  // Bounded heuristic. This cannot distinguish a legitimate user message
  // containing JSON from a schema shortcut. Never export snippets.
  function possibleJson(bytes: Uint8Array): number {
    const text = new TextDecoder().decode(bytes.subarray(0, 16384));
    const starts = /\{"|\[(?:\{|"|\[)/g;
    for (let tries = 0; tries < 8; ++tries) {
      const match = starts.exec(text);
      if (!match) break;
      let quoted = false, depth = 0;
      for (let i = match.index; i < text.length; i++) {
        const ch = text[i];
        if (quoted && ch === "\\") { ++i; continue; }
        if (ch === '"') quoted = !quoted;
        if (quoted) continue;
        if (ch === "{" || ch === "[") depth++;
        if ((ch === "}" || ch === "]") && --depth === 0) {
          try { JSON.parse(text.slice(match.index, i + 1)); return 1; }
          catch { break; }
        }
      }
    }
    return 0;
  }

  const action = (name: string, bytes: Uint8Array) => {
    add(name, { actions: 1, actionBytes: data(bytes).length, jsonCandidates: possibleJson(bytes) });
  };
  function query(service: string, path: string, request: Uint8Array, answer: Uint8Array) {
    const name = service + " " + path;
    const requestBytes = data(request).length, responseBytes = data(answer).length;
    if (path === "/pql-schema") return add(name, { schemaBytes: responseBytes });
    if (path !== "/pql" && path !== "/graphql") throw Error("Unknown query type");
    let repeated = 0;
    if (requestBytes + responseBytes <= limit) {
      for (const entry of previous) {
        if (entry.name === name && same(request, entry.request)) {
          repeated = +same(answer, entry.answer);
          previous.delete(entry);
          held -= entry.size;
          break;
        }
      }
      const size = requestBytes + responseBytes;
      while (held + size > limit || previous.size >= 32) {
        const oldest = previous.values().next();
        if (oldest.done) break;
        held -= oldest.value.size;
        previous.delete(oldest.value);
      }
      previous.add({ name, request: new Uint8Array(request), answer: new Uint8Array(answer), size });
      held += size;
    }
    add(name, { queries: 1, requestBytes, responseBytes, repeated, repeatedBytes: repeated * responseBytes,
      jsonCandidates: path === "/pql" ? possibleJson(request) + possibleJson(answer) : 0 });
  }
  const files = (name: string, operation: "read" | "write" | "stored", bytes: Uint8Array) => {
    if (!["read", "write", "stored"].includes(operation)) throw Error("Unknown file operation");
    add(name, { [operation + "Bytes"]: data(bytes).length });
  };
  const snapshot = (): PerformanceReport => ({
    version: 1, totals: { ...totals },
    groups: Array.from(groups, ([name, counters]) => ({ name, ...counters })),
  });
  return { add, action, query, files, snapshot };
}

function record(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

// A browser project is untrusted. Copy only known numeric counters and
// labels, ignore reported totals and never evaluate project-supplied code.
export function combineMeasurements(...parts: unknown[]): PerformanceReport {
  const meter = createMeter();
  for (const part of parts) {
    if (part == null) continue;
    if (!record(part) || part.version !== 1 || !Array.isArray(part.groups) || part.groups.length > 128)
      throw Error("Invalid performance report");
    const rows: unknown[] = part.groups;
    for (const row of rows) {
      if (!record(row) || typeof row.name !== "string") throw Error("Invalid performance report");
      meter.add(row.name, row);
    }
  }
  return meter.snapshot();
}

type Suite = { name: string; checks: readonly { name: string }[] };
export interface PerformanceRun {
  at: number;
  hash: string;
  performance?: PerformanceReport;
  suites?: readonly Suite[];
  partial?: boolean;
  discover?: boolean;
  error?: string;
  missingCounters?: boolean;
}

export function comparisonRuns(run: PerformanceRun, history: readonly PerformanceRun[]) {
  if (!run?.performance || !run.suites) return [];
  const scope = (suites: readonly Suite[]) =>
    JSON.stringify(suites.map(s => [s.name, s.checks.map(c => c.name)]));
  const selection = scope(run.suites);
  return history.filter(r => r.at < run.at && r.performance?.version === 1 &&
    r.suites && !r.error && !r.discover && r.partial === run.partial && scope(r.suites) === selection);
}
