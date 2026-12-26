import { appleRelease } from "./apple-release.js";
import { specs, rates } from "./model-info.js";
import { modelBrowser } from "./discovery.js";
import { clientPlugin, dock } from "/common/common-lib.js";

import {
  cloud,
  providerName,
  modelOptions,
  selectedModels,
} from "./providers.js";
if (window.top === window) document.querySelector("header")?.removeAttribute("hidden");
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
// The guide may select a provider. Only an explicit connection click can
// submit settings. No endpoint or credential is accepted from a URL.
const query = new URLSearchParams(location.search);
let preset = query.get("setup");
// Home loads a new document when the route changes, including when AI
// already has an open frame. The link may suggest only this fixed app.
// It supplies neither the selection nor a grant or a return address.
let forPsiDE = query.get("share") === "pside";
let owner;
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
const providers = [...Object.keys(cloud), "apple", "local"];
// An approved Mac window can reach local models through Supervisor.
// A page flag changes only setup copy. It cannot grant model access.
const desktop =
  (location.origin === "https://ai.pside.test" ||
    (window.__psibaseHostedAI === true && self !== top &&
      location.protocol === "https:" && location.hostname.startsWith("ai."))) &&
  typeof window.webkit?.messageHandlers?.psibaseAI?.postMessage === "function";
if (desktop) {
  $("apple-settings").querySelector("h3").textContent = "Apple Intelligence";
  $("apple-requirements").textContent =
    "Use the model built into this Mac for short requests and focused edits. Enable Apple Intelligence in System Settings on a compatible Mac running macOS 26 or later.";
  $("apple-release").parentElement.hidden = true;
  $("apple-instructions").hidden = true;
  $("local-access").textContent =
    "Use the address shown by your running model server. Keep network sharing and browser CORS off. PsiDE contacts it locally after approval.";
}
if (!desktop && appleRelease) {
  const link = $("apple-download");
  link.href = "./Psibase-AI-macOS.zip";
  link.hidden = false;
  $("apple-release").textContent =
    "Developer ID · Apple notarized · " + appleRelease.size + " MB";
  $("apple-release").title = "SHA-256 " + appleRelease.sha256;
}
const browse = modelBrowser(call, perform, ({ provider, origin, models }) => {
  editing = false;
  controls();
  if (!forPsiDE) return $("active").scrollIntoView({ block: "start" });

  // Review the exact models just added alongside existing grants. Adding a
  // model never grants access. Only the Share button writes the selection.
  const added = new Set(
    available()
      .filter((m) =>
        m.provider === provider && m.origin === origin && models.includes(m.model)
      )
      .map((m) => m.connection),
  );
  for (const input of choices.querySelectorAll("input"))
    if (added.has(input.value)) input.checked = true;
  updateSelection();
  $("sharing").scrollIntoView({ block: "start" });
});
const localApi = $("local-api");
const address = () => $("origin").value.trim().replace(/\/$/, "");
for (const provider of providers) {
  picker.add(
    new Option(
      provider === "local" ? "Local server" : providerName(provider),
      provider,
    ),
  );
  const add = button("", () => configure(provider), false);
  add.id = "connect-" + provider;
  $("cloud-actions").prepend(add);
  if (cloud[provider]) {
    const replace = button("Replace key", () => configure(provider, true));
    replace.id = "replace-" + provider;
    $("replace-actions").append(replace);
  }
}
function choose() {
  const provider = picker.value;
  const local = provider === "local";
  const origin = local
    ? address()
    : provider === "apple"
      ? "on-device"
      : cloud[provider].origin;
  const apple = provider === "apple";
  $("apple-settings").hidden = !apple;
  $("manual").hidden = apple;
  $("discovery-hint").hidden = apple;
  const record = state?.discovery?.[provider];
  const sameType =
    !local || (record?.localApi ?? "compatible") === localApi.value;
  const discovery =
    record && record.origin === origin && sameType ? record : undefined;
  const existing =
    saved(provider) && (!local || state.savedOrigins?.local === origin);
  const legacy = existing && !record && sameType;
  for (const key of providers) {
    $("connect-" + key).hidden = provider !== key || !!discovery;
    if (cloud[key]) $("replace-" + key).hidden = provider !== key || !existing;
  }
  $("connect-" + provider).textContent = apple
    ? "Check availability"
    : legacy
      ? "Allow model discovery"
      : local
        ? "Connect local server"
        : "Connect " + cloud[provider].name.split(" · ")[0];
  $("local-settings").hidden = !local;
  $("use-local").hidden = apple || local || !!discovery || legacy;
  $("cloud-actions").hidden = !!discovery;
  $("key-state").textContent =
    local || apple ? "ON THIS DEVICE" : existing ? "KEY SAVED" : "VIA VAULT";
  $("destination").hidden = local || apple;
  $("destination").textContent = local ? "" : origin;
  $("switch-note").hidden = apple || local || !existing;
  const note = $("connection-note");
  note.hidden = apple || !!discovery;
  note.textContent = legacy
    ? "Review a one-time request in Vault to let AI read the list of models on this connection."
    : local
      ? "Connect to see the models your server offers."
      : "Enter your API key in Vault. AI will fetch the models available to your key so you can choose which to add.";
  const hint = $("setup-note");
  hint.hidden = apple || (local && (!saved("local") || (existing && sameType)));
  hint.textContent = local
    ? existing
      ? "Changing the server type requires approval in Vault and clears sharing and permissions for local models."
      : "Changing servers removes the previous server’s models and sharing."
    : "Cloud calls can incur charges. Check your provider’s spending limits and browser access.";
  // Polling settings must never refetch an unchanged provider list.
  browse(provider, $("setup").hidden ? undefined : discovery, state?.models);
  if (apple && discovery)
    $("apple-status").textContent = state.models.some(
      (m) => m.provider === "apple",
    )
      ? "Apple Intelligence is in Your models."
      : "Select the on-device model below.";
}
picker.onchange = localApi.onchange = choose;
$("origin").oninput = choose;
$("use-local").onclick = () => {
  picker.value = "local";
  choose();
  $("origin").focus();
};
const target = $("share-app");
const choices = $("share-models");
const appName = () => forPsiDE ? "pside" : target.value.trim().replace(/^@/, "");
const available = () => (state?.models ?? []).filter((item) => item.ready);
function displayRecipient() {
  $("overview").hidden = $("recipient").hidden = forPsiDE;
  $("pside").hidden = !forPsiDE;
  $("share-title").textContent = forPsiDE
    ? "Choose models for @pside"
    : "Share with an app";
  $("local-guide").href = forPsiDE ? "./local.html?share=pside" : "./local.html";
  if (forPsiDE) $("active").prepend($("sharing"));
  else document.querySelector(".session").after($("sharing"));
  target.value = forPsiDE ? "pside" : "";
  selectApp();
}
function endSetup() {
  if (!forPsiDE) return;
  forPsiDE = false;
  owner = undefined;
  history.replaceState(history.state, "", "/");
  displayRecipient();
}
function currentOwner() {
  const now = plugin.state();
  return owner && now.status === "live" && now.user === owner.user &&
    now.session === owner.session;
}
function returnToPsiDE() {
  if (!currentOwner() || !dock.visible()) return;
  endSetup();
  // An empty path asks Home to resume the previous place in PsiDE. A
  // new "/" route could reload an editor opened from the App Store.
  dock.open("pside", "");
}
$("pside-back").onclick = returnToPsiDE;
$("pside-add").onclick = () => $("edit").click();
$("pside-apple").onclick = () => {
  picker.value = "apple";
  $("edit").click();
};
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
  const count = selectedModels(choices).length;
  const some = count > 0;
  const shared = state?.models?.some((item) => item.apps.includes(app));
  $("share-save").textContent = !some && shared
    ? "Stop sharing"
    : forPsiDE
      ? (some ? "Share " + count + (count === 1 ? " model" : " models") : "Share") +
        " and return to PsiDE"
      : "Save sharing";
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
  const selected = selectedModels(choices);
  const returning = forPsiDE && selected.length > 0;
  if (forPsiDE && (!currentOwner() || !dock.visible())) return;
  const connections = JSON.stringify(selected);
  perform(
    () => call("share", { app, connections }),
    () => {
      $("share-status").textContent = "Saved for @" + app + ".";
      if (!returning || !currentOwner()) return;
      const grants = state.models.filter((m) => m.apps.includes(app));
      if (grants.length !== selected.length ||
          !grants.every((m) => m.ready && selected.includes(m.connection))) {
        $("share-status").textContent = "Model access changed. Review your selection again.";
        return;
      }
      returnToPsiDE();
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
    models.map(({ remaining, ...model }) => model),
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
    description.append(heading, notes, specs(item), rates(item));
    const args = { station: item.id };
    const action = item.connected
      ? button("Disconnect", () => perform(() => call("disconnect", args)))
      : button("Reconnect", () => reconnect(item));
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
  const keys = providers.filter(saved);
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
      "Forget " +
        providerName(provider) +
        (provider === "apple" ? " on this device" : " connection in Vault"),
    );
    row.append(name, forget);
    list.append(row);
  }
}
function controls() {
  const hasModels = !!state?.models?.length;
  if (forPsiDE) {
    $("pside-step").textContent = available().length && !editing
      ? "Review which models PsiDE can see. You’ll approve requests to use them separately."
      : "Add a model, then review what you want to share with @pside.";
    $("pside-add").hidden = !hasModels || editing;
    $("pside-apple").hidden = !state || !!state.pending ||
      state.models?.some((m) => m.provider === "apple") ||
      ((!hasModels || editing) && picker.value === "apple");
  }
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
    "button:not(#share-controls button, #setup button)",
  ))
    button.disabled = busy || !!state?.pending;
}
function reset() {
  clearTimeout(timer);
  ++serial;
  endSetup();
  state = grants = usage = savedKeys = catalog = undefined;
  busy = editing = false;
  $("retry").hidden = true;
  $("grants").replaceChildren();
  target.value = $("model").value = $("origin").value = "";
  $("activity").hidden = true;
  $("usage").replaceChildren();
  picker.value = "openai";
  localApi.value = "compatible";
  controls();
}
function setState(current) {
  const initial = !state;
  state = current;
  $("retry").hidden = true;
  if (!current.discovery?.apple) $("apple-status").textContent = "";
  if (initial || current.setupProvider) {
    picker.value =
      current.setupProvider ||
      current.provider ||
      current.savedProviders?.[0] ||
      "openai";
    localApi.value = current.discovery?.local?.localApi ?? "compatible";
    $("origin").value =
      current.savedOrigins?.local || current.discovery?.local?.origin || "";
  }
  if (
    initial &&
    !current.setupProvider &&
    ["lmstudio", "ollama", "apple"].includes(preset)
  ) {
    editing = true;
    picker.value = preset === "apple" ? "apple" : "local";
    if (preset !== "apple") {
      localApi.value = preset;
      if (
        !current.savedOrigins?.local ||
        current.discovery?.local?.localApi !== preset
      )
        $("origin").value =
          preset === "ollama"
            ? "http://127.0.0.1:11434"
            : "http://127.0.0.1:1234";
    }
    preset = null;
    requestAnimationFrame(() => $("setup").scrollIntoView({ block: "start" }));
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
// The settings timer checks local state. Inference runs in the calling app.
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
function configure(provider, replace = false) {
  const local = provider === "local";
  const origin = local
    ? address()
    : provider === "apple"
      ? "on-device"
      : cloud[provider].origin;
  if (local && !/^http:\/\/(localhost|127\.0\.0\.1):[1-9]\d{0,4}$/.test(origin))
    return say("Enter your local server’s HTTP address and port.");
  if (provider === "apple") {
    const status = $("apple-status");
    status.textContent = "Checking this Mac…";
    return perform(
      () => call("connect", { config: JSON.stringify({ provider, origin }) }),
      () => {
        status.textContent = "Apple Intelligence is ready on this Mac.";
      },
      (e) => {
        status.textContent = e.message;
        if (desktop && /extension|Safari/.test(e.message))
          status.textContent = "Apple Intelligence is unavailable. Check System Settings → Apple Intelligence & Siri and wait for the model download.";
        if (!desktop) $("apple-instructions").open = true;
      },
    );
  }
  const upgrade =
    !replace &&
    saved(provider) &&
    !state.discovery?.[provider] &&
    (!local ||
      (origin === state.savedOrigins?.local &&
        localApi.value === "compatible"));
  const config = JSON.stringify({
    provider,
    origin,
    ...(local ? { localApi: localApi.value } : {}),
    ...(upgrade ? { upgrade: true } : {}),
  });
  return perform(() => {
    say("Review your connection in Vault.");
    return call("connect", { config });
  });
}
function reconnect({ provider, origin, model, saved: reuse }) {
  const config = JSON.stringify({
    provider,
    origin,
    model,
    reuse,
    ...(provider === "local"
      ? { localApi: state.discovery?.local?.localApi ?? "compatible" }
      : {}),
  });
  return perform(() => call("connect", { config }));
}
$("retry").onclick = () => refresh(++serial);
$("edit").onclick = () => {
  editing = true;
  controls();
  $("setup").scrollIntoView({ block: "start" });
  $("cloud-provider").focus();
};
$("back").onclick = () => {
  editing = false;
  controls();
  $("edit").focus();
};
if (forPsiDE) displayRecipient();
plugin.onSession(reset);
plugin.onState((current) => {
  $("who").textContent = current.user ? "@" + current.user : "";
  if (current.status === "starting") return;
  if (current.status !== "live" || !current.user) {
    reset();
    say(current.reason || "Open AI in Home and sign in to connect a provider.");
  } else if (!busy) {
    if (forPsiDE && !owner) owner = {user: current.user, session: current.session};
    refresh(++serial);
  }
});
