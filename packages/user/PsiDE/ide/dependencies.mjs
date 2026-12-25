// Runtime dependencies are public account names, never package installs.
// Only the application's deployment manifest is editable here.
import { linkedAccounts } from "./account-api.mjs";
const object = (value) =>
  value && typeof value === "object" && !Array.isArray(value);
const valid = (name) =>
  typeof name === "string" &&
  /^[a-z][a-z0-9-]{0,23}(?:\+[1-9]\d{0,2})?$/.test(name) &&
  !name.includes("--") &&
  !/-($|\+)/.test(name) &&
  Number(name.split("+")[1] || 0) <= 255;
const requireValid = (ok, message) => {
  if (!ok) throw Error(message);
};
const description = (service, client) => {
  if (service?.description) return service.description;
  const name = service?.package || client?.package;
  return name
    ? name + " · " + (client ? "Client plugin" : "Service")
    : "Declared by this project. No reference is available in this SDK.";
};

// Run only after JSON.parse. Track object keys to refuse ambiguous edits,
// including equivalent escaped keys which JSON.parse silently overwrites.
// Preserve all bytes outside the dependencies map (including large numbers).
function span(text, path) {
  const stack = [];
  let start,
    end,
    found = false,
    pending = false;
  for (const m of text.matchAll(/"(?:[^"\\]|\\.)*"(?:\s*:)?|[{}[\]]/g)) {
    const t = m[0];
    if (t[0] === '"') {
      if (!t.endsWith(":")) continue;
      const key = JSON.parse(t.slice(0, -1)),
        scope = stack.at(-1);
      requireValid(
        !scope.has(key),
        "Resolve duplicate keys in " + path + " first.",
      );
      scope.add(key);
      if (stack.length === 1 && key === "dependencies") pending = true;
    } else if (t === "{" || t === "[") {
      if (pending) {
        found = true;
        start = m.index;
        pending = false;
      }
      stack.push(new Set());
    } else {
      if (found && stack.length === 2 && end === undefined) end = m.index + 1;
      stack.pop();
    }
  }
  return { start, end };
}

function encodeManifest(text, path, deps) {
  const { start, end } = span(text, path);
  const indent = text.match(/\n([ \t]+)"/)?.[1] || "  ";
  const nl = text.includes("\r\n") ? "\r\n" : "\n";
  const value = JSON.stringify(
    Object.fromEntries(deps),
    null,
    indent,
  ).replaceAll("\n", nl + indent);
  const next =
    start === undefined
      ? text.slice(0, text.lastIndexOf("}")).trimEnd() +
        "," +
        nl +
        indent +
        '"dependencies": ' +
        value +
        nl +
        text.slice(text.lastIndexOf("}"))
      : text.slice(0, start) + value + text.slice(end);
  return new TextEncoder().encode(next);
}

export function dependencyPicker({
  files,
  index = {},
  clients = {},
  parts = [],
}) {
  const paths = ["psibase.json", "release/psibase.json"].filter((path) =>
    files.has(path),
  );
  requireValid(
    paths.length === 1,
    paths.length
      ? "Resolve the two psibase.json files before editing dependencies."
      : "Add psibase.json to this project first.",
  );
  const path = paths[0],
    snapshot = files.get(path).slice();
  let app, text;
  try {
    text = new TextDecoder("utf-8", { fatal: true }).decode(snapshot);
    app = JSON.parse(text);
  } catch {
    throw Error("Fix the JSON in " + path + " before editing dependencies.");
  }
  requireValid(
    object(app) && valid(app.account),
    "Set a valid app account in " + path + " first.",
  );
  span(text, path);
  const entries = new Map();
  const deps = Object.hasOwn(app, "dependencies") ? app.dependencies : {};
  requireValid(
    object(deps) || Array.isArray(deps),
    "Use a dependency map or an array of accounts in " + path + ".",
  );
  // An older list has no place for a reason. Migrate to the native map
  // when an edit is saved. Duplicate spellings must never lose metadata.
  for (const [raw, meta] of Array.isArray(deps)
    ? deps.map((n) => [n, {}])
    : Object.entries(deps)) {
    const name = typeof raw === "string" && raw.replace(/^@/, "");
    requireValid(
      valid(name) &&
        object(meta) &&
        (meta.reason == null || typeof meta.reason === "string") &&
        (meta.schema == null ||
          (typeof meta.schema === "string" &&
            /^[\da-f]{64}$/i.test(meta.schema))),
      "Fix the dependency entries in " + path + " before editing them.",
    );
    requireValid(
      !entries.has(name),
      "Resolve duplicate declarations of @" + name + " in " + path + ".",
    );
    entries.set(name, meta);
  }
  const linked = new Map(
    linkedAccounts(files, parts, index).map((row) => [row.name, row]),
  );
  const owned = new Set([
    app.account,
    ...parts
      .filter((p) => ["service", "query", "verify"].includes(p.role))
      .map((p) => p.account),
  ]);
  const rows = [
    ...new Set([
      ...Object.keys(index.accounts || {}),
      ...Object.keys(clients.accounts || {}),
      ...linked.keys(),
    ]),
  ]
    .filter(
      (name) =>
        valid(name) && !owned.has(name) && !owned.has(name.split("+")[0]),
    )
    .sort()
    .map((name) => {
      const service = Object.hasOwn(index.accounts || {}, name)
          ? index.accounts[name]
          : undefined,
        client = Object.hasOwn(clients.accounts || {}, name)
          ? clients.accounts[name]
          : undefined;
      const explicit = entries.has(name);
      const sources = (linked.get(name)?.sources || []).filter(
        (s) => s !== path,
      );
      return {
        name,
        explicit,
        sources,
        reason: entries.get(name)?.reason || "",
        description: description(service, client),
        package: service?.package || client?.package,
        version: service?.version || client?.version,
        available: !!(service || client),
      };
    });
  function apply(name, operation, reason = "") {
    const row = rows.find((r) => r.name === name);
    requireValid(
      row && ["add", "remove"].includes(operation),
      "Choose an external account from this SDK.",
    );
    const bytes = files.get(path);
    requireValid(
      bytes?.length === snapshot.length &&
        bytes.every((b, i) => b === snapshot[i]) &&
        !files.has(
          paths[0] === "psibase.json" ? "release/psibase.json" : "psibase.json",
        ),
      "The project changed. Reopen dependencies before saving.",
    );
    const next = new Map(entries);
    if (operation === "remove") {
      requireValid(
        next.delete(name),
        "This account is required by a component or package.",
      );
    } else {
      requireValid(
        row.available && !row.explicit,
        "This account is already declared or unavailable.",
      );
      const purpose = reason.trim();
      requireValid(
        [...purpose].length <= 160 && !/[\x00-\x1f\x7f-\x9f]/.test(purpose),
        "Use up to 160 characters on one line.",
      );
      next.set(name, purpose ? { reason: purpose } : {});
    }
    files.set(path, encodeManifest(text, path, next));
    return path;
  }
  return { path, account: app.account, rows, apply };
}

function el(tag, cls, text) {
  const out = document.createElement(tag);
  if (cls) out.className = cls;
  if (text !== undefined) out.textContent = text;
  return out;
}
function button(text, cls, click) {
  const b = el("button", cls, text);
  b.type = "button";
  b.onclick = click;
  return b;
}

export function showDependencies({
  files,
  index,
  clients,
  parts,
  changed,
  inspect,
}) {
  const dialog = el("dialog");
  dialog.id = "dependencies";
  dialog.setAttribute("aria-labelledby", "dependency-title");
  const head = el("div", "dep-head"),
    title = el("h2", "", "Account dependencies"),
    close = button("×", "plain", () => dialog.close());
  title.id = "dependency-title";
  close.setAttribute("aria-label", "Close dependencies");
  head.append(title, close);
  dialog.append(head);
  dialog.addEventListener("close", () => dialog.remove(), { once: true });
  document.body.append(dialog);
  let model;
  try {
    model = dependencyPicker({ files, index, clients, parts });
  } catch (e) {
    dialog.append(el("p", "dep-error", e.message));
    dialog.showModal();
    return dialog;
  }
  const { rows, path } = model;
  const linked = (row) => row.explicit || row.sources.length > 0;
  const search = el("input"),
    toolbar = el("div", "dep-tools"),
    body = el("div", "dep-body");
  search.type = "search";
  search.placeholder = "Search accounts";
  search.setAttribute("aria-label", "Search accounts");
  search.autofocus = true;
  const list = el("div", "dep-list");
  const detail = el("div", "dep-detail");
  const notice = el("div", "dep-error");
  notice.setAttribute("role", "alert");
  const footer = el("div", "dep-footer");
  const source = el("code", "", path);
  let projectOnly = false,
    selected,
    displayed = [];
  const drafts = new Map();
  const filter = button(
    "In project · " + rows.filter(linked).length,
    "",
    () => {
      projectOnly = !projectOnly;
      filter.setAttribute("aria-pressed", String(projectOnly));
      render();
    },
  );
  filter.setAttribute("aria-pressed", "false");
  const action = button("Add dependency", "primary", () => {
    if (!selected) return;
    try {
      model.apply(
        selected.name,
        selected.explicit ? "remove" : "add",
        drafts.get(selected.name),
      );
    } catch (e) {
      notice.textContent = e.message;
      return;
    }
    dialog.close();
    changed(path, selected.name);
  });
  action.id = "dependency-apply";
  toolbar.append(search, filter);
  body.append(list, detail);
  footer.append(
    source,
    button("Cancel", "plain", () => dialog.close()),
    action,
  );
  dialog.append(toolbar, body, notice, footer);

  function select(row) {
    selected = row;
    notice.textContent = "";
    detail.replaceChildren();
    for (const btn of list.querySelectorAll("button")) {
      const active = btn.dataset.dependency === row?.name;
      btn.setAttribute("aria-pressed", String(active));
      btn.tabIndex = active ? 0 : -1;
    }
    action.hidden = !row;
    if (!row) {
      detail.append(
        el("p", "dep-muted", "Try another search or show all SDK accounts."),
      );
      return;
    }
    const { name, explicit, sources, available } = row;
    const label = el(
      "div",
      "dep-label",
      [row.package, row.version].filter(Boolean).join("  ·  ") ||
        "Project account",
    );
    const heading = el("h3", "", "@" + name);
    detail.append(label, heading, el("p", "dep-about", row.description));
    if (inspect && available)
      detail.append(
        button("View API →", "plain dep-link", () => {
          dialog.close();
          inspect(name);
        }),
      );
    if (sources.length) {
      const refs = el("div", "dep-refs");
      refs.append(el("span", "dep-label", "Required by"));
      for (const s of sources) refs.append(el("code", "", s));
      detail.append(refs);
    }
    if (explicit) {
      action.className = "dep-remove";
      action.textContent = sources.length
        ? "Remove declaration"
        : "Remove dependency";
      if (row.reason) detail.append(el("p", "dep-purpose", row.reason));
      detail.append(
        el(
          "p",
          "dep-muted",
          sources.length
            ? "Removing the declaration keeps this account linked through its other references."
            : "Removing this entry changes only the app manifest.",
        ),
      );
    } else {
      action.className = "primary";
      action.textContent = sources.length
        ? "Add declaration"
        : "Add dependency";
      const prompt = el("label", "dep-purpose", "Purpose ");
      prompt.append(el("span", "dep-muted", "(optional)"));
      const input = el("input");
      input.placeholder = "How your app uses this account";
      input.value = drafts.get(name) || "";
      input.maxLength = 160;
      input.oninput = () => drafts.set(name, input.value);
      input.onkeydown = (e) => {
        if (e.key === "Enter" && !e.isComposing) action.click();
      };
      prompt.append(input);
      detail.append(
        prompt,
        el(
          "p",
          "dep-muted",
          "The App Store can show this purpose on your public listing.",
        ),
      );
    }
    action.disabled = !available && !explicit;
    detail.scrollTop = 0;
  }
  function render() {
    const query = search.value.trim().toLowerCase();
    const term = query.replace(/^@/, "");
    displayed = rows.filter(
      (r) =>
        (!projectOnly || linked(r)) &&
        (query.startsWith("@")
          ? [r.name]
          : [r.name, r.package, r.description, r.reason]
        ).some((s) => s?.toLowerCase().includes(term)),
    );
    if (term) displayed.sort((a, b) => score(b.name) - score(a.name));
    function score(name) {
      return name === term ? 2 : name.startsWith(term) ? 1 : 0;
    }
    list.replaceChildren();
    for (const row of displayed) {
      const b = button("", "dep-row", () => select(row));
      b.dataset.dependency = row.name;
      b.append(el("strong", "", "@" + row.name));
      if (linked(row))
        b.append(el("small", "", row.explicit ? "Declared" : "Required"));
      list.append(b);
    }
    if (!displayed.length)
      list.append(
        el(
          "p",
          "dep-muted",
          projectOnly && !term ? "No linked accounts." : "No matches.",
        ),
      );
    select(displayed[0]);
    list.scrollTop = 0;
  }
  dialog.addEventListener("keydown", (event) => {
    if (
      !displayed.length ||
      !["ArrowUp", "ArrowDown"].includes(event.key) ||
      !(event.target === search || list.contains(event.target))
    )
      return;
    event.preventDefault();
    const at = Math.max(
      0,
      Math.min(
        displayed.length - 1,
        displayed.indexOf(selected) + (event.key === "ArrowDown" ? 1 : -1),
      ),
    );
    select(displayed[at]);
    if (event.target !== search) list.children[at].focus();
    list.children[at].scrollIntoView({ block: "nearest" });
  });
  search.oninput = render;
  render();
  dialog.showModal();
  return dialog;
}
