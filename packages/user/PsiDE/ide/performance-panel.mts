import { comparisonRuns } from "./performance.mjs";
import type { PerformanceCounters, PerformanceReport, PerformanceRun } from "./performance.mjs";

interface LiveMeasurements {
  revision: number;
  baseline?: PerformanceReport;
  snapshot(): PerformanceReport;
  reset(baseline?: PerformanceReport): void;
}
type InspectorOptions = { title: string } & (
  | { run: PerformanceRun & { performance: PerformanceReport }; history?: readonly PerformanceRun[]; live?: never }
  | { live: LiveMeasurements; run?: never; history?: never }
);

const metrics: [keyof PerformanceCounters, string, "B"?][] = [
  ["actionBytes", "Action arguments", "B"],
  ["requestBytes", "Query requests", "B"],
  ["responseBytes", "Query responses", "B"],
  ["schemaBytes", "Schema downloads", "B"],
  ["actions", "Actions"],
  ["queries", "Queries"],
  ["repeated", "Unchanged responses"],
  ["repeatedBytes", "Repeated response bytes", "B"],
  ["jsonCandidates", "Possible embedded JSON"],
  ["scans", "Database scans"],
  ["visited", "Rows visited"],
  ["rows", "Rows returned by scans"],
  ["readBytes", "Files read", "B"],
  ["writeBytes", "Files written", "B"],
  ["storedBytes", "Stored content", "B"],
];
const node = <K extends keyof HTMLElementTagNameMap>(type: K, text?: string | null, style = "") => {
  const el = document.createElement(type);
  if (text != null) el.textContent = text;
  if (style) el.className = style;
  return el;
};
const number = (n: number) => n.toLocaleString();
const size = (n: number) => number(n) + " B";
const change = (n: number) => (n > 0 ? "+" : "") + number(n);
const stamp = (r: PerformanceRun) => new Date(r.at).toLocaleString() + " · " + r.hash.slice(0, 8);
function button(label: string, action: () => void) {
  const b = node("button", label);
  b.type = "button";
  b.onclick = action;
  return b;
}
function download(data: unknown) {
  const a = node("a");
  a.download = "pside-performance.json";
  a.href = URL.createObjectURL(new Blob([JSON.stringify(data, null, 2)], { type: "application/json" }));
  a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 1000);
}

// Live preview keeps one local baseline until the worker is restarted.
// Test runs can be compared even when the project's source has changed.
export function inspectPerformance({ title, run, history = [], live }: InspectorOptions) {
  const dialog = node("dialog", null, "perf-panel");
  dialog.setAttribute("aria-label", "Performance inspector");
  const header = node("div", null, "perf-bar");
  const close = button("Close", () => dialog.close());
  header.append(node("h2", "Performance"), close);
  const tools = node("div", null, "perf-bar");
  const main = node("div", null, "perf-data");
  const options = live ? [] : comparisonRuns(run, history);
  let reference: PerformanceRun | undefined = options[0];
  let baseline: PerformanceReport | undefined = live?.baseline ?? reference?.performance;
  let current: PerformanceReport;
  const save = button("Export JSON", () => download({
    version: 1, title, measuredAt: run?.at ?? Date.now(), source: run?.hash,
    current, baseline, baselineSource: reference?.hash, baselineAt: reference?.at,
  }));
  const draw = () => {
    current = live ? live.snapshot() : run.performance;
    main.replaceChildren();
    const total = current.totals, before = baseline?.totals;
    if (run?.missingCounters) main.append(node("p", "This SDK lacks counters for some chain steps. Totals cover measured steps only.", "perf-warn"));
    if (!current.groups.length) {
      main.append(node("p", live ? "Interact with the preview to record requests and actions." :
        "No byte samples in this run. Run a chain scenario or record encoded bytes with __psidePerf in a browser test."));
      return;
    }
    const cards = node("div", null, "perf-cards");
    for (const [key, label] of metrics.slice(0, 3)) {
      const item = node("div");
      item.append(node("span", label), node("strong", size(total[key])));
      if (before) {
        const diff = total[key] - before[key];
        item.append(node("span", change(diff) + " B" +
          (before[key] ? " (" + change(Math.round(100 * diff / before[key])) + "%)" : ""),
          diff > 0 ? "perf-warn" : diff < 0 ? "perf-good" : ""));
      }
      cards.append(item);
    }
    main.append(cards);
    if (total.jsonCandidates)
      main.append(node("p", "Possible JSON in " + number(total.jsonCandidates) +
        (total.jsonCandidates === 1 ? " binary payload. " : " binary payloads. ") + "Check the types in the operations below. User text can also match this heuristic.", "perf-warn"));
    function table(heading: string, columns: string[], rows: string[][]) {
      const t = node("table"), head = node("tr");
      t.append(node("caption", heading));
      for (const label of columns) head.append(node("th", label));
      t.append(head);
      for (const row of rows) {
        const tr = node("tr");
        for (const value of row) tr.append(node("td", value));
        t.append(tr);
      }
      const scroll = node("div", null, "perf-table");
      scroll.append(t);
      main.append(scroll);
    }
    const groups = [...current.groups].sort((a,b) => b.actionBytes + b.responseBytes + b.requestBytes -
      a.actionBytes - a.responseBytes - a.requestBytes);
    table("By operation", ["Operation", "Actions", "Args B", "Reads", "Sent B", "Received B", "JSON", "Rows visited"],
      groups.map(g => [g.name, ...[g.actions, g.actionBytes, g.queries, g.requestBytes, g.responseBytes,
        g.jsonCandidates, g.visited].map(number)]));
    const details = metrics.filter(([k]) => total[k] || before?.[k] || ["actions","queries","jsonCandidates"].includes(k));
    table("Run totals", before ? ["Metric", "Before", "Now", "Change"] : ["Metric","Now"],
      details.map(([k,label,unit]) => [label + (unit ? " (B)" : ""), ...(before ?
        [number(before[k]), number(total[k]), change(total[k] - before[k])] : [number(total[k])])]));
    main.append(node("p", "Body bytes exclude transaction and HTTP framing. Schema and stored bytes are separate. Live repeats compare up to 32 recent requests within 512 KiB. Browser tests report their own samples."));
  };
  if (live) {
    tools.append(button("Baseline & restart", () => { live.reset(live.snapshot()); dialog.close(); }),
      button("Clear", () => { live.reset(); baseline = undefined; draw(); }));
  } else if (options.length) {
    const label = node("label", "Compare with ");
    const select = node("select");
    for (const r of options) select.add(new Option(stamp(r)));
    select.add(new Option("No comparison"));
    select.onchange = () => {
      reference = options[select.selectedIndex];
      baseline = reference?.performance;
      draw();
    };
    label.append(select);
    tools.append(label);
  } else {
    tools.append(node("span", "Run the same cases again to compare."));
  }
  tools.append(save);
  dialog.append(header, node("p", title + (live ? " · Live preview" : " · " + stamp(run))), tools, main);
  document.body.append(dialog);
  draw();
  dialog.showModal();
  let seen = live?.revision;
  const timer = live && setInterval(() => {
    if (live.revision !== seen) { seen = live.revision; draw(); }
  }, 500);
  dialog.onclose = () => { if (timer) clearInterval(timer); dialog.remove(); };
}
