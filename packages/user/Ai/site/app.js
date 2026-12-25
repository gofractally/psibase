import { clientPlugin } from "/common/common-lib.js";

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
  grants;
function controls() {
  const ready = state?.ready;
  $("setup").hidden = ready && !editing;
  $("setup").disabled = busy || !state || !!state.pending;
  $("active").hidden = !ready;
  $("saved").hidden = !state?.id;
  $("resume").hidden = ready || !state?.saved;
  $("edit").textContent = editing ? "Done" : "Change model";
  $("connect-openai").textContent =
    state?.saved && state.provider === "openai"
      ? "Use saved key"
      : "Connect OpenAI";
  for (const button of document.querySelectorAll("button"))
    button.disabled = busy;
}
function reset() {
  clearTimeout(timer);
  ++serial;
  state = grants = undefined;
  busy = editing = false;
  $("retry").hidden = true;
  $("title").textContent =
    $("source").textContent =
    $("saved-label").textContent =
      "";
  $("grants").replaceChildren();
  $("model").value = $("origin").value = "";
  $("openai-model").value = $("openai-model").defaultValue;
  controls();
}
function setState(current) {
  const updated = state?.id !== current.id;
  state = current;
  $("retry").hidden = true;
  if (updated) editing = false;
  if (current.id) {
    const cloud = current.provider === "openai";
    const name = cloud ? "OpenAI" : current.origin;
    $("source").textContent = cloud ? "OPENAI" : "LOCAL MODEL";
    $("title").textContent = current.model;
    $("saved-label").textContent = name + " · " + current.model;
    if (updated) {
      $(cloud ? "openai-model" : "model").value = current.model;
      if (!cloud) $("origin").value = current.origin;
    }
  }
  say(
    current.id && !current.saved
      ? "Unlock Vault or reconnect to use this provider."
      : "",
  );
  controls();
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
  for (const { scope, remaining, expires, refused } of list) {
    const box = document.createElement("div");
    const app = document.createElement("b"),
      reason = document.createElement("p"),
      button = document.createElement("button");
    app.textContent =
      "@" +
      scope.app +
      " · " +
      (refused ? "Declined" : remaining + " calls left") +
      " until " +
      clock(expires);
    reason.textContent =
      scope.purpose +
      " · " +
      [scope.format, scope.tools ? "tools" : "", scope.images ? "images" : ""]
        .filter(Boolean)
        .join(" + ");
    button.textContent = refused ? "Reset app" : "Revoke app";
    button.className = "secondary";
    button.onclick = () => perform(() => call("revoke", { app: scope.app }));
    box.append(app, reason, button);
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
      state = current;
      controls();
      say("Waiting for your decision in Vault…");
      timer = setTimeout(() => refresh(epoch), 500);
      return;
    }
    setState(current);
    if (current.ready) {
      const list = await call("grants");
      if (serial !== epoch) return;
      permissions(list);
      timer = setTimeout(() => refresh(epoch), 2500);
    }
  } catch (e) {
    if (serial !== epoch) return;
    say(e.message);
    $("retry").hidden = false;
    state = undefined;
    controls();
  }
}
async function perform(action) {
  if (busy) return;
  clearTimeout(timer);
  const epoch = ++serial;
  busy = true;
  controls();
  $("retry").hidden = true;
  try {
    await action();
    if (epoch === serial) await refresh(epoch);
  } catch (e) {
    if (epoch === serial) {
      say(e.message);
      $("retry").hidden = false;
    }
  } finally {
    if (epoch === serial) {
      busy = false;
      controls();
    }
  }
}
function connect(provider) {
  const local = provider === "local";
  const model = $(local ? "model" : "openai-model").value.trim();
  if (!model) return say("Enter the model ID.");
  const origin = local
    ? $("origin").value.trim().replace(/\/$/, "")
    : "https://api.openai.com";
  const reuse = !!state.saved && state.origin === origin;
  const config = JSON.stringify({ provider, model, origin, reuse });
  return perform(() => {
    say(reuse ? "Connecting…" : "Review your connection in Vault.");
    return call("connect", { config });
  });
}
$("connect-openai").onclick = () => connect("openai");
$("connect-local").onclick = () => connect("local");
$("disconnect").onclick = () =>
  perform(() => call("disconnect", { station: state.id }));
$("forget").onclick = () => perform(() => call("forget"));
$("resume").onclick = () => connect(state.provider);
$("retry").onclick = () => refresh(++serial);
$("edit").onclick = () => {
  editing = !editing;
  controls();
  if (editing)
    $(state.provider === "openai" ? "openai-model" : "origin").focus();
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
