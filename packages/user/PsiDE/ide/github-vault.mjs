// In Home, the only credential the page holds is a version reference. The
// Rust plugin binds the repository, routes and headers. Supervisor controls
// delivery and opens Vault's own UI for a new or replacement credential.
const unavailable =
  "Open PsiDE in Home and sign in with your own account to use Vault.";
const changed =
  "The Home session changed. Check the active account and try again.";
const reconnect =
  "Check the GitHub credential in Vault. Reconnect this repository if needed.";
const cancelled = () =>
  new DOMException("GitHub operation cancelled.", "AbortError");
const id = () => crypto.randomUUID().replaceAll("-", "");

export function repository(repo) {
  if (
    typeof repo !== "string" ||
    !/^[a-zA-Z0-9](?:[a-zA-Z0-9-]{0,37}[a-zA-Z0-9])?\/[a-zA-Z0-9_.-]{1,100}$/.test(
      repo,
    ) ||
    /\/\.{1,2}$/.test(repo) ||
    /github_pat_/i.test(repo)
  )
    throw Error("Use a GitHub repository name in owner/repository format.");
  return repo.toLowerCase();
}

// The previous editor kept sealed values in this origin. Only ever check
// the key or remove it. Never read, decrypt or forward its contents.
async function legacy(page, account, repo, remove) {
  const dbName = "pside-vault-cache";
  const db = page.indexedDB;
  if (!db) return false;
  if (db.databases && !(await db.databases()).some((x) => x.name === dbName))
    return false;
  const data = new TextEncoder().encode("pside/github-token/v1\n" + repo);
  const hash = new Uint8Array(await crypto.subtle.digest("SHA-256", data));
  const name = Array.from(hash, (b) => b.toString(16).padStart(2, "0")).join(
    "",
  );
  const key = [page.location.origin, "pside", account, name];
  return new Promise((resolve, reject) => {
    const req = db.open(dbName, 1);
    req.onupgradeneeded = () => {
      req.transaction.abort();
      resolve(false);
    };
    req.onerror = req.onblocked = () =>
      reject(Error("Cannot inspect the previous cache."));
    req.onsuccess = () => {
      const cache = req.result;
      try {
        const tx = cache.transaction(
          "sealed",
          remove ? "readwrite" : "readonly",
        );
        const store = tx.objectStore("sealed");
        const action = remove ? store.delete(key) : store.getKey(key);
        tx.oncomplete = () => resolve(remove || action.result !== undefined);
        tx.onerror = tx.onabort = () =>
          reject(Error("Cannot inspect the previous cache."));
      } catch (e) {
        reject(e);
      } finally {
        cache.close();
      }
    };
  });
}

function safeError(e) {
  switch (e?.code ?? e?.kind) {
    case "locked":
    case "vault-locked":
      return Error("Unlock Vault in Home and retry.");
    case "another-account":
    case "session-ended":
      return Error(changed);
    case "declined":
      return Error("Vault setup declined.");
    case "unavailable":
      return Error(unavailable);
    default:
      return Error(reconnect);
  }
}

function waitFor(promise, signal, onCancel) {
  return new Promise((resolve, reject) => {
    const stop = () => {
      reject(cancelled());
      onCancel?.();
    };
    signal.addEventListener("abort", stop, { once: true });
    const done = () => signal.removeEventListener("abort", stop);
    promise.then(
      (v) => {
        done();
        resolve(v);
      },
      (e) => {
        done();
        reject(safeError(e));
      },
    );
    if (signal.aborted) stop();
  });
}

export async function githubVault(
  onChange = () => {},
  page = globalThis.window,
  common = () => import("./sdk/deps/common-lib.js"),
) {
  if (
    !page ||
    page.parent === page ||
    !page.document?.querySelector('meta[name="pside-host"][content="psibase"]')
  )
    return null;
  const origin = new URL(page.location.origin);
  if (origin.protocol !== "https:" || !origin.hostname.startsWith("pside."))
    return null;
  const home = new URL(origin);
  home.hostname = "home." + origin.hostname.slice(6);
  let plugin,
    hello,
    lastUser = null,
    lastSession;
  let session = new AbortController();
  const versions = new Map();
  function user() {
    const state = plugin?.state();
    return hello?.supervisor === true &&
      !hello.level &&
      state?.service === "pside" &&
      state.user &&
      state.user === hello.account
      ? state.user
      : null;
  }
  const refresh = () => {
    if (!plugin) return;
    const account = user(),
      serial = plugin.state().session;
    if (account === lastUser && serial === lastSession) return;
    lastUser = account;
    lastSession = serial;
    session.abort();
    session = new AbortController();
    versions.clear();
    queueMicrotask(onChange);
  };
  const receive = (event) => {
    const data = event.data;
    if (
      event.source !== page.parent ||
      event.origin !== home.origin ||
      data?.dock !== 1 ||
      data.type !== "hello"
    )
      return;
    hello = data;
    refresh();
  };
  page.addEventListener("message", receive);
  try {
    const { clientPlugin } = await common();
    plugin = clientPlugin();
    if (
      !["callAs", "state", "onState"].every(
        (m) => typeof plugin[m] === "function",
      )
    )
      throw Error();
    plugin.onState(refresh);
    refresh();
  } catch {
    page.removeEventListener("message", receive);
    return null;
  }

  function bind(input, signal, rotate = false) {
    const account = user();
    if (!account) throw Error(unavailable);
    const repo = repository(input);
    const serial = plugin.state().session;
    const currentSession = session.signal;
    const active = signal
      ? AbortSignal.any([currentSession, signal])
      : currentSession;
    if (rotate) versions.set(repo, (versions.get(repo) || 0) + 1);
    const version = versions.get(repo);
    function check() {
      if (
        currentSession.aborted ||
        user() !== account ||
        plugin.state().session !== serial
      )
        throw Error(changed);
      if (active.aborted) throw cancelled();
      if (versions.get(repo) !== version)
        throw Error("The GitHub credential changed. Retry the request.");
    }
    check();
    const dispatch = async (cmd) =>
      plugin.callAs(account, "github_http", {
        request: JSON.stringify({ ...cmd, repo }),
      });
    async function send(cmd, operationSignal) {
      check();
      const stop = operationSignal
        ? AbortSignal.any([active, operationSignal])
        : active;
      if (stop.aborted) throw cancelled();
      const cancel = () => {
        if (cmd.job && user() === account && plugin.state().session === serial)
          dispatch({ action: "cancel", job: cmd.job }).catch(() => {});
      };
      let reply;
      try {
        reply = await waitFor(dispatch(cmd), stop, cancel);
      } finally {
        check();
      }
      if (stop.aborted) throw cancelled();
      try {
        return JSON.parse(reply);
      } catch {
        throw Error(reconnect);
      }
    }
    return { account, repo, send, active, check };
  }

  function state(answer) {
    if (typeof answer?.ready !== "boolean") throw Error(reconnect);
    if (!answer.ready) return { ready: false, state: answer.state };
    if (
      !answer.version ||
      answer.policy?.origin !== "https://api.github.com" ||
      answer.policy.auth !== "bearer" ||
      answer.policy.delegated !== false ||
      !Array.isArray(answer.policy.routes)
    )
      throw Error(reconnect);
    return {
      ready: true,
      write: answer.policy.routes.some((r) => r.method === "PATCH"),
    };
  }

  async function status(input, signal) {
    const { account, repo, send, check } = bind(input, signal);
    const info = state(await send({ action: "status" }));
    const previous = await legacy(page, account, repo, false).catch(
      () => false,
    );
    check();
    return { ...info, previous };
  }
  async function setup(input, write, signal) {
    const { account, repo, send, check, active } = bind(input, signal, true);
    const ticket = id();
    const deadline = Date.now() + 185000;
    let answer = await send({ action: "setup", ticket, write });
    while (answer?.pending) {
      if (Date.now() > deadline) throw Error("Vault setup expired. Try again.");
      await waitFor(new Promise((resolve) => setTimeout(resolve, 400)), active);
      answer = await send({ action: "status", ticket });
    }
    if (answer?.state === "declined") throw Error("Vault setup declined.");
    const info = state(answer);
    if (!info.ready || info.write !== write) throw Error(reconnect);
    await legacy(page, account, repo, true).catch(() => {});
    check();
    return info;
  }
  async function forget(input, signal) {
    const { account, repo, send, check } = bind(input, signal, true);
    await send({ action: "forget" });
    await legacy(page, account, repo, true).catch(() => {
      throw Error(
        "Credential removed. Could not clear the previous local cache.",
      );
    });
    check();
  }
  async function connection(input, signal) {
    const { repo, send } = bind(input, signal);
    const answer = await send({ action: "status" });
    const info = state(answer);
    if (!info.ready) {
      if (answer.pending || !["missing", undefined].includes(answer.state))
        throw Error(reconnect);
      return null;
    }
    return {
      write: info.write,
      async request({ repo: target, path, method, body, signal }) {
        if (repository(target) !== repo)
          throw Error("GitHub repository changed. Reconnect to Vault.");
        if (method !== "GET" && !info.write)
          throw Error("Enable push access in Vault for this repository.");
        const reply = await send(
          {
            action: "request",
            version: answer.version,
            job: id(),
            method,
            path,
            body,
          },
          signal,
        );
        if (
          !Number.isInteger(reply?.status) ||
          reply.status < 200 ||
          reply.status > 599 ||
          typeof reply.body !== "string"
        )
          throw Error(reconnect);
        const link = reply.headers?.link;
        return new Response(
          [204, 205, 304].includes(reply.status) ? null : reply.body,
          {
            status: reply.status,
            headers: typeof link === "string" ? { link } : {},
          },
        );
      },
    };
  }
  return { user, status, setup, forget, connection };
}
