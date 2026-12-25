import { clientPlugin } from "/common/common-lib.js";

import {
  cloud,
  providerName,
  modelOptions,
  selectedModels,
} from "./providers.js";
const plugin = clientPlugin();
const $ = (id) => document.getElementById(id);
const say = (message) => {
  $("message").textContent = message;
};
const clock = (t) =>
  new Date(t).toLocaleTimeString([], { hour: "numeric", minute: "2-digit" });
const call = (method, args = {}) => plugin.call(method, args);
let serial = 0,
  state,
  busy = false,
  editing = false,
  timer,
  grants,
  usage,
  catalog,
  savedKeys;
const picker = $("cloud-provider");
const saved = (provider) =>
  state?.savedProviders?.includes(provider) ||
  (state?.saved && state.provider === provider);
const button = (text, action, secondary = true) => {
  const item = document.createElement("button");
  item.textContent = text;
  item.onclick = action;
  if (secondary) item.className = "secondary";
  return item;
};
for (const [provider, info] of Object.entries(cloud)) {
  picker.add(new Option(info.name, provider));
  const box = document.createElement("div");
  const model = document.createElement("input");
  const label = document.createElement("label");
  label.textContent = "Model ID";
  label.htmlFor = model.id = provider + "-model";
  model.defaultValue = info.model;
  model.autocomplete = "off";
  model.autocapitalize = "off";
  model.maxLength = 160;
  model.spellcheck = false;
  box.append(label, model);
  $("cloud-models").append(box);
  const add = button("", () => connect(provider), false);
  add.id = "connect-" + provider;
  const replace = button("Replace key", () => connect(provider, true));
  replace.id = "replace-" + provider;
  $("cloud-actions").append(add, replace);
}
function choose() {
  for (const [provider, info] of Object.entries(cloud)) {
    const selected = picker.value === provider;
    const reuse = saved(provider);
    $(provider + "-model").parentElement.hidden = !selected;
    const add = $("connect-" + provider);
    add.hidden = !selected;
    add.textContent = reuse
      ? "Use saved key"
      : "Connect " + info.name.split(" · ")[0];
    $("replace-" + provider).hidden = !selected || !reuse;
    if (selected) {
      $("key-state").textContent = reuse ? "KEY SAVED" : "VIA VAULT";
      $("destination").textContent = "API destination · " + info.origin;
      $("switch-note").hidden = !reuse;
    }
  }
}
picker.onchange = choose;
const target = $("share-app");
const choices = $("share-models");
const appName = () => target.value.trim().replace(/^@/, "");
const available = () => (state?.models ?? []).filter((item) => item.ready);
function selectApp() {
  const app = appName();
  $("share-access").hidden = !app;
  $("share-status").textContent = "";
  for (const item of $("shortcuts").children)
    item.setAttribute("aria-pressed", String(item.dataset.app === app));
  modelOptions(choices, app ? available() : [], app);
  updateSelection();
}
function updateSelection() {
  const app = appName();
  const some = selectedModels(choices).length > 0;
  const shared = state?.models?.some((item) => item.apps.includes(app));
  $("share-save").textContent =
    !some && shared ? "Stop sharing" : "Save sharing";
  $("share-save").disabled = !some && !shared;
  $("share-none").disabled = !some;
  $("share-status").textContent =
    app && !some
      ? shared
        ? "Saving an empty list removes model access for @" + app + "."
        : "Choose one or more models to share."
      : "";
}
target.oninput = selectApp;
choices.onchange = updateSelection;
$("share-none").onclick = () => {
  for (const box of choices.querySelectorAll("input")) box.checked = false;
  updateSelection();
};
$("share-save").onclick = () => {
  const app = appName();
  if (!app) return;
  const connections = JSON.stringify(selectedModels(choices));
  perform(
    () => call("share", { app, connections }),
    () => {
      $("share-status").textContent = "Saved for @" + app + ".";
    },
    (error) => {
      $("share-status").textContent = error.message;
    },
  );
};
function modelList() {
  const models = state?.models ?? [];
  const signature = JSON.stringify([
    state?.id,
    models.map(({ id, model, provider, connected, ready, saved, apps }) => [
      id,
      model,
      provider,
      connected,
      ready,
      saved,
      apps,
    ]),
  ]);
  if (catalog === signature) return;
  catalog = signature;
  const list = $("models");
  list.replaceChildren();
  for (const item of models) {
    const row = document.createElement("div");
    row.className = "model-row";
    row.dataset.model = item.model;
    row.dataset.provider = item.provider;
    const description = document.createElement("div");
    const heading = document.createElement("bdi");
    heading.textContent = item.model;
    const latest = item.id === state.id;
    if (latest) heading.id = "title";
    const provider =
      item.provider === "local" ? item.origin : providerName(item.provider);
    const status = item.ready
      ? item.apps.length
        ? item.apps.map((app) => "@" + app).join(", ")
        : "Private"
      : item.connected
        ? "Check Vault"
        : "Disconnected";
    const notes = document.createElement("p");
    notes.textContent = provider + " · " + status;
    description.append(heading, notes);
    const args = { station: item.id };
    const action = item.connected
      ? button("Disconnect", () => perform(() => call("disconnect", args)))
      : button("Reconnect", () => connect(item.provider, false, item));
    if (latest) action.id = item.connected ? "disconnect" : "resume";
    action.setAttribute("aria-label", action.textContent + " " + item.model);
    const remove = button("Remove", () =>
      perform(() => call("remove_model", args)),
    );
    remove.setAttribute("aria-label", "Remove " + item.model);
    row.append(description, action, remove);
    list.append(row);
  }
  const names = new Set(["pside", "cryptopoly"]);
  for (const item of models) for (const app of item.apps) names.add(app);
  $("shortcuts").replaceChildren();
  for (const app of names) {
    const shortcut = button("@" + app, () => {
      target.value = app;
      selectApp();
    });
    shortcut.dataset.app = app;
    if (app === "pside" || app === "cryptopoly") shortcut.id = "share-" + app;
    $("shortcuts").append(shortcut);
  }
  selectApp();
}
function keysList() {
  const keys = [...Object.keys(cloud), "local"].filter(saved);
  $("saved").hidden = !keys.length;
  const signature = JSON.stringify([state?.provider, keys]);
  if (signature === savedKeys) return;
  savedKeys = signature;
  const list = $("saved-keys");
  list.replaceChildren();
  for (const provider of keys) {
    const row = document.createElement("div");
    row.className = "row";
    const name = document.createElement("strong");
    name.textContent = providerName(provider);
    const forget = button("Forget", () =>
      perform(() => call("forget_provider", { provider })),
    );
    forget.id = provider === state.provider ? "forget" : "forget-" + provider;
    forget.setAttribute(
      "aria-label",
      "Forget " + providerName(provider) + " connection in Vault",
    );
    row.append(name, forget);
    list.append(row);
  }
}
function controls() {
  const hasModels = !!state?.models?.length;
  $("setup").hidden = hasModels && !editing;
  $("setup").disabled = busy || !state || !!state.pending;
  $("share-controls").disabled = $("setup").disabled;
  $("active").hidden = !hasModels;
  $("sharing").hidden = !available().length;
  $("edit").hidden = editing;
  $("back").hidden = !hasModels;
  choose();
  modelList();
  keysList();
  for (const button of document.querySelectorAll(
    "button:not(#share-controls button)",
  ))
    button.disabled = busy || !!state?.pending;
}
function reset() {
  clearTimeout(timer);
  ++serial;
  state = grants = usage = savedKeys = catalog = undefined;
  busy = editing = false;
  $("retry").hidden = true;
  $("grants").replaceChildren();
  target.value = $("model").value = $("origin").value = "";
  $("activity").hidden = true;
  $("usage").replaceChildren();
  picker.value = "openai";
  for (const p of Object.keys(cloud)) $(p + "-model").value = cloud[p].model;
  controls();
}
function setState(current) {
  const updated = state?.id !== current.id;
  state = current;
  $("retry").hidden = true;
  if (updated && current.id) {
    if (current.provider === "local") {
      $("origin").value = current.origin;
      $("model").value = current.model;
    } else {
      picker.value = current.provider;
      $(current.provider + "-model").value = current.model;
    }
  }
  say(
    current.models?.some((item) => item.connected && !item.ready)
      ? "Unlock Vault or reconnect to use unavailable models."
      : "",
  );
  controls();
}
const count = (value) => Number(value || 0).toLocaleString();
function totals(row) {
  return (
    count(row.inputTokens) +
    " input · " +
    count(row.outputTokens) +
    " output" +
    (row.unreported
      ? " · " +
        count(row.unreported) +
        (row.unreported === 1
          ? " missing usage report"
          : " missing usage reports")
      : "")
  );
}
function sessionUsage(encoded) {
  if (encoded === usage) return;
  usage = encoded;
  const list = JSON.parse(encoded);
  $("activity").hidden = !list.length;
  $("usage").replaceChildren();
  for (const row of list) {
    const block = document.createElement("div");
    const name = document.createElement("strong");
    name.textContent =
      "@" + row.app + " · " + providerName(row.provider) + " · " + row.model;
    const detail = document.createElement("p");
    detail.textContent =
      count(row.calls) +
      (row.calls === 1 ? " call · " : " calls · ") +
      totals(row);
    block.append(name, detail);
    $("usage").append(block);
  }
}
function permissions(encoded) {
  if (grants === encoded) return;
  grants = encoded;
  const wrap = $("grants");
  wrap.replaceChildren();
  const list = JSON.parse(encoded);
  if (!list.length) {
    wrap.textContent = "No active permissions.";
    return;
  }
  for (const row of list) {
    const { scope, remaining, expires, refused, tokenLimit } = row;
    const box = document.createElement("div");
    const app = document.createElement("b"),
      reason = document.createElement("p"),
      button = document.createElement("button");
    const used = (row.inputTokens || 0) + (row.outputTokens || 0);
    const stopped = tokenLimit && (row.unreported || used >= tokenLimit);
    const status = refused
      ? "Declined"
      : stopped
        ? row.unreported
          ? "Stopped · missing usage"
          : "Token limit reached"
        : !remaining
          ? "Call limit reached"
          : remaining + (remaining === 1 ? " call left" : " calls left");
    app.textContent =
      "@" + scope.app + " · " + status + " until " + clock(expires);
    reason.textContent =
      scope.purpose +
      " · " +
      [scope.format, scope.tools ? "tools" : "", scope.images ? "images" : ""]
        .filter(Boolean)
        .join(" + ");
    button.textContent = refused ? "Reset app" : "Revoke app";
    button.className = "secondary";
    button.onclick = () => perform(() => call("revoke", { app: scope.app }));
    const stats = document.createElement("p");
    stats.textContent = [
      providerName(scope.provider),
      scope.model,
      totals(row),
      tokenLimit
        ? count(used) + " of " + count(tokenLimit) + " tokens"
        : "No token limit",
      row.busy ? "Call in progress" : "",
    ]
      .filter(Boolean)
      .join(" · ");
    button.setAttribute("aria-label", button.textContent + " @" + scope.app);
    box.append(app, reason);
    if (!refused) {
      if (tokenLimit) {
        const meter = document.createElement("meter");
        meter.max = tokenLimit;
        meter.value = Math.min(used, tokenLimit);
        meter.setAttribute("aria-label", "Token budget used by @" + scope.app);
        box.append(meter);
      }
      box.append(stats);
    }
    box.append(button);
    wrap.append(box);
  }
}
// Refresh the settings and permissions view only. No prompt, model answer
// or provider-side operation ever travels through this page.
async function refresh(epoch) {
  clearTimeout(timer);
  try {
    const current = JSON.parse(await call("settings"));
    if (serial !== epoch) return;
    if (current.pending) {
      state = { ...state, pending: true };
      controls();
      say("Waiting for your decision in Vault…");
      timer = setTimeout(() => refresh(epoch), 500);
      return;
    }
    setState(current);
    const totals = await call("usage");
    if (serial !== epoch) return;
    sessionUsage(totals);
    if (current.models.length) {
      const list = await call("grants");
      if (serial !== epoch) return;
      permissions(list);
    } else permissions("[]");
    if (current.models.length) timer = setTimeout(() => refresh(epoch), 3000);
    return true;
  } catch (e) {
    if (serial !== epoch) return;
    say(e.message);
    $("retry").hidden = false;
    state = undefined;
    controls();
  }
}
async function perform(action, done, failed) {
  if (busy) return;
  clearTimeout(timer);
  const epoch = ++serial;
  busy = true;
  controls();
  $("retry").hidden = true;
  try {
    await action();
    if (epoch === serial && (await refresh(epoch)) && epoch === serial)
      done?.();
  } catch (e) {
    if (epoch === serial) {
      if (failed) failed(e);
      else {
        say(e.message);
        $("retry").hidden = false;
      }
    }
  } finally {
    if (epoch === serial) {
      busy = false;
      controls();
    }
  }
}
function connect(provider, replace = false, resume = false) {
  const local = provider === "local";
  const model = resume
    ? resume.model
    : $(local ? "model" : provider + "-model").value.trim();
  if (!model || /^(?:sk-|xai-|AIza)/.test(model))
    return say("Enter a model ID. API keys belong only in Vault.");
  const origin = local
    ? resume
      ? resume.origin
      : $("origin").value.trim().replace(/\/$/, "")
    : cloud[provider].origin;
  const reuse = !!(
    !replace &&
    (local
      ? state.models.some(
          (item) =>
            item.provider === "local" && item.saved && item.origin === origin,
        )
      : saved(provider))
  );
  const config = JSON.stringify({ provider, model, origin, reuse });
  return perform(() => {
    say(reuse ? "Connecting…" : "Review your connection in Vault.");
    const epoch = serial;
    return call("connect", { config }).then(() => {
      if (serial === epoch) editing = false;
    });
  });
}
$("connect-local").onclick = () => connect("local");
$("retry").onclick = () => refresh(++serial);
$("edit").onclick = () => {
  editing = true;
  controls();
  $("cloud-provider").focus();
};
$("back").onclick = () => {
  editing = false;
  controls();
  $("edit").focus();
};
plugin.onSession(reset);
plugin.onState((current) => {
  $("who").textContent = current.user ? "@" + current.user : "";
  if (current.status === "starting") return;
  if (current.status !== "live" || !current.user) {
    reset();
    say(current.reason || "Open AI in Home and sign in to connect a provider.");
  } else if (!busy) refresh(++serial);
});
