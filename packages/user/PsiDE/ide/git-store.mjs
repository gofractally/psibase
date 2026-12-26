// Independent of the editor's project names and database version. The ref
// and immutable object rows share one store so the caller can atomically
// include the checkout, account-specific links and its optimistic write stamp.
import { normalizeRepo } from "./git.mjs";

const format = "git-objects-v1";
const keyOf = (key, oid) => [format, key, oid];
const failures = new WeakMap();
export const storeError = (tx) =>
  failures.get(tx) || tx.error || Error("Git storage transaction aborted.");

export const sameRepo = (a, b) =>
  a?.head === b?.head && (a?.branch || "main") === (b?.branch || "main") &&
  a?.writeID === b?.writeID;

function abort(tx, error) {
  failures.set(tx, error);
  tx.abort();
}

// Shared by the two persistence adapters. Never let missing objects or an
// unsupported schema turn an existing checkout into an empty repository.
export function objectIndex(record) {
  if (!record) return new Set();
  if (record.objects instanceof Map) return new Set(record.objects.keys());
  if (record.storage !== format || !Array.isArray(record.objectIDs))
    throw Error("Unsupported Git storage format.");
  const ids = new Set(record.objectIDs);
  if (ids.size !== record.objectIDs.length) throw Error("Invalid Git object index.");
  for (const id of ids)
    if (typeof id !== "string" || !/^[a-f0-9]{40}$/.test(id))
      throw Error("Invalid Git object ID.");
  return ids;
}

export function splitRepo(repo, prior, add) {
  const existing = objectIndex(prior);
  const { objects, ...index } = repo;
  for (const id of existing)
    if (!objects.has(id)) throw Error("Git update would drop existing objects.");
  const legacy = prior?.objects instanceof Map;
  for (const [id, object] of objects) {
    if (!legacy && existing.has(id)) continue;
    if (!/^[a-f0-9]{40}$/.test(id) || !(object.bytes instanceof Uint8Array) ||
        !["blob","tree","commit"].includes(object.kind))
      throw Error("Invalid Git object.");
    add(id, object);
  }
  return { ...index, storage: format, objectIDs: [...objects.keys()] };
}

export function joinRepo(record, objects) {
  const { storage, objectIDs, ...index } = record;
  return normalizeRepo({ ...index, objects });
}

// Use add for immutable objects. A duplicate, quota failure or synchronous
// structured-clone error aborts the whole transaction, including any caller
// writes already queued in the same transaction.
export function writeRepo(store, key, next, prior) {
  try {
    const index = splitRepo(next, prior, (id, object) => store.add(object, keyOf(key,id)));
    store.put(index, key);
  } catch (error) {
    abort(store.transaction, error);
  }
}

// Call inside the same transaction that reads the checkout. A legacy repo
// remains readable in a readonly transaction. In a readwrite transaction the
// old single record is replaced only on successful migration of every object.
export function readRepo(store, key, ready) {
  const tx = store.transaction;
  const request = store.get(key);
  request.onsuccess = () => {
    try {
      const record = request.result;
      if (!record) return ready(null);
      if (record.objects instanceof Map) {
        const repo = normalizeRepo(record);
        if (tx.mode === "readwrite") writeRepo(store, key, repo, record);
        return ready(repo);
      }
      const ids = objectIndex(record).values(), objects = new Map();
      // Bound outstanding requests even on repositories with long histories.
      let pending = 0;
      function fetchBatch() {
        for (let i = 0; i < 128; ++i) {
          const { done, value: id } = ids.next();
          if (done) break;
          ++pending;
          const get = store.get(keyOf(key,id));
          get.onsuccess = () => {
            if (!get.result) return abort(tx, Error("Missing Git object " + id));
            objects.set(id, get.result);
            if (--pending === 0) {
              try { fetchBatch(); } catch (error) { abort(tx, error); }
            }
          };
        }
        if (!pending) ready(joinRepo(record, objects));
      }
      fetchBatch();
    } catch (error) { abort(tx, error); }
  };
}

// Convenience API for a Git application with no separate checkout to write.
// The returned repository carries the write generation for the next save.
export function openGitStore(db, {store = "projects"} = {}) {
  function run(task) {
    return new Promise((resolve, reject) => {
      const tx = db.transaction(store, "readwrite");
      let result;
      tx.oncomplete = () => resolve(result);
      tx.onabort = () => reject(storeError(tx));
      task(tx.objectStore(store), value => { result = value; });
    });
  }
  return {
    read: key => run((table, ready) => readRepo(table,key,ready)),
    save: (key, next, previous) => {
      const snapshot = { ...normalizeRepo(next), writeID: crypto.randomUUID() };
      return run((table, ready) => {
        const prior = table.get(key);
        prior.onsuccess = () => {
          if (!sameRepo(prior.result, previous))
            return abort(table.transaction, Error("Git repository changed. Reopen before saving."));
          writeRepo(table,key,snapshot,prior.result);
          ready(snapshot);
        };
      });
    },
  };
}
