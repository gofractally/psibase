// The owner settings command recovers a Vault binding if Home was closed
// during setup. After that, one prepared live query supplies the catalog
// to every React consumer, never a timer or one request per component.
import { useSyncExternalStore } from "./react.mjs";
import { clientPlugin } from "/common/common-lib.js";
import { query } from "./live-query.mjs";

const plugin = clientPlugin();
const signedOut = { account: null, connections: null };
const listeners = new Set();
let snapshot = signedOut,
  stopState,
  next = 0;

function publish(value) {
  snapshot = value;
  for (const notify of listeners) notify();
}

function signedIn(state) {
  return state.status === "live" && state.service === "github" && !!state.user;
}

function readConnections(data, user) {
  if (data?.user !== user || !Array.isArray(data.connections)) throw Error();
  for (const row of data.connections) {
    if (
      typeof row.repo !== "string" ||
      typeof row.write !== "boolean" ||
      !Array.isArray(row.grants) ||
      row.grants.some(
        (g) =>
          typeof g.app !== "string" ||
          typeof g.write !== "boolean" ||
          (g.repo != null && typeof g.repo !== "string"),
      )
    )
      throw Error();
  }
  return data.connections;
}

function open(state, retry = false) {
  const before = snapshot.account;
  const { user, session } = state;
  if (!retry && signedIn(state) && before?.user === user && before.session === session) return;
  before?.close();
  if (!signedIn(state)) return publish(signedOut);

  let stop,
    revision = 0;
  const lifetime = new AbortController();
  const account = {
    id: ++next,
    user,
    session,
    signal: lifetime.signal,
    close() {
      lifetime.abort();
      stop?.();
      stop = undefined;
    },
    current() {
      const s = plugin.state();
      return (
        !lifetime.signal.aborted &&
        account === snapshot.account &&
        signedIn(s) &&
        s.user === user &&
        s.session === session
      );
    },
    async call(method, args = {}) {
      if (!account.current()) throw Error();
      const result = await plugin.callAs(user, method, args);
      if (!account.current()) throw Error();
      return result && JSON.parse(result);
    },
    // Older local preview fixtures have no live transport. Refresh them
    // only when a command actually changes the catalog.
    async changed() {
      if (typeof plugin.live !== "function") await recover();
    },
    retry() {
      if (snapshot.account === account) open(plugin.state(), true);
    },
  };
  publish({ account, connections: null });
  function failed() {
    if (!account.current()) return;
    account.close();
    publish({ account, connections: null, error: true });
  }
  async function recover() {
    const order = ++revision;
    const result = await account.call("settings");
    const connections = readConnections({ user: result.user, connections: result.repos }, user);
    if (
      order === revision &&
      account.current() &&
      (typeof plugin.live !== "function" || typeof result.generation === "string")
    )
      publish({ account, connections, generation: result.generation });
  }
  function item(event) {
    if (!account.current()) return;
    try {
      const answer = query.read(event.answer);
      if (answer.kind !== "data" || answer.errors?.length) throw Error();
      const connections = readConnections(answer.data, user);
      const { generation } = answer.data;
      if (typeof generation !== "string") throw Error();
      publish({ account, connections, generation });
    } catch {
      failed();
    }
  }
  recover()
    .then(() => {
      if (!account.current() || typeof plugin.live !== "function") return;
      const close = plugin.live(query.request(), item, failed);
      if (account.current()) stop = close;
      else close?.();
    })
    .catch(failed);
}

function subscribe(notify) {
  listeners.add(notify);
  if (listeners.size === 1) stopState = plugin.onState((s) => open(s));
  return () => {
    listeners.delete(notify);
    if (!listeners.size) {
      stopState?.();
      snapshot.account?.close();
      snapshot = signedOut;
    }
  };
}
const read = () => snapshot;
export function useCatalog() {
  return useSyncExternalStore(subscribe, read);
}
