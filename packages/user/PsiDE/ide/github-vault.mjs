// Vault owns the key. This origin stores only its authenticated ciphertext,
// separate from every project, export, Git tree, settings file and AI prompt.
const encoder = new TextEncoder();
const unavailable = "Open PsiDE in Home and sign in with your own account to use Vault.";
const storageError = "Cannot access the encrypted GitHub cache on this device.";
const changed = "The Home session changed. Check the active account and try again.";
const invalid = "Use a fine-grained GitHub token for this repository.";
const unreadable = "Cannot open this saved token. Check your Vault or forget it and save a new token.";
const valid = token => typeof token === "string" && /^github_pat_[A-Za-z0-9_]{1,256}$/.test(token);

function repository(repo) {
  if (typeof repo !== "string" ||
      !/^[a-zA-Z0-9](?:[a-zA-Z0-9-]{0,37}[a-zA-Z0-9])?\/[a-zA-Z0-9_.-]{1,100}$/.test(repo) ||
      /\/\.{1,2}$/.test(repo) || /github_pat_/i.test(repo))
    throw Error("Use a GitHub repository name in owner/repository format.");
  return repo.toLowerCase();
}

// A Vault name is at most 64 lower-case ASCII characters. Include the purpose
// in the digest so the same repository can have unrelated settings later.
async function scope(repo) {
  const data = encoder.encode("pside/github-token/v1\n" + repo);
  const hash = new Uint8Array(await crypto.subtle.digest("SHA-256", data));
  return Array.from(hash, b => b.toString(16).padStart(2,"0")).join("");
}

// Wait for commit, never just request success. A session change can still
// abort an in-flight write. IndexedDB errors never escape with request data.
function records(indexedDB, key, op, data, signal) {
  return new Promise((resolve, reject) => {
    const fail = () => reject(Error(storageError));
    if (signal.aborted) return fail();
    let tx;
    const stop = () => {
      try { tx?.abort(); } catch {}
      fail();
    };
    let request;
    try { request = indexedDB.open("pside-vault-cache",1); }
    catch { return fail(); }
    signal.addEventListener("abort", stop, { once: true });
    const finish = () => signal.removeEventListener("abort", stop);
    request.onupgradeneeded = () => request.result.createObjectStore("sealed");
    let blocked = false;
    request.onblocked = request.onerror = () => { blocked = true; finish(); fail(); };
    request.onsuccess = () => {
      const db = request.result;
      if (blocked || signal.aborted) { db.close(); finish(); return fail(); }
      try {
        tx = db.transaction("sealed", op === "get" || op === "getKey" ? "readonly" : "readwrite");
        const store = tx.objectStore("sealed");
        const read = op === "put" ? store.put(data,key) : store[op](key);
        tx.oncomplete = () => { finish(); resolve(read.result); };
        tx.onabort = tx.onerror = () => { finish(); fail(); };
      } catch { finish(); fail(); }
      finally { db.close(); }
    };
  });
}

// Never show a transport error verbatim. It could contain request bytes.
function vaultError(error) {
  switch (error?.code) {
    case "locked": case "vault-locked":
      return Error("Unlock your Vault in Home and try again.");
    case "another-account": case "session-ended": return Error(changed);
    case "refused": return Error(unreadable);
    default: return Error("Vault is unavailable. Reopen PsiDE in Home and try again.");
  }
}

function crypt(plugin, action, name, data, user, signal) {
  return new Promise((resolve,reject) => {
    const cancel = () => reject(Error(changed));
    if (signal.aborted) return cancel();
    signal.addEventListener("abort",cancel,{once:true});
    const finish = () => signal.removeEventListener("abort",cancel);
    const send = async () => plugin[action](name,data,user);
    send().then(answer => {
      finish();
      if (signal.aborted) {
        if (action === "unseal" && answer instanceof Uint8Array) answer.fill(0);
        return;
      }
      if (!(answer instanceof Uint8Array) || !answer.length || answer.length > 4096 ||
          (action === "seal" && answer.length <= data.length))
        return reject(Error(unreadable));
      resolve(answer);
    },error => { finish(); reject(vaultError(error)); });
  });
}

export async function githubVault(onChange = () => {}, page = globalThis.window,
  common = () => import("./sdk/deps/common-lib.js")) {
  if (!page || page.parent === page || !page.document?.querySelector('meta[name="pside-host"][content="psibase"]'))
    return null;
  const origin = new URL(page.location.origin);
  if (origin.protocol !== "https:" || !origin.hostname.startsWith("pside.")) return null;
  const home = new URL(origin);
  home.hostname = "home." + origin.hostname.slice(6);
  let indexedDB;
  try { indexedDB = page.indexedDB; } catch { return null; }
  if (!indexedDB || !crypto.subtle) return null;

  let plugin, hello, lastUser = null, lastSession;
  let session = new AbortController();
  function user() {
    const state = plugin?.state();
    return hello?.supervisor === true && Array.isArray(hello.carries) && hello.carries.includes("seal") &&
      !hello.level && state?.service === "pside" && state.user && state.user === hello.account
        ? state.user : null;
  }
  const refresh = () => {
    if (!plugin) return;
    const current = user(), serial = plugin.state().session;
    if (current === lastUser && serial === lastSession) return;
    lastUser = current;
    lastSession = serial;
    session.abort();
    session = new AbortController();
    queueMicrotask(onChange);
  };
  // The public plugin state omits delegated role level. Listen BEFORE the
  // singleton starts its handshake. No trusted hello means no token access.
  const receive = event => {
    const data = event.data;
    if (event.source !== page.parent || event.origin !== home.origin ||
        data?.dock !== 1 || data.type !== "hello") return;
    hello = data;
    refresh();
  };
  page.addEventListener("message",receive);
  try {
    const {clientPlugin} = await common();
    plugin = clientPlugin();
    if (!["seal","unseal","state","onState"].every(m=>typeof plugin[m] === "function") ||
        hello?.level || (hello && !hello.carries?.includes("seal"))) throw Error();
    plugin.onState(refresh);
    refresh();
  } catch {
    page.removeEventListener("message",receive);
    return null;
  }

  const versions = new Map();
  async function run(op, input, token, signal) {
    const account = user();
    if (!account) {
      if (op === "has") return false;
      throw Error(unavailable);
    }
    const repo = repository(input);
    if (op === "save" && !valid(token)) throw Error(invalid);
    const serial = plugin.state().session;
    const sessionSignal = session.signal;
    const active = signal ? AbortSignal.any([sessionSignal,signal]) : sessionSignal;
    const id = account+"\n"+repo;
    if (!active.aborted && (op==="save" || op==="forget")) versions.set(id, (versions.get(id)||0)+1);
    const version = versions.get(id);
    const check = () => {
      if (sessionSignal.aborted || user() !== account || plugin.state().session !== serial) throw Error(changed);
      if (active.aborted) throw new DOMException("GitHub operation cancelled.","AbortError");
      if (version !== versions.get(id)) throw Error("The saved token changed. Try again.");
    };
    check();
    try {
      const name = await scope(repo);
      const key = [origin.origin,"pside",account,name];
      check();
      if (op === "save") {
        const plain = encoder.encode(token);
        try {
          const sealed = await crypt(plugin,"seal",name,plain,account,active);
          check();
          await records(indexedDB,key,"put",sealed,active);
        } finally { plain.fill(0); }
      } else if (op === "forget") {
        await records(indexedDB,key,"delete",undefined,active);
      } else {
        const sealed = await records(indexedDB,key,op==="has"?"getKey":"get",undefined,active);
        check();
        if (op === "has") return sealed !== undefined;
        if (sealed === undefined) return "";
        if (!(sealed instanceof Uint8Array) || !sealed.length || sealed.length > 4096) throw Error(unreadable);
        const plain = await crypt(plugin,"unseal",name,sealed,account,active);
        try {
          check();
          const result = new TextDecoder("utf-8",{ignoreBOM:true}).decode(plain);
          if (!valid(result)) throw Error(unreadable);
          return result;
        } finally { plain.fill(0); }
      }
    } finally { check(); }
  }
  return {
    user,
    has: (repo,signal) => run("has",repo,undefined,signal),
    save: (repo,token,signal) => run("save",repo,token,signal),
    load: (repo,signal) => run("load",repo,undefined,signal),
    forget: (repo,signal) => run("forget",repo,undefined,signal),
  };
}
