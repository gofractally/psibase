// In Home, PsiDE holds a revocable @github app grant. The GitHub plugin
// constructs and enforces operations. Only its own view can configure Vault.
const unavailable =
  "Open PsiDE in Home and sign in with your own account to use Vault.";
const changed =
  "The Home session changed. Check the active account and try again.";
const reconnect =
  "Check your credential and PsiDE permissions in the GitHub app.";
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
      return Error("GitHub access declined.");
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
    dock,
    hello,
    lastUser = null,
    lastOwner = null,
    lastSession;
  let session = new AbortController();
  const versions = new Map();
  // Transient network state disables remote requests but keeps an
  // authenticated Home user's already-downloaded projects available.
  function localUser() {
    const state = plugin?.state();
    return hello?.supervisor === true &&
      !hello.level &&
      state?.service === "pside" &&
      state.user &&
      state.user === hello.account
      ? state.user
      : null;
  }
  function user() {
    const status = plugin?.state().status;
    return status === undefined || status === "live" ? localUser() : null;
  }
  const refresh = () => {
    if (!plugin) return;
    const account = user(),
      serial = plugin.state().session;
    const owner = localUser();
    if (account === lastUser && owner === lastOwner && serial === lastSession) return;
    lastOwner = owner;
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
    const lib = await common();
    const { clientPlugin } = lib;
    dock = lib.dock;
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
    const repo = input === "*" ? "*" : repository(input);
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
    function dispatch({ action, ...fields }) {
      if (action !== "poll") fields.repo = repo;
      return plugin.callAs(account, "github_" + action, fields);
    }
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
        if (cmd.action === "release") return;
        if (cmd.action === "authorize" && /^[a-f0-9]{32}$/.test(reply))
          return reply;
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
      !/^[a-f0-9]{32}$/.test(answer.grant) ||
      typeof answer.write !== "boolean"
    )
      throw Error(reconnect);
    return { ready: true, write: answer.write, ...(answer.scope === "*" ? {all:true} : {}) };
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
    const request = await send({ action: "authorize", write });
    if (
      typeof request !== "string" ||
      !/^[a-f0-9]{32}$/.test(request) ||
      !dock?.open
    )
      throw Error(reconnect);
    // Only the foreground app can ask Vault to configure its credential.
    // The receiving plugin resolves this opaque id to the authenticated
    // caller, repository and scope. Never pass those fields through a URL.
    dock.open("github", "/?request=" + request);
    const deadline = Date.now() + 600000;
    let answer;
    do {
      if (Date.now() > deadline)
        throw Error("GitHub approval expired. Try again.");
      await waitFor(new Promise((resolve) => setTimeout(resolve, 650)), active);
      answer = await send({ action: "poll", id: request });
    } while (answer?.pending);
    if (answer?.state === "declined") throw Error("GitHub access declined.");
    const info = state(answer);
    if (!info.ready || info.write !== write) throw Error(reconnect);
    await legacy(page, account, repo, true).catch(() => {});
    check();
    return info;
  }
  async function forget(input, signal) {
    const { account, repo, send, check } = bind(input, signal, true);
    await send({ action: "release" });
    await legacy(page, account, repo, true).catch(() => {
      throw Error("Access removed. Could not clear the previous local cache.");
    });
    check();
  }
  // Only this typed discovery operation accepts a wildcard. Git objects,
  // refs and branch changes always target an explicit repository.
  async function repositories(page, signal, read = bind) {
    if (!Number.isSafeInteger(page) || page < 1) throw Error("Invalid page");
    const { send } = read("*",signal);
    const answer = await send({action:"status"});
    if (!state(answer).all) throw Error("Request access to all repositories first.");
    const reply = await send({action:"execute", grant:answer.grant, job:id(),
      operation:JSON.stringify({op:"repositories",page})});
    if (reply?.status !== 200 || typeof reply.body !== "string") throw Error(reconnect);
    try {
      const rows = JSON.parse(reply.body);
      if (!Array.isArray(rows) || rows.length > 100) throw Error();
      return rows.map(row => ({repo:repository(row.full_name), private:row.private === true}));
    } catch { throw Error(reconnect); }
  }
  async function connection(input, signal, read = bind) {
    const { repo, send } = read(repository(input), signal);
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
          throw Error("GitHub repository changed. Request access again.");
        if (method !== "GET" && !info.write)
          throw Error(
            "Enable push access in the GitHub app for this repository.",
          );
        const reply = await send(
          {
            action: "execute",
            grant: answer.grant,
            job: id(),
            operation: JSON.stringify(githubOperation(path, method, body)),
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
  // Open a prepared subscription only while a GitHub surface is visible.
  // The revision is an invalidation hint. Authorization still comes from
  // checking each effective grant, even on a host without live transport.
  function watchAccess(changed, unavailable) {
    const owner = user(), lifetime = session.signal;
    if (!owner || !plugin.live) return () => {};
    let stopped = false, stop, previous;
    const close = () => {
      if (stopped) return;
      stopped = true;
      lifetime.removeEventListener("abort", close);
      stop?.();
    };
    const failed = () => {
      if (stopped) return;
      close();
      unavailable();
    };
    lifetime.addEventListener("abort", close, { once: true });
    import("./live-query.mjs").then(({ query }) => {
      if (stopped) return;
      stop = plugin.live(query.request({ github: true }), item => {
        if (stopped) return;
        try {
          const { kind, data, errors } = query.read(item.answer);
          if (kind !== "data" || errors.length || data.user !== owner || user() !== owner ||
              !/^[a-f0-9]{64}$/.test(data.github)) return failed();
          if (previous === data.github) return;
          const first = previous === undefined;
          previous = data.github;
          changed(first);
        } catch {
          failed();
        }
      }, failed);
      if (stopped) stop?.();
    }).catch(failed);
    return close;
  }
  // Pin the grants that supplied this picker. A named grant can override
  // the all-repositories grant, so checking "*" alone is insufficient.
  // IDs stay inside this closure and never enter the DOM or project storage.
  function catalog(onLoss) {
    const pinned = new Map();
    let invalid = false;
    function observe(repo, answer) {
      const info = state(answer);
      if (!info.ready || answer.pending || (answer.state && answer.state !== "ready") ||
          (!info.all && answer.scope !== repo) ||
          (repo === "*" && !info.all)) throw Error(reconnect);
      const scope = info.all ? "*" : repo;
      const revision = answer.grant + ":" + info.write;
      if (pinned.has(repo) && pinned.get(repo).scope !== scope) throw Error(reconnect);
      if (pinned.has(scope) && pinned.get(scope).revision !== revision) throw Error(reconnect);
      pinned.set(repo, { scope, revision });
    }
    function read(input, signal) {
      const { repo, send } = bind(input, signal);
      return {
        repo,
        async send(cmd, operationSignal) {
          if (invalid) throw Error(reconnect);
          try {
            const reply = await send(cmd, operationSignal);
            if (invalid) throw Error(reconnect);
            if (cmd.action === "status") observe(repo, reply);
            if (reply?.status === 401 || reply?.status === 403) throw Error(reconnect);
            return reply;
          } catch (error) {
            if (!invalid && !signal?.aborted && !operationSignal?.aborted) {
              invalid = true;
              pinned.clear();
              onLoss();
            }
            throw error;
          }
        },
      };
    }
    return {
      repositories: (page, signal) => repositories(page, signal, read),
      connection: (repo, signal) => connection(repo, signal, read),
      async revalidate(signal, selected) {
        // GitHub's plugin checks Vault status locally. One check covers all
        // wildcard scan results. Also check the effective selected grant.
        const scopes = new Set(["*", ...Array.from(pinned.values(), row => row.scope)]);
        if (selected && pinned.has(selected)) scopes.add(selected);
        for (const scope of scopes) {
          signal?.throwIfAborted();
          await read(scope, signal).send({ action: "status" });
        }
        if (invalid) throw Error(reconnect);
      },
    };
  }
  return { user, localUser, status, setup, forget, connection, repositories, catalog, watchAccess };
}

// The local editor and public reader use GitHub REST. Translate their exact
// operations at the Home boundary. The receiving plugin independently
// validates the typed data and constructs the only allowed routes.
export function githubOperation(path, method, body) {
  let m;
  if (method === "GET" && body === undefined) {
    if (path === "") return { op: "repository" };
    if ((m = /^\/branches\?per_page=100&page=(\d+)$/.exec(path)))
      return { op: "branches", page: Number(m[1]) };
    if ((m = /^\/branches\/([^?#]+)$/.exec(path)))
      return { op: "branch", branch: decodeURIComponent(m[1]) };
    if (
      (m = /^\/commits\?sha=([0-9a-f]{40})&per_page=30&page=(\d+)$/.exec(path))
    )
      return { op: "history", sha: m[1], page: Number(m[2]) };
    if (
      (m = /^\/compare\/([0-9a-f]{40})\.\.\.([0-9a-f]{40})\?per_page=1$/.exec(
        path,
      ))
    )
      return { op: "compare", base: m[1], head: m[2] };
    if ((m = /^\/git\/ref\/heads\/([^?#]+)$/.exec(path)))
      return { op: "ref", branch: decodeURIComponent(m[1]) };
    if ((m = /^\/git\/(commit|blob)s\/([0-9a-f]{40})$/.exec(path)))
      return { op: m[1], sha: m[2] };
    if ((m = /^\/git\/trees\/([0-9a-f]{40})(\?recursive=1)?$/.exec(path)))
      return { op: "tree", sha: m[1], recursive: !!m[2] };
  }
  if (method === "POST" || method === "PATCH") {
    const input = JSON.parse(body);
    if (method === "PATCH") {
      if (
        input.force === false &&
        (m = /^\/git\/refs\/heads\/([^?#]+)$/.exec(path))
      )
        return {
          op: "advanceBranch",
          branch: decodeURIComponent(m[1]),
          sha: input.sha,
        };
    } else {
      if (path === "/git/refs" && /^refs\/heads\//.test(input.ref))
        return {
          op: "createBranch",
          branch: input.ref.slice(11),
          sha: input.sha,
        };
      if (path === "/git/blobs" && input.encoding === "base64")
        return { op: "putBlob", content: input.content };
      if (path === "/git/trees") return { ...input, op: "putTree" };
      if (path === "/git/commits") return { ...input, op: "putCommit" };
    }
  }
  throw Error("Unsupported GitHub operation.");
}
