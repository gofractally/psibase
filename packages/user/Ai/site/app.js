import { clientPlugin } from "/common/common-lib.js";
const plugin = clientPlugin();
const $ = (name) => document.getElementById(name);
const say = (text) => {
  $("message").textContent = text;
};
const clock = (t) =>
  new Date(t).toLocaleTimeString([], { hour: "numeric", minute: "2-digit" });
const call = (method, args = {}) => plugin.call(method, args);
const url = "https://bridge.tix31.localhost:9667/ai/";
async function companion(session, route, data, signal) {
  const r = await fetch(url + route, {
    mode: "cors",
    cache: "no-store",
    credentials: "omit",
    keepalive: route === "disconnect",
    redirect: "error",
    referrerPolicy: "no-referrer",
    signal,
    ...(session
      ? {
          method: "POST",
          headers: {
            "content-type": "application/json",
            "X-PsiDE-AI": session.token,
          },
          body: JSON.stringify(data ?? {}),
        }
      : {}),
  });
  const result = await r.json();
  if (!r.ok) throw Error(result.error || "Local companion unavailable.");
  return result;
}
let session,
  station,
  job,
  timer,
  origin,
  grants,
  revision = 0,
  loading = false;
function stop(message) {
  revision++;
  clearTimeout(timer);
  job?.controller.abort();
  if (station) call("disconnect", { station }).catch(() => {});
  if (session) companion(session, "disconnect").catch(() => {});
  station = job = session = grants = undefined;
  loading = false;
  $("stop").hidden = true;
  $("activity").textContent = "";
  $("active").hidden = true;
  $("setup").hidden = false;
  $("setup").disabled = true;
  $("grants").replaceChildren();
  $("pair").textContent = "—";
  $("title").textContent = "";
  $("origin").value = "";
  $("model").replaceChildren();
  $("retry").hidden = false;
  say(message);
}
function models(list) {
  $("model").replaceChildren(...list.map((m) => new Option(m, m)));
  $("model").disabled = $("connect-local").disabled = !list.length;
}
async function open() {
  if (
    loading ||
    session ||
    plugin.state().status !== "live" ||
    !plugin.state().user
  )
    return;
  const initial = revision;
  loading = true;
  $("retry").hidden = true;
  try {
    const connected = await companion(null, "session");
    if (initial !== revision) return;
    session = connected;
    origin = $("origin").value = session.studioOrigin;
    models(
      session.models.includes("studio") && session.studioModel
        ? [session.studioModel]
        : [],
    );
    $("connect-openai").disabled = !session.canConnect;
    $("cloud").textContent = session.canConnect
      ? "Use " +
        session.cloudModel +
        ". Set a call limit in the Mac dialog. Your provider may charge for requests."
      : "The native key dialog is unavailable on this device.";
    $("pair").textContent = session.pairCode;
    $("setup").disabled = false;
    say("");
    timer = setTimeout(
      () => stop("Session expired. Reconnect to start again."),
      Math.max(0, session.deadline - Date.now()),
    );
  } catch {
    if (initial === revision)
      stop("Start the local companion on this Mac, then try again.");
  } finally {
    if (initial === revision) loading = false;
  }
}
function action(id, run) {
  $(id).onclick = async () => {
    const current = session;
    $("setup").disabled = true;
    say("");
    try {
      await run(current);
    } catch (e) {
      if (current === session) say(e.message);
    } finally {
      if (current === session) $("setup").disabled = false;
    }
  };
}
$("origin").oninput = () => models([]);
$("retry").onclick = open;
$("disconnect").onclick = () =>
  stop("Disconnected. All app permissions have ended.");
action("find-models", async (s) => {
  const result = await companion(s, "discover", { origin: $("origin").value });
  if (s !== session) return;
  origin = $("origin").value = result.origin;
  models(result.models);
});
action("connect-local", async (s) => {
  if (
    $("model").value !== s.studioModel ||
    origin !== s.studioOrigin ||
    !s.models.includes("studio")
  ) {
    const info = await companion(s, "select", {
      origin,
      model: $("model").value,
    });
    Object.assign(s, info);
  }
  await connect(s, {
    provider: "local",
    model: s.studioModel,
    remaining: 72,
    expires: s.deadline,
  });
});
action("connect-openai", async (s) => {
  const { deadline, remaining, model } = await companion(s, "connect");
  await connect(s, { provider: "openai", model, remaining, expires: deadline });
});
async function connect(s, config) {
  if (s !== session) return;
  try {
    const key = await call("connect", { config: JSON.stringify(config) });
    if (s !== session) {
      call("disconnect", { station: key }).catch(() => {});
      return;
    }
    station = key;
    clearTimeout(timer);
    $("setup").hidden = true;
    $("active").hidden = false;
    $("source").textContent =
      config.provider === "local" ? "LOCAL MODEL" : "OPENAI";
    $("title").textContent = config.model;
    $("activity").textContent = "";
    run(key);
  } catch (e) {
    if (s === session) stop(e.message);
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
    button.onclick = () =>
      call("revoke", { app: scope.app }).catch((e) => say(e.message));
    box.append(app, reason, button);
    wrap.append(box);
  }
}
async function run(key) {
  if (station !== key) return;
  try {
    const current = JSON.parse(await call("next", { station: key }));
    if (station !== key) return;
    if (job && job.id !== current.running) {
      $("stop").hidden = true;
      $("activity").textContent = "Request ended.";
      job.controller.abort();
      job = undefined;
    }
    $("budget").textContent =
      current.remaining +
      " calls remaining · Ends at " +
      clock(current.expires);
    if (current.job) answer(key, current.job);
    const next = await call("grants");
    if (station !== key) return;
    permissions(next);
    timer = setTimeout(() => run(key), 750);
  } catch (e) {
    if (key === station) stop(e.message);
  }
}
async function answer(key, { app, id, request }) {
  const controller = new AbortController();
  job = { id, controller };
  $("stop").textContent = "Revoke @" + app;
  $("stop").hidden = false;
  $("stop").onclick = () =>
    call("revoke", { app }).catch((e) => say(e.message));
  $("activity").textContent = "Working for @" + app + "…";
  let answer,
    failed = false;
  try {
    ({ reply: answer } = await companion(
      session,
      "infer",
      JSON.parse(request),
      controller.signal,
    ));
  } catch {
    failed = true;
    answer =
      "Model request failed. Check the connection, settings and call budget in AI.";
  }
  if (station !== key || controller.signal.aborted) return;
  try {
    await call("complete", { station: key, id, answer, failed });
  } catch {
    failed = true;
  }
  if (job?.id === id) {
    job = undefined;
    $("stop").hidden = true;
    $("activity").textContent =
      (failed ? "Could not answer @" : "Answered @") + app;
  }
}
plugin.onSession(() => stop("Your Home session changed. Connect again."));
plugin.onState((state) => {
  $("who").textContent = state.user ? "@" + state.user : "";
  if (state.status === "starting") return;
  if (state.status !== "live" || !state.user)
    stop(state.reason || "Open AI in Home and sign in to connect a provider.");
  else open();
});
window.addEventListener("pagehide", () => stop("Reopen AI to connect."));
