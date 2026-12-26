import { buildThreads } from "./build-jobs.mjs";
// Only the trusted SDK worker reads and rebuilds an untrusted release. The
// editor receives plain results. Opening the source is a separate action.
export function verification({ current, save, open, network }) {
  const $ = (id) => document.getElementById(id),
    dialog = $("verification");
  const box = $("check-result"),
    headline = $("verify-status"),
    start = $("verify-run");
  const file = $("verify-input"),
    mode = $("verify-mode"),
    address = $("verify-network");
  let worker, timer, report, snapshot;
  function stop() {
    worker?.terminate();
    worker = null;
    clearTimeout(timer);
    start.disabled = false;
    start.textContent = "Verify";
    for (const el of dialog.querySelectorAll("select,input"))
      el.disabled = false;
  }
  const el = (tag, text, cls = "") => {
    const x = document.createElement(tag);
    x.textContent = text;
    x.className = cls;
    return x;
  };
  function clear() {
    report = snapshot = null;
    $("verify-download").hidden = $("verify-open").hidden = true;
    box.replaceChildren();
    headline.textContent = "";
    headline.className = "";
  }
  function update() {
    clear();
    $("network-fields").hidden = mode.value !== "network";
    file.hidden = mode.value !== "zip";
    $("verify-note").textContent =
      mode.value === "local"
        ? "Compare the last build with a clean rebuild of its source snapshot."
        : mode.value === "zip"
          ? "Select a release ZIP containing a source/ directory."
          : "Read the public App Store version and verify the complete folder by content ID. Some networks restrict public reads.";
  }
  function show(data, source) {
    stop();
    report = data;
    snapshot = source;
    headline.textContent = {
      verified: "Verified",
      partial: "Partial verification",
      mismatch: "Mismatch",
      unavailable: "Unable to verify",
    }[data.status];
    headline.className = data.status;
    $("verify-download").hidden = false;
    $("verify-open").hidden =
      !source?.has("pside.json") || mode.value === "local";
    box.append(el("p", data.summary));
    for (const reason of data.errors) box.append(el("p", reason, "changed"));
    for (const [label, value] of [
      ["Folder", data.cid],
      ["Bundle", data.bundle],
      ["Source", data.source],
      ["Release", data.release],
      ["SDK", data.sdk],
    ]) {
      if (!value) continue;
      const row = el("div", "", "hash-row");
      row.append(el("b", label), el("code", value));
      box.append(row);
    }
    const list = el("div", "", "checks-list");
    for (const entry of [...data.files].sort(
      (a, b) => (a.status === "match") - (b.status === "match"),
    )) {
      const row = el("details", ""),
        title = el("summary", "");
      title.append(el("span", entry.path), el("b", entry.status, entry.status));
      row.append(title);
      row.append(
        el("small", entry.kind + (entry.reason ? " · " + entry.reason : "")),
      );
      for (const [label, value] of [
        [
          entry.kind === "generated" ? "Rebuilt" : "Source copy",
          entry.expected,
        ],
        ["Supplied", entry.actual],
      ]) {
        if (value) row.append(el("code", label + "  " + value));
      }
      list.append(row);
    }
    box.append(list);
  }
  function fail(reason) {
    stop();
    clear();
    headline.className = "mismatch";
    headline.textContent = "Unable to verify";
    box.append(el("p", reason));
  }
  $("verify").onclick = () => {
    const built = current();
    mode.querySelector('[value="local"]').disabled = !built;
    mode.value = built ? "local" : "zip";
    if (!address.value) address.value = network() || "";
    update();
    dialog.showModal();
  };
  mode.onchange = update;
  for (const input of dialog.querySelectorAll("input")) input.oninput = clear;
  dialog.onclose = () => {
    stop();
    clear();
    file.value = "";
  };
  $("verify-close").onclick = () => dialog.close();
  $("verify-open").onclick = async () => {
    const src = snapshot;
    const label = (report.account || "App") + " · snapshot";
    dialog.close();
    await open(label, src);
  };
  $("verify-download").onclick = () =>
    save(
      new Blob([JSON.stringify(report, null, 2) + "\n"], {
        type: "application/json",
      }),
      "verification.json",
    );
  start.onclick = async () => {
    if (worker) {
      stop();
      headline.textContent = "Cancelled";
      return;
    }
    clear();
    const request = {};
    try {
      if (mode.value === "local") {
        if (!current()) throw Error("Build this project first.");
        request.files = current().files;
      } else if (mode.value === "network") {
        request.network = address.value.trim();
        request.account = $("verify-account").value.trim();
        if (!request.network || !request.account)
          throw Error("Enter the network and an app account or folder CID.");
      } else {
        const zip = file.files[0];
        if (!zip || zip.size > 67108864)
          throw Error("Choose a release ZIP up to 64 MiB.");
        // WebKit cannot dereference a local File from an opaque blob worker.
        // Read the selected file in the page, transfer only its bytes.
        request.zip = new Uint8Array(await zip.arrayBuffer());
        if (
          !dialog.open ||
          file.files[0] !== zip ||
          worker ||
          mode.value !== "zip"
        )
          return;
      }
      start.textContent = "Cancel";
      for (const el of dialog.querySelectorAll("select,input"))
        el.disabled = true;
      headline.textContent = "Starting an isolated build…";
      const job = (worker =
        globalThis.startPsiWorker?.() ??
        new Worker(new URL("./worker.mjs", import.meta.url), {
          type: "module",
        }));
      timer = setTimeout(
        () => fail("Verification exceeded fifteen minutes."),
        900000,
      );
      job.onmessage = ({ data }) => {
        if (worker !== job) return;
        if (data.progress) headline.textContent = data.progress;
        if (data.error) fail(data.error);
        if (data.report) show(data.report, data.source);
      };
      job.onerror = (e) => {
        if (worker === job) fail(e.message || "Verification worker stopped.");
      };
      job.postMessage(
        { verify: request, buildThreads: buildThreads() },
        request.zip ? [request.zip.buffer] : [],
      );
    } catch (e) {
      fail(e.message);
    }
  };
}
