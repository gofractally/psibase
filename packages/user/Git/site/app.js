import { installOffline } from "./install.mjs";
import { deviceCall, saveDevice, keepBranch } from "./offline-local.mjs";
import { saveVersion } from "./versions.mjs";
import { switchBranch } from "./git.mjs";
import { checkoutGit, createBranch, bundle } from "./git.mjs";
import { fetchGit, pushGit } from "./git-exchange.mjs";
import { unifiedDiff } from "./git-diff.mjs";
import { verifyCommit } from "./verify.mjs";

const $ = (id) => document.getElementById(id),
  offline = !!document.querySelector('meta[name="git-offline"]'),
  plugin = offline
    ? null
    : (await import("/common/common-lib.js")).clientPlugin();
// Prepared once by the SDK from the plugin's published schema. Offline
// copies have no Home stream and never request the account query.
const query = plugin?.live ? (await import("./live-query.mjs")).query : null;
const react = await Promise.all([
  import("./react.mjs"),
  import("./react-dom-client.mjs"),
]).catch(() => null); // Older standalone assemblies use the device list.
const h = react?.[0].createElement;
const sidebar = react?.[1].createRoot(document.getElementById("repos"));
let local = offline, projects = [], stream, deferred;

let session,
  epoch = 0,
  name,
  info,
  repo,
  signature,
  selectedOid,
  shownKey;
const node = (tag, text = "", cls = "") => {
  const el = document.createElement(tag);
  el.className = cls;
  el.textContent = text;
  return el;
};
function notice(s, error = false) {
  const el = $($("drawer").open ? "notice" : "status");
  el.textContent = s;
  el.classList.toggle("error", error);
}
function run(fn) {
  return async (e) => {
    e?.preventDefault();
    const current = session;
    const el = e?.currentTarget;
    if (el instanceof HTMLButtonElement) el.disabled = true;
    try {
      notice("");
      await fn(e);
    } catch (err) {
      if (current === session)
        notice(err.message || "Git request failed.", true);
    } finally {
      if (el instanceof HTMLButtonElement) el.disabled = false;
    }
  };
}
function tied(expected) {
  return async (method, args = {}) => {
    if (!expected || session !== expected) throw Error("Your session changed.");
    const result = await plugin.callAs(expected.user, method, args);
    if (expected !== session) throw Error("Your session changed.");
    return result;
  };
}
function api() {
  return local ? deviceCall : accountCall();
}
function accountCall() {
  const call = tied(session);
  return async (request) =>
    JSON.parse(await call("repository", { request: JSON.stringify(request) }));
}
function dialog(id, title) {
  for (const which of [
    "identity",
    "sharing",
    "detail",
    "apps-panel",
    "save-form",
  ])
    $(which).hidden = which !== id;
  $("drawer-title").textContent = title;
  $("notice").textContent = "";
  $("drawer").showModal();
}
$("close").onclick = () => $("drawer").close();
function review(message, enterName = false) {
  const at = epoch;
  const dialog = $("review"),
    field = $("answer");
  $("question").textContent = message;
  field.hidden = !enterName;
  field.value = "";
  return new Promise((resolve) => {
    dialog.returnValue = "";
    $("cancel").onclick = () => dialog.close();
    $("approve").onclick = () => dialog.close("yes");
    dialog.onclose = () =>
      resolve(
        at === epoch &&
          dialog.returnValue === "yes" &&
          (enterName ? field.value.trim() : true),
      );
    dialog.showModal();
    if (enterName) field.focus();
    else $("cancel").focus();
  });
}
function reset() {
  unwatch();
  showRepositories([]);
  $("review").close();
  ++epoch;
  session = null;
  name = repo = signature = info = null;
  shownKey = "";
  $("drawer").close();
  $("key").value = "";
  $("requests").hidden = true;
  $("save-form").reset();
  $("save").disabled = true;
  $("who").textContent = "";
  for (const id of [
    "creators",
    "requests",
    "history",
    "grants",
    "directory",
    "changes",
    "verification",
    "verification-result",
    "author",
    "title",
    "size",
    "branch",
  ])
    $(id).replaceChildren();
  $("repo").hidden = true;
  $("empty").hidden = false;
}
function groups(list) {
  return [
    ["My projects", list.filter((key) => !key.includes("/"))],
    ["Created by apps", list.filter((key) => key.includes("/"))],
  ].filter(([, keys]) => keys.length);
}
function Repositories({ list, selected, active }) {
  return groups(list).flatMap(([title, keys]) => [
    h("small", { key: ":" + title }, title),
    ...keys.sort().map((key) => h("button", {
      key,
      className: selected === key ? "selected" : "",
      "aria-pressed": selected === key,
      onClick: run(() => active === session && select(key)),
    }, key)),
  ]);
}
function showRepositories(list) {
  projects = list;
  if (sidebar) {
    sidebar.render(h(Repositories, { list, selected: name, active: session }));
    return;
  }
  $("repos").replaceChildren();
  for (const [title, keys] of groups(list)) {
    $("repos").append(node("small", title));
    for (const key of keys.sort()) {
      const button = node("button", key);
      if (key === name) button.classList.add("selected");
      button.onclick = run(() => select(key));
      $("repos").append(button);
    }
  }
}
function unwatch() {
  const old = stream;
  stream = deferred = null;
  old?.stop?.();
}
function follow(key = "", branch) {
  unwatch();
  const current = (stream = { key, branch });
  const failed = (message) => {
    if (current !== stream) return;
    unwatch();
    notice(message || "Git updates ended. Open My account to reconnect.", true);
  };
  const stop = plugin.live(
    query.request({ name: key }),
    (item) => {
      if (stream !== current) return;
      try {
        const { data, errors } = query.read(item.answer);
        if (!data || errors?.length) throw Error(errors?.[0]?.message || "Git data unavailable.");
        reconcile(current, data);
      } catch (error) {
        failed(error.message);
      }
    },
    failed,
  );
  if (stream === current) current.stop = stop;
  else stop();
}
function reconcile(current, data) {
  const list = data.repositories;
  const policy = JSON.stringify([list, data.creators, data.requests]);
  if (current.policy !== policy) {
    current.policy = policy;
    showRepositories(list);
    creators(data);
    renderRequests(list, data);
  }
  if (!current.key) {
    if (!list.length) notice("No repositories yet.");
    else if (!name) run(() => select(list[0]))();
    return;
  }
  if (data.repository?.name !== name) throw Error("Repository unavailable.");
  const selected = data.repository;
  const next = {
    name, bytes: Number(selected.bytes), write: true,
    refs: Object.fromEntries(selected.refs.map((r) => [r.branch, r.oid])),
    grants: Object.fromEntries(selected.grants.map((r) => [r.app, r.access])),
  };
  if (info && info.name === name) {
    if (JSON.stringify(info.grants) !== JSON.stringify(next.grants)) {
      info.grants = next.grants;
      grants();
    }
    info.bytes = next.bytes;
    showSize();
    if (JSON.stringify(info.refs) === JSON.stringify(next.refs)) {
      deferred = null;
      return;
    }
    // Keep the actual parent of any draft or confirmation stable. Save
    // checks the old head, so a competing commit cannot be overwritten.
    if ($("drawer").open || $("review").open || saving) {
      deferred = { current, data };
      notice("Branches changed. Close this dialog to see the latest versions.");
      return;
    }
  }
  const branch = $("branch").value || current.branch;
  run(() => display(next, branch, ++epoch))();
}
function resume() {
  if (saving || $("drawer").open || $("review").open) return;
  const held = deferred;
  deferred = null;
  if (held && held.current === stream) reconcile(stream, held.data);
}
$("drawer").addEventListener("close", resume);
$("review").addEventListener("close", resume);
async function refresh(wanted) {
  if (!local && query) return wanted ? select(wanted) : follow();
  const version = ++epoch;
  const call = api();
  const list = await call({ op: "list" });
  if (version !== epoch) return;
  showRepositories(list);
  if (!local) await permissions(list, version);
  if (version !== epoch) return;
  if (list.length) await select(list.includes(wanted) ? wanted : list[0]);
  else notice("No repositories yet.");
}
async function select(key, branch) {
  const version = ++epoch;
  repo = info = null;
  name = key;
  showRepositories(projects);
  $("history").replaceChildren();
  $("branch").replaceChildren();
  $("fork").disabled =
    $("export").disabled =
    $("share").disabled =
    $("pin").disabled =
    $("save").disabled =
      true;
  $("repo").hidden = true;
  if (!local && query) return follow(key, branch);
  const current = await api()({ op: "refs", name });
  if (version !== epoch) return;
  return display(current, branch, version);
}
function showSize() {
  $("size").textContent =
    (info.bytes / 1024).toLocaleString(undefined, {
      maximumFractionDigits: 1,
    }) + " KiB";
}
async function display(current, branch, version) {
  repo = null;
  info = current;
  $("empty").hidden = true;
  $("repo").hidden = false;
  $("title").textContent = name;
  showSize();
  $("history").replaceChildren();
  $("fork").disabled = $("export").disabled = $("pin").disabled = $("save").disabled = true;
  $("share").disabled = false;
  const branches = Object.keys(info.refs);
  $("branch").replaceChildren(...branches.map((b) => new Option(b, b)));
  $("intro").hidden = !!branches.length;
  $("branch").disabled = !branches.length;
  if (!branches.length) {
    $("save").disabled = false;
    notice("Ready for your first version.");
    return;
  }
  $("branch").value = branches.includes(branch)
    ? branch
    : branches.includes("main")
      ? "main"
      : branches[0];
  notice("Checking Git objects…");
  const loaded = local
    ? switchBranch(info.snapshot, $("branch").value)
    : await fetchGit(api(), name, $("branch").value);
  if (version !== epoch) return;
  repo = loaded;
  $("status").classList.remove("error");
  $("status").textContent =
    repo.history.length +
    (repo.history.length === 1 ? " version" : " versions") +
    " · " +
    branches.length +
    (branches.length === 1 ? " branch" : " branches");
  $("fork").disabled =
    $("export").disabled =
    $("save").disabled =
    $("pin").disabled =
      false;
  $("history").replaceChildren(
    ...repo.history.map((h) => {
      const b = node("button", "", "revision"),
        desc = node("span");
      desc.append(
        node("strong", h.message.split("\n")[0] || "Untitled commit"),
        node(
          "small",
          h.author + " · " + new Date(h.epoch * 1000).toLocaleString(),
        ),
      );
      b.append(desc, node("code", h.oid.slice(0, 9)));
      b.onclick = run(() => details(h));
      return b;
    }),
  );
}
async function details(h) {
  const current = repo;
  selectedOid = h.oid;
  signature = null;
  $("restore").hidden = h.oid === current.head;
  dialog("detail", h.message.split("\n")[0]);
  $("author").textContent = h.author + " · " + h.oid;
  $("verification").textContent = "Checking signature…";
  $("changes").replaceChildren();
  $("verification-result").textContent = "";
  $("account-lookup").hidden = true;
  const result = await verifyCommit(current.objects.get(h.oid).bytes).catch(
    (err) => ({ status: err.message }),
  );
  if (current !== repo || selectedOid !== h.oid) return;
  signature = result;
  $("verification").textContent = [result.status, result.fingerprint]
    .filter(Boolean)
    .join(" · ");
  if (result.key && !local) {
    $("account-lookup").hidden = false;
    $("principal").value = session.user;
  }
  const before = h.parents.length
    ? (await checkoutGit(current, h.parents[0])).files
    : new Map();
  const after = (await checkoutGit(current, h.oid)).files;
  if (current !== repo || selectedOid !== h.oid) return;
  for (const file of new Set([...before.keys(), ...after.keys()])) {
    const l = before.get(file),
      r = after.get(file);
    if (l && r && l.length === r.length && l.every((b, i) => r[i] === b))
      continue;
    const row = node("details");
    row.append(node("summary", (!l ? "+ " : !r ? "− " : "~ ") + file));
    row.ontoggle = () => {
      if (!row.open || row.childElementCount > 1) return;
      let patch;
      try {
        const read = (v) => {
          if (!v) return;
          if (v.length > 100000 || v.includes(0)) throw Error();
          return new TextDecoder("utf-8", { fatal: true }).decode(v);
        };
        patch = unifiedDiff(read(l), read(r));
      } catch {
        patch = "Large or binary file";
      }
      row.append(node("pre", patch));
    };
    $("changes").append(row);
  }
}
$("new").onsubmit = run(async () => {
  const name = $("name").value.trim();
  await api()({ op: "create", name });
  $("name").value = "";
  await refresh(name);
});
$("branch").onchange = run(() => select(name, $("branch").value));
async function fork(oid) {
  const branch = await review("New branch name", true);
  if (!branch) return;
  if (Object.hasOwn(info.refs, branch))
    throw Error("This branch already exists.");
  const next = createBranch(repo, branch, oid);
  if (local) await saveDevice(name, next, info.snapshot);
  else await pushGit(api(), name, next);
  $("drawer").close();
  await select(name, branch);
}
$("fork").onclick = run(() => fork(repo.head));
$("branch-here").onclick = run(() => fork(selectedOid));
$("export").onclick = run(async () => {
  const current = repo,
    call = api();
  let all = current;
  for (const b of local ? [] : Object.keys(info.refs)) {
    if (b === current.branch) continue;
    const branch = await fetchGit(call, name, b);
    const { importGit, pointBranch } = await import("./git.mjs");
    all = pointBranch(await importGit(all, branch), b, branch.head);
  }
  const bytes = await bundle(all);
  if (current !== repo) return;
  const a = node("a");
  a.download = name.replaceAll("/", "-") + ".bundle";
  a.href = URL.createObjectURL(new Blob([bytes]));
  a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 10000);
});
function grants() {
  $("grants").replaceChildren(
    ...Object.entries(info.grants).map(([app, access]) => {
      const row = node("div", "", "entry line heading"),
        b = node("button", "Revoke");
      b.onclick = run(() => update(app, "none"));
      row.append(node("span", "@" + app + " · " + access), b);
      return row;
    }),
  );
}
async function update(app, access) {
  const updated = await api()({ op: "grant", name, app, access });
  if (name !== updated.name) return;
  if (!query) {
    info = updated;
    grants();
    await permissions(await api()({ op: "list" }), epoch);
  }
  notice("App access updated.");
}
$("share").onclick = run(() => {
  dialog("sharing", "App access · " + name);
  grants();
});
$("grant").onsubmit = run(() =>
  update($("app").value.trim(), $("access").value),
);
const keys = async (account) =>
  JSON.parse(await tied(session)("registered_keys", { account }));
$("account-lookup").onsubmit = run(async () => {
  const account = $("principal").value.trim(),
    sig = signature;
  const match = (await keys(account)).find(
    (r) => r.account === account && r.key === sig.key,
  );
  if (signature === sig)
    $("verification-result").textContent = !match
      ? "No matching key for @" + account
      : match.revoked != null
        ? "Revoked at block " + match.revoked
        : "Currently registered by @" +
          account +
          " since block " +
          match.registered;
});
async function directory() {
  const entries = await keys(session.user);
  $("register").disabled = entries.some((e) => e.key === shownKey);
  $("directory").replaceChildren(
    ...entries.map((entry) => {
      const row = node("div", "", "entry");
      row.append(
        node("code", entry.key),
        node(
          "p",
          "Registered at block " +
            entry.registered +
            (entry.revoked != null ? " · revoked at " + entry.revoked : ""),
        ),
      );
      if (entry.revoked == null) {
        const revoke = node("button", "Revoke on chain");
        revoke.onclick = run(() => publish(entry.key, true));
        row.append(revoke);
      }
      return row;
    }),
  );
  if (!entries.length) $("directory").textContent = "No registered keys.";
}
async function publish(key, revoke) {
  if (
    !key ||
    !(await review(
      revoke
        ? "Permanently revoke this key on this network?"
        : "Publish your Git public key on this network?",
    ))
  )
    return;
  await tied(session)("publish_key", { expected: key, revoke });
  notice("Account transaction submitted.");
  await directory();
}
$("keys").onclick = run(async () => {
  dialog("identity", "Signing keys");
  $("directory").textContent = "";
  $("key").value = shownKey = "";
  $("register").disabled = true;
  $("key").value = shownKey = await tied(session)("public_key");
  await directory();
});
$("register").onclick = run(() => publish(shownKey, false));
$("copy").onclick = run(async () => {
  if (!shownKey) return;
  await navigator.clipboard.writeText(shownKey);
  notice("Public key copied.");
});
function view(device) {
  unwatch();
  local = offline || device;
  ++epoch;
  repo = info = name = signature = null;
  $("drawer").close();
  $("refresh").hidden = !local && !!query;
  showRepositories([]);
  $("requests").replaceChildren();
  $("requests").hidden = true;
  $("repo").hidden = true;
  $("empty").hidden = false;
  $("views").hidden = offline;
  $("keys").hidden = $("share").hidden = $("apps").hidden = local;
  $("account").classList.toggle("selected", !local);
  $("local").classList.toggle("selected", local);
  $("pin").hidden = offline;
  $("forget").hidden = !local;
  $("pin").textContent = local ? "Copy to my account" : "Keep offline";
  $("where").textContent = local
    ? "Anyone using this browser profile can open offline copies. Changes stay here until you copy them back. Download a backup before clearing site data."
    : "Your repositories and app permissions stay on this device. Choose Keep offline to work without signing in. Download a backup before clearing site data.";
  return refresh();
}
$("local").onclick = run(() => view(true));
$("account").onclick = run(() => view(false));
$("refresh").onclick = run(() => refresh(name));
$("save").onclick = run(() => {
  $("save-form").reset();
  dialog("save-form", "Save a version in " + name);
});
let saving = false;
async function record(restore) {
  if (saving) return;
  const version = epoch,
    previous = info.snapshot;
  const call = api(),
    key = name,
    base = repo,
    device = local;
  const author = device
    ? "Offline user <local@device.invalid>"
    : session.user + " <" + session.user + "@psibase.invalid>";
  let files, message;
  saving = true;
  try {
    if (restore) {
      if (
        !(await review(
          "Restore every file from this version? Your current version will remain in history.",
        ))
      )
        return;
      message = "Restore " + restore.slice(0, 9);
    } else {
      const picked = Array.from($("files").files);
      if (
        picked.length > 500 ||
        picked.some((f) => f.size > 8 * 1024 * 1024) ||
        picked.reduce((n, f) => n + f.size, 0) > 32 * 1024 * 1024
      )
        throw Error("Choose up to 500 files of 8 MiB each and 32 MiB total.");
      files = new Map();
      message =
        $("note").value.trim() ||
        "Save " +
          (picked.length === 1 ? picked[0].name : picked.length + " files");
      for (const f of picked) {
        if (files.has(f.name)) throw Error("Choose distinct file names.");
        files.set(f.name, new Uint8Array(await f.arrayBuffer()));
      }
    }
    if (version !== epoch) return;
    const next = await saveVersion({
      call,
      name: key,
      repo: base,
      author,
      message,
      files,
      restore,
      persist: device
        ? (updated) => saveDevice(key, updated, previous)
        : undefined,
    });
    if (version !== epoch) return;
    $("drawer").close();
    await select(key, next.branch);
  } finally {
    saving = false;
    resume();
  }
}
$("save-form").onsubmit = run(() => record());
$("restore").onclick = run(() => record(selectedOid));
$("forget").onclick = run(async () => {
  if (
    !local ||
    !(await review(
      "Remove all offline branches and history for " +
        name +
        "? Any changes you have not copied back will be lost. This leaves your account repository unchanged.",
    ))
  )
    return;
  const current = epoch;
  await saveDevice(name, null, info.snapshot);
  if (current === epoch) await view(true);
});
$("pin").onclick = run(async () => {
  const current = repo,
    key = name,
    version = epoch;
  if (!local) {
    if (
      !(await review(
        "Keep " +
          key +
          " · " +
          current.branch +
          " and all its earlier versions on this device? Anyone with this browser profile can open the copy without signing in.",
      ))
    )
      return;
    await keepBranch(key, current);
    if (version === epoch)
      notice(
        "Branch saved in Offline copies. Copy it back after editing offline.",
      );
  } else {
    const call = accountCall();
    if (
      !(await review(
        "Copy " +
          key +
          " · " +
          current.branch +
          " and all its earlier versions to @" +
          session.user +
          " on this device? Apps with access to that repository will see the history.",
      ))
    )
      return;
    if (!(await call({ op: "list" })).includes(key)) {
      if (key.includes("/"))
        throw Error(
          "This app repository is missing from the signed-in account.",
        );
      await call({ op: "create", name: key });
    }
    await pushGit(call, key, current);
    if (version === epoch)
      notice("Copied " + current.branch + " to My account.");
  }
});
function creators(policy) {
  $("creators").replaceChildren(
    ...policy.creators.map((app) => {
      const row = node("div", "", "entry line heading"),
        stop = node("button", "Stop creation");
      row.append(node("strong", app + "/"), stop);
      stop.onclick = run(() => allow(app, false));
      return row;
    }),
  );
}
async function allow(app, enabled) {
  const call = accountCall();
  const policy = await call({ op: "allowCreate", app, allow: enabled });
  if (!query) {
    creators(policy);
    await permissions(await call({ op: "list" }), epoch);
  }
  notice(
    enabled
      ? "@" + app + " can create repositories under " + app + "/."
      : "@" + app + " can no longer create repositories.",
  );
}
$("apps").onclick = run(async () => {
  dialog("apps-panel", "App permissions");
  if (!query) creators(await accountCall()({ op: "permissions" }));
});
$("create-grant").onsubmit = run(() => allow($("creator").value.trim(), true));
async function permissions(list, version) {
  const call = accountCall();
  const policy = await call({ op: "permissions" });
  if (local || version !== epoch) return;
  renderRequests(list, policy);
}
function renderRequests(list, policy) {
  const call = accountCall();
  const box = $("requests");
  const selections = new Map(Array.from(box.querySelectorAll("select"), (s) => [s.dataset.request, s.value]));
  box.replaceChildren();
  box.hidden = !policy.requests.length;
  for (const { app, access, name: target } of policy.requests) {
    const entry = node("div", "", "entry"),
      actions = node("div", "", "line"),
      grant = node("button", "", "primary"),
      dismiss = node("button", "Decline");
    const creating = access === "create";
    entry.append(
      node(
        "strong",
        "@" +
          app +
          (creating
            ? " wants to create repositories in " + app + "/"
            : " wants " +
              (access === "read" ? "read" : "read and write") +
              " access"),
      ),
    );
    entry.append(
      node(
        "p",
        creating
          ? "It can read and update repositories it creates. Your other repositories stay private."
          : "This includes every branch and previous versions of deleted files. You can revoke access later.",
      ),
    );
    grant.textContent = creating
      ? "Allow creation"
      : access === "read"
        ? "Allow reading"
        : "Allow writing";
    if (creating) grant.onclick = run(() => allow(app, true));
    else {
      const picker = node("select");
      picker.setAttribute("aria-label", "Repository for " + app);
      picker.add(new Option("Choose a repository", ""));
      for (const key of list)
        if (!target || key === target) picker.add(new Option(key, key));
      if (target) entry.append(node("p", "Requested repository · " + target));
      const key = (picker.dataset.request = JSON.stringify([app, access, target]));
      if (selections.get(key)) picker.value = selections.get(key);
      grant.disabled = !picker.value;
      picker.onchange = () => (grant.disabled = !picker.value);
      actions.append(picker);
      grant.onclick = run(async () => {
        const key = picker.value;
        if (!key) throw Error("Choose a repository.");
        await call({ op: "grant", app, name: key, access });
        if (!query) await refresh(key);
      });
    }
    dismiss.onclick = run(async () => {
      await call({ op: "dismiss", app });
      if (!query) await permissions(list, epoch);
    });
    actions.append(grant, dismiss);
    entry.append(actions);
    box.append(entry);
  }
}
// Offline copies run without the dock stylesheet or a Home session.
if (window.top === window) document.querySelector("header")?.removeAttribute("hidden");
if (offline) {
  document.querySelector("h1")?.replaceChildren("Offline copies");
  $("who").textContent = "Offline";
  // Home does not give a disconnected frame forms, modals, wallet or broker.
  for (const id of ["new", "save-form"]) {
    const form = $(id),
      button = form.querySelector("button");
    button.type = "button";
    button.onclick = () => {
      if (form.reportValidity()) form.onsubmit();
    };
  }
  if (parent !== window && location.hostname.startsWith("git.")) {
    const home = new URL(location.origin);
    home.hostname = "home." + home.hostname.slice(4);
    parent.postMessage({ type: "psibase-offline-open" }, home.origin);
  }
  run(() => view(true))();
} else {
  plugin.onSession(reset);
  plugin.onState((state) => {
    if (state.status === "starting") return reset();
    if (state.status !== "live" || !state.user) {
      reset();
      notice("Open Git in Home and sign in.");
      return;
    }
    if (session?.id === state.session && session?.user === state.user) return;
    reset();
    const current = (session = { user: state.user, id: state.session });
    $("who").textContent = "@" + state.user;
    run(() => view(false))();
    void installOffline().then((ok) => {
      if (current === session)
        $("ready").textContent = ok
          ? "Ready for offline use"
          : parent === window
            ? "Open in Home to prepare offline use"
            : "Offline launch unavailable";
    });
  });
}
