import { inspectPerformance } from "./performance-panel.mjs";
import { fingerprint } from "./files.mjs";
import {
  chainPaths,
  previewPath,
  hasTests,
  testSession,
} from "./test-runner.mjs";

const $ = (key) => document.getElementById("tc-" + key);
const el = (tag, txt, cls = "") => {
  const node = document.createElement(tag);
  node.textContent = txt;
  node.className = cls;
  return node;
};
const btn = (txt, onclick, cls = "plain") =>
  Object.assign(el("button", txt, cls), { onclick });
const ms = (n) =>
  n >= 1000 ? (n / 1000).toFixed(2) + " s" : Math.round(n) + " ms";
const stamp = (n) => new Date(n).toLocaleString();
const historyKey = (key) => "test-reports/v1/" + key;
const info = (txt, cls = "") => {
  $("status").textContent = txt;
  $("status").className = cls;
};
const count = (r) =>
  r.discover
    ? r.total + " discovered"
    : r.passed +
      " passed" +
      (r.failed ? " · " + r.failed + " failed" : "") +
      (r.skipped ? " · " + r.skipped + " skipped" : "");
const pairs = (s, checks = s.checks) => checks.map((c) => [s.name, c.name]);
export function attachTests({
  current,
  stored,
  source,
  chain,
  preview,
  downloadBlob,
}) {
  const dialog = document.getElementById("test-center");
  let projects = [],
    selected,
    report,
    history = [],
    ticket = 0,
    controller,
    showHistory = false,
    session = testSession();
  async function remember(item, r) {
    const key = historyKey(item.key);
    const runs = [r, ...((await stored(key)) || [])].slice(0, 10);
    await stored(key, runs);
    if (!r.partial) {
      const { suites, performance, ...summary } = r;
      await stored(key + "/latest", summary);
    }
    return runs;
  }
  function controls() {
    const busy = !!controller;
    $("run").textContent = busy ? "Stop" : "Run all";
    $("run").className = busy ? "tc-stop" : "primary";
    $("run").disabled = !busy && !selected?.ready;
    $("discover").disabled = busy || !selected?.ready;
    $("export").disabled = !report || report.discover || busy;
    $("history").disabled = busy || !history.length;
    $("history").textContent = showHistory ? "Results" : "History";
    $("retry").hidden = !report?.failed || showHistory;
    $("retry").disabled = busy;
    $("find").disabled = $("state").disabled = busy || showHistory || !report;
    for (const b of dialog.querySelectorAll(
      "#tc-side button,#tc-list button,#tc-extra button",
    ))
      b.disabled = busy;
  }
  function renderSide() {
    const rail = $("side");
    rail.replaceChildren();
    for (const item of projects) {
      if (item.workspace) rail.append(el("div", "Workspace", "tc-eyebrow"));
      else if (!rail.querySelector(".tc-example"))
        rail.append(el("div", "Nested projects", "tc-eyebrow tc-example"));
      const b = btn("", () => choose(item));
      b.append(el("span", item.name));
      if (item.latest && item.hash === item.latest.hash) {
        const r = item.latest;
        const n = el(
          "small",
          r.error ? "Error" : r.passed + "/" + r.total,
          r.error || r.failed ? "tc-error" : r.skipped ? "tc-warn" : "tc-ok",
        );
        n.title = (r.error || count(r)) + " · " + stamp(r.at);
        b.append(n);
      }
      b.setAttribute("aria-current", String(item === selected));
      rail.append(b);
    }
    if (projects.some((p) => !p.workspace))
      rail.append(btn("Run nested projects", runAllProjects, "tc-batch"));
    controls();
  }
  function render() {
    const list = $("list");
    list.replaceChildren();
    $("summary").replaceChildren();
    if (showHistory) {
      for (const r of history) {
        const b = btn(
          "",
          () => {
            report = r;
            showHistory = false;
            resetFilter();
            info(
              "Saved run · " +
                stamp(r.at) +
                (r.hash !== selected.hash ? " · Source has changed" : ""),
              "tc-warn",
            );
            render();
          },
          "tc-record",
        );
        b.append(
          el("span", stamp(r.at)),
          el(
            "span",
            r.error ? "Error" : count(r),
            r.failed || r.error ? "tc-error" : "tc-ok",
          ),
          el("small", r.partial ? "Selection" : "Full run"),
          el("small", ms(r.wallMs)),
        );
        list.append(b);
      }
    } else if (report?.error) {
      list.append(el("pre", report.error, "tc-error"));
    } else if (!report) {
      const note = selected?.ready
        ? [
            "Explore your tests",
            "Discover suites to run one case, or run the complete project. Results stay on this device.",
          ]
        : [
            "Add your first suite",
            "Add tests/pside.json with an entry pointing at a browser test module, then choose Discover.",
          ];
      list.append(el("h4", note[0]), el("p", note[1]));
    } else {
      const r = report;
      const summary = $("summary");
      summary.append(
        el(
          "strong",
          count(r),
          r.discover
            ? ""
            : r.failed
              ? "tc-error"
              : r.skipped
                ? "tc-warn"
                : "tc-ok",
        ),
      );
      if (!r.discover && r.performance) {
        summary.append(btn("Performance", () => inspectPerformance({
          title: selected.name, run: r, history,
        }), "plain perf-open"));
      }
      if (!r.discover) {
        const prior = history.find(
          (old) =>
            !old.error &&
            !old.partial &&
            old.total === r.total &&
            old.at < r.at,
        );
        if (prior && !r.partial) {
          const diff = Math.round(r.testsMs - prior.testsMs);
          summary.append(
            el("small", (diff > 0 ? "+" : "") + diff + " ms vs prior tests"),
          );
        }
        for (const v of [
          r.partial ? "Selection" : "",
          r.assertions ? r.assertions + " assertions" : "",
          r.cached ? "Cached build" : ms(r.compileMs) + " build",
          ms(r.testsMs) + " tests",
          ms(r.wallMs) + " total",
        ])
          if (v) summary.append(el("span", v));
      }
      const query = $("find").value.trim().toLowerCase(),
        state = $("state").value;
      for (const s of r.suites) {
        const matches = s.checks.filter(
          (c) =>
            (!state || c.state === state) &&
            (!query || (s.name + " " + c.name).toLowerCase().includes(query)),
        );
        if (!matches.length) continue;
        const block = el("details", "");
        const failures = s.checks.filter((c) => c.state === "failed").length;
        block.open = !!(query || state || failures || r.suites.length === 1);
        const title = el("summary", "");
        const tally = r.discover
          ? s.chain
            ? "Scenario"
            : matches.length + (matches.length === 1 ? " case" : " cases")
          : s.checks.filter((c) => c.state === "passed").length +
            "/" +
            s.checks.length;
        const play = btn("Run", (e) => {
          e.preventDefault();
          run({ filter: pairs(s, matches) });
        });
        play.setAttribute("aria-label", "Run suite " + s.name);
        const label = el(
          "span",
          s.chain ? s.name + " · Bundled service Wasm" : s.name,
          "tc-suite",
        );
        title.append(
          label,
          el("small", tally, failures ? "tc-error" : r.discover ? "" : "tc-ok"),
          el("small", r.discover ? "" : ms(s.ms || 0)),
          play,
        );
        block.append(title);
        for (const c of matches) {
          const row = el("div", "", "tc-case");
          row.append(
            el(
              "span",
              {
                ready: "Ready",
                passed: "Pass",
                failed: "Fail",
                skipped: "Skip",
              }[c.state],
              "tc-" + c.state,
            ),
            el("span", c.name),
          );
          if (!s.chain) {
            const play = btn("Run", () => run({ filter: [[s.name, c.name]] }));
            play.setAttribute("aria-label", "Run test " + c.name);
            row.append(play);
          }
          block.append(row);
          if (c.error) block.append(el("pre", c.error, "tc-error"));
        }
        list.append(block);
      }
      if (!list.children.length)
        list.append(el("p", "No cases match these filters."));
      if (r.partial)
        list.append(btn("Show all tests", () => run({ discover: true })));
    }
    controls();
  }
  function resetFilter() {
    $("state").value = "";
    $("find").value = "";
    $("list").scrollTop = 0;
  }
  async function load(item) {
    item.hash = await fingerprint(item.files);
    item.ready = hasTests(item.files);
  }
  async function choose(item) {
    if (controller) return;
    const epoch = ++ticket;
    selected = item;
    report = null;
    history = [];
    showHistory = false;
    resetFilter();
    $("name").textContent = item.name;
    $("mode").textContent = item.prefix || "Working files";
    $("extra").replaceChildren();
    $("list").replaceChildren();
    $("summary").replaceChildren();
    info("Opening " + item.name + "…");
    renderSide();
    try {
      const rows = (await stored(historyKey(item.key))) || [];
      if (ticket !== epoch) return;
      history = rows;
      renderSide();
      report = history.find((r) => r.hash === item.hash && !r.partial) || null;
      const files = item.files;
      const path = previewPath(files);
      if (item.workspace) {
        for (const name of chainPaths(files))
          $("extra").append(
            btn("Inspect " + name, () => {
              dialog.close();
              chain(name);
            }),
          );
        if (path)
          $("extra").append(
            btn((item.artifacts ? "Run " : "Build and run ") + path, () => {
              dialog.close();
              preview();
            }),
          );
      }
      if (files.has("tests/pside.json")) {
        $("extra").append(
          btn("Edit manifest", () => {
            dialog.close();
            source(item.prefix + "tests/pside.json");
          }),
        );
        let entry;
        try {
          entry = JSON.parse(
            new TextDecoder().decode(files.get("tests/pside.json")),
          ).entry;
        } catch {}
        if (files.has(entry))
          $("extra").append(
            btn("Open test entry", () => {
              dialog.close();
              source(item.prefix + entry);
            }),
          );
      }
      info(
        report
          ? "Last full run · " + stamp(report.at)
          : item.ready
            ? "Ready · Local sandbox"
            : "No tests found in the current project.",
      );
      render();
    } catch (e) {
      if (ticket === epoch) {
        info(e.message, "tc-error");
        controls();
      }
    }
  }
  async function run({ discover = false, filter } = {}) {
    if (controller) {
      controller.abort();
      return;
    }
    const item = selected;
    controller = new AbortController();
    const signal = controller.signal;
    showHistory = false;
    resetFilter();
    report = null;
    $("list").replaceChildren();
    $("summary").replaceChildren();
    controls();
    try {
      const r = await session(item.files, {
        filter,
        signal,
        log: info,
        discover,
        artifacts: item.artifacts,
      });
      signal.throwIfAborted();
      report = r;
      if (!discover) {
        if (!filter) item.latest = r;
        history = await remember(item, r);
      }
      info(
        discover
          ? "Choose a suite or expand it to run a case."
          : stamp(r.at) +
              " · " +
              r.hash.slice(0, 10) +
              (filter ? " · Filtered run" : ""),
        r.failed ? "tc-error" : "",
      );
    } catch (e) {
      const stopped = signal.aborted;
      info(
        stopped ? "Stopped · No result saved" : String(e.message || e),
        "tc-error",
      );
      if (!stopped && !report && !discover) {
        report = {
          at: Date.now(),
          hash: item.hash,
          partial: !!filter,
          wallMs: 0,
          error: String(e.message || e),
          suites: [],
        };
        if (!filter) item.latest = report;
        history = await remember(item, report).catch(() => history);
      }
    } finally {
      controller = null;
      renderSide();
      render();
    }
  }
  async function runAllProjects() {
    if (controller) return;
    controller = new AbortController();
    const signal = controller.signal;
    const items = projects.filter((t) => !t.workspace);
    const summary = [];
    try {
      showHistory = false;
      $("list").replaceChildren();
      $("summary").replaceChildren();
      $("extra").replaceChildren();
      $("name").textContent = "Nested projects";
      $("mode").textContent = "Local sandbox";
      selected = null;
      report = null;
      history = [];
      renderSide();
      for (const item of items) {
        signal.throwIfAborted();
        const log = (s) =>
          info(
            summary.length +
              1 +
              "/" +
              items.length +
              " · " +
              item.name +
              " · " +
              s,
          );
        log("Opening…");
        try {
          item.latest = await session(item.files, { signal, log });
        } catch (e) {
          signal.throwIfAborted();
          item.latest = {
            error: String(e.message || e),
            at: Date.now(),
            hash: item.hash || "",
            wallMs: 0,
            suites: [],
          };
        }
        const r = item.latest;
        await remember(item, r);
        summary.push({ name: item.name, ...r });
        $("list").append(
          el(
            "div",
            item.name + " · " + (r.error || count(r) + " · " + ms(r.wallMs)),
            r.error || r.failed ? "tc-error tc-result" : "tc-result",
          ),
        );
        renderSide();
      }
      const sum = (k) => summary.reduce((n, r) => n + (r[k] || 0), 0);
      const errors = summary.filter((r) => r.error).length;
      info(
        items.length +
          " nested projects · " +
          sum("passed") +
          " passed · " +
          sum("failed") +
          " failed · " +
          sum("skipped") +
          " skipped · " +
          errors +
          " errors",
        errors || sum("failed") ? "tc-error" : "tc-ok",
      );
    } catch (e) {
      info(
        signal.aborted ? "Stopped · Completed runs were saved." : e.message,
        "tc-error",
      );
    } finally {
      controller = null;
      $("extra").append(
        btn("Export project results", () =>
          downloadBlob(
            new Blob([JSON.stringify(summary, null, 2)], {
              type: "application/json",
            }),
            "pside-projects.json",
          ),
        ),
      );
      controls();
    }
  }
  async function open() {
    if (dialog.open || controller) return;
    const workspace = current();
    if (!workspace) return;
    dialog.showModal();
    const token = ++ticket;
    selected = report = null;
    history = [];
    projects = [];
    for (const id of ["list", "summary", "extra", "side"])
      $(id).replaceChildren();
    controls();
    info("Reading project tests…");
    projects.push({ ...workspace, workspace: true, prefix: "" });
    const suffix = "tests/pside.json";
    for (const path of [...workspace.files.keys()].sort()) {
      if (!path.endsWith("/" + suffix)) continue;
      const prefix = path.slice(0, -suffix.length);
      if (!workspace.files.has(prefix + "pside.json")) continue;
      const files = new Map();
      for (const [file, data] of workspace.files)
        if (file.startsWith(prefix)) files.set(file.slice(prefix.length), data);
      let name = prefix.slice(0, -1);
      try {
        const label = JSON.parse(
          new TextDecoder().decode(files.get("pside.json")),
        ).name;
        if (typeof label === "string" && label.trim()) name = label;
      } catch {}
      projects.push({
        prefix,
        files,
        key: workspace.key + "/nested/" + prefix,
        name,
      });
    }
    dialog.classList.toggle("tc-single", projects.length === 1);
    await Promise.all(
      projects.map(async (item) => {
        await load(item);
        item.latest = await stored(historyKey(item.key) + "/latest");
      }),
    );
    if (!dialog.open || ticket !== token) return;
    await choose(projects[0]);
  }
  $("run").onclick = () => run();
  $("discover").onclick = () => run({ discover: true });
  $("history").onclick = () => {
    showHistory = !showHistory;
    render();
  };
  $("retry").onclick = () =>
    run({
      filter: report.suites.flatMap((s) =>
        pairs(
          s,
          s.checks.filter((c) => c.state === "failed"),
        ),
      ),
    });
  $("find").oninput = $("state").onchange = render;
  $("close").onclick = () => dialog.close();
  $("export").onclick = () =>
    downloadBlob(
      new Blob(
        [JSON.stringify({ project: selected.name, ...report }, null, 2)],
        { type: "application/json" },
      ),
      "pside-tests.json",
    );
  dialog.onclose = () => {
    ++ticket;
    controller?.abort();
  };
  const launch = () => open().catch((e) => info(e.message, "tc-error"));
  for (const key of ["open-tests", "mobile-tests"])
    document.getElementById(key).onclick = launch;
  return launch;
}
