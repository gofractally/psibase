import { fromScenarios, renderReport } from "./efficiency.mjs";
// Rendering is deliberately separate from the runner. Service results, project
// names, scripts and errors are data, never markup in the editor.
const $ = (name) => document.getElementById("chain-" + name);
function item(tag, label, className = "") {
  const el = document.createElement(tag);
  el.className = className;
  el.textContent = label;
  return el;
}
function outcome(step) {
  return !step.ok ? "failed" : step.refused != null ? "refused" : "passed";
}
function counts(steps) {
  const tally = { passed: 0, refused: 0, failed: 0 };
  for (const step of steps) tally[outcome(step)]++;
  $("counts").replaceChildren();
  for (const [label, n] of Object.entries({ checks: steps.length, ...tally })) {
    const box = item("div", "", label);
    box.append(item("b", n), item("span", label));
    if (label === "refused")
      box.title = "The service rejected the action as expected";
    $("counts").append(box);
  }
  return tally;
}
function stepRow(step, index) {
  const state = outcome(step);
  const row = item("details", "", "chain-step " + state);
  row.dataset.outcome = state;
  row.open = !step.ok;
  const title = item("summary", "");
  const actor = String(step.actor || "");
  title.append(
    item("span", String(index + 1).padStart(2, "0"), "chain-ordinal"),
    item("span", step.name),
    item("code", /^[a-z][a-z0-9-]*$/.test(actor) ? "@" + actor : actor),
    item(
      "span",
      { passed: "Pass", refused: "Refused", failed: "Failed" }[state],
      "chain-badge",
    ),
  );
  row.append(title);
  const body = item("div", "", "chain-detail");
  if (step.error) body.append(item("div", step.error, "chain-error"));
  if (step.refused != null)
    body.append(
      item(
        "div",
        (step.ok ? "Expected refusal · " : "Service refusal · ") + step.refused,
        "chain-refusal",
      ),
    );
  if (step.answer != null || step.returns?.some(Boolean)) {
    const data = step.answer ?? step.returns;
    body.append(item("pre", JSON.stringify(data, null, 2), "chain-answer"));
  }
  if (step.trace?.length) {
    const calls = item("div", "", "chain-calls");
    // Large traces repeat database calls. Keep every call in the downloaded
    // report and group only adjacent identical calls in this view.
    const trace = step.trace;
    for (let i = 0; i < trace.length; ) {
      const start = i++;
      while (i < trace.length && trace[i] === trace[start]) i++;
      const count = i - start;
      calls.append(
        item("code", trace[start] + (count > 1 ? " ×" + count : "")),
      );
    }
    body.append(calls);
  }
  body.append(
    item(
      "div",
      [
        [step.changes, "change"],
        [step.events, "event"],
        [step.queries, "query"],
      ]
        .map(
          ([n, label]) =>
            (n ?? 0) +
            " " +
            (n === 1 ? label : label === "query" ? "queries" : label + "s"),
        )
        .join("  ·  "),
    ),
  );
  row.append(body);
  return row;
}
function manifest(report) {
  const body = $("manifest-data");
  body.replaceChildren();
  $("manifest").open = false;
  const services = report.services || [];
  const queries = report.results.reduce((n, s) => n + (s.queries || 0), 0);
  const events =
    report.events ?? report.results.reduce((n, s) => n + (s.events || 0), 0);
  $("manifest-title").textContent =
    services.length +
    " service hashes · " +
    events +
    " events · " +
    queries +
    " queries";
  const clock = new Date(report.clock * 1000);
  const meta = item("dl", "");
  for (const [name, value] of [
    ["Kit", report.kit],
    ["Chain ID", report.chainId],
    ["Block", report.block],
    [
      "Clock",
      Number.isFinite(+clock)
        ? clock.toISOString().replace("T", " ").replace(".000Z", " UTC")
        : null,
    ],
    ["Run digest", report.digest],
  ]) {
    if (value != null) meta.append(item("dt", name), item("dd", value));
  }
  body.append(meta);
  for (const service of services) {
    const entry = item("div", "", "chain-service");
    entry.append(
      item("b", service.account),
      item("span", service.version + " · SHA-256"),
      item("code", service.sha256),
    );
    body.append(entry);
  }
}
function filter() {
  const value = $("filter").value;
  let shown = 0;
  for (const row of $("steps").children) {
    row.hidden = value !== "all" && row.dataset.outcome !== value;
    if (!row.hidden) shown++;
  }
  $("empty").hidden = shown > 0;
}

export function attachChainPanel({
  current,
  editScenario,
  focusScenario,
  downloadBlob,
}) {
  const dialog = $("dialog");
  let source, controller, report;
  function status(message, state = "") {
    $("status").textContent = message;
    $("status").className = state;
  }
  function controls() {
    $("run").textContent = controller
      ? "Cancel"
      : report
        ? "Run again"
        : "Run tests";
    $("run").className = controller ? "cancel" : "primary";
    $("edit").disabled = !!controller;
    $("source").disabled = !!controller;
    $("download").hidden = !report;
    $("result").hidden = !report?.results?.length;
  }
  function reset() {
    report = null;
    renderReport("chain-efficiency");
    $("steps").replaceChildren();
    $("manifest-data").replaceChildren();
    controls();
  }
  function cancel() {
    if (!controller) return;
    controller.abort();
    controller = null;
    status("Cancelled. Run again to start with fresh state.");
    controls();
  }
  $("source").onchange = () => open($("source").value);
  function open(selected) {
    const next = current(typeof selected === "string" ? selected : undefined);
    $("source").replaceChildren(...next.paths.map(name => new Option(name, name)));
    $("source").hidden = next.paths.length < 2;
    $("path").hidden = !$("source").hidden;
    if (next.path) $("source").value = next.path;
    const bundled = next.script == null;
    $("project").textContent = next.project;
    $("path").textContent = bundled
      ? "Bundled tests/chain.json"
      : next.path;
    $("edit").textContent = bundled ? "Edit in Tickets" : "Edit scenario";
    $("command").textContent = bundled
      ? "clpsi pside test tickets"
      : "clpsi pside test file " + next.path;
    if (source?.path !== next.path || source?.script !== next.script || source?.project !== next.project) {
      reset();
      status(
        bundled
          ? "Ready to run the Tickets scenario."
          : "Ready to run the current project’s scenario.",
      );
    }
    source = next;
    if (!dialog.open) dialog.showModal();
    dialog.scrollTop = 0;
  }
  async function run() {
    if (controller) return cancel();
    const job = (controller = new AbortController());
    reset();
    status("Running local service tests…", "running");
    try {
      if (source.script != null && !source.script.trim())
        throw Error(
          source.path + " is empty. Enter a scenario before running.",
        );
      const { runChain } = await import("./chain.mjs");
      if (job.signal.aborted) return;
      const result = await runChain(source.script, job.signal);
      if (job.signal.aborted) return;
      const steps = result.results || [];
      const tally = counts(steps);
      if (steps.length) manifest(result);
      $("filter").value = "all";
      $("steps").replaceChildren(...steps.map(stepRow));
      filter();
      const passed = result.ok && steps.length && !tally.failed;
      status(
        passed
          ? "All checks passed" +
              (result.nativeParity ? " · Matched native psitest" : "") +
              (tally.refused
                ? " · " +
                  tally.refused +
                  " expected refusal" +
                  (tally.refused > 1 ? "s" : "")
                : "")
          : result.error || "A check failed. Expand its trace for details.",
        passed ? "passed" : "failed",
      );
      report = result;
      renderReport("chain-efficiency",fromScenarios(result));
    } catch (err) {
      if (!job.signal.aborted) status(err.message || String(err), "failed");
    } finally {
      if (job === controller) {
        controller = null;
        controls();
      }
    }
  }
  $("run").onclick = run;
  $("filter").onchange = filter;
  $("download").onclick = () => {
    if (!report) return;
    const data = JSON.stringify(report, null, 2) + "\n";
    downloadBlob(
      new Blob([data], { type: "application/json" }),
      "pside-chain-report.json",
    );
  };
  $("edit").onclick = async () => {
    $("run").disabled = true;
    $("edit").disabled = true;
    try {
      await editScenario(source.path);
      dialog.close();
      focusScenario();
    } catch (err) {
      status(err.message || String(err), "failed");
    } finally {
      $("run").disabled = false;
      controls();
    }
  };
  dialog.onclose = cancel;
  window.addEventListener("pagehide", cancel);
  document.getElementById("chain").onclick = open;
  document.getElementById("mobile-chain").onclick = open;
  return open;
}
