// An explicit offline copy belongs to this browser profile. It confers no
// permission in the broker. Home's cached account label is not authentication.
import { openGitStore, sameRepo, storeError, writeRepo } from "./git-store.mjs";
import { importGit, pointBranch, isAncestor, switchBranch } from "./git.mjs";

const database = "psibase.git.offline.v1";
let opened;
function connection() {
  if (!opened)
    opened = new Promise((resolve, reject) => {
      const req = indexedDB.open(database, 1);
      req.onupgradeneeded = () => {
        req.result.createObjectStore("names");
        req.result.createObjectStore("projects");
      };
      req.onerror = () => reject(req.error);
      req.onsuccess = () => {
        const db = req.result;
        db.onversionchange = () => {
          db.close();
          opened = null;
        };
        resolve(db);
      };
    }).catch((err) => {
      opened = null;
      throw err;
    });
  return opened;
}
async function catalog(name) {
  const db = await connection();
  return new Promise((resolve, reject) => {
    const tx = db.transaction("names", name ? "readwrite" : "readonly");
    const table = tx.objectStore("names");
    const request = name ? table.add(true, name) : table.getAllKeys();
    tx.oncomplete = () => resolve(request.result);
    tx.onabort = () =>
      reject(
        tx.error?.name === "ConstraintError"
          ? Error("Choose an unused repository name.")
          : tx.error,
      );
  });
}
const valid = (s) =>
  /^[a-zA-Z0-9][a-zA-Z0-9._-]{0,95}$/.test(s) &&
  !s.includes("..") &&
  !s.endsWith(".") &&
  !s.endsWith(".lock");
export async function deviceCall({ op, name }) {
  if (op === "list") return catalog();
  if (op === "create") {
    if (!valid(name))
      throw Error("Use letters, numbers, periods, underscores or hyphens.");
    return catalog(name);
  }
  if (op !== "refs") throw Error("Connect to Home to use this action.");
  if (!(await catalog()).includes(name))
    throw Error("Choose a saved repository.");
  const snapshot = await openGitStore(await connection()).read(name);
  const refs = Object.fromEntries(snapshot?.branches || []);
  let bytes = 0;
  if (snapshot)
    for (const obj of snapshot.objects.values()) bytes += obj.bytes.length;
  return { name, write: true, grants: {}, refs, bytes, snapshot };
}
export async function saveDevice(name, repo, previous) {
  const db = await connection();
  const next = repo ? { ...repo, writeID: crypto.randomUUID() } : null;
  return new Promise((resolve, reject) => {
    const tx = db.transaction(["names", "projects"], "readwrite");
    const names = tx.objectStore("names"),
      data = tx.objectStore("projects");
    const present = names.get(name),
      prior = data.get(name);
    prior.onsuccess = () => {
      if (!present.result || !sameRepo(prior.result, previous))
        return tx.abort();
      if (next) return writeRepo(data, name, next, prior.result);
      // Remove the index, catalog entry and every immutable object of this
      // repository together. Refuse to clear an unknown storage format.
      if (prior.result && prior.result.storage !== "git-objects-v1")
        return tx.abort();
      if (prior.result)
        data.delete(
          IDBKeyRange.bound(
            [prior.result.storage, name],
            [prior.result.storage, name, []],
          ),
        );
      data.delete(name);
      names.delete(name);
    };
    tx.oncomplete = () => resolve(next);
    tx.onabort = () =>
      reject(
        tx.error
          ? storeError(tx)
          : Error("Offline copy changed. Refresh before trying again."),
      );
  });
}
// Only the active branch is copied. Other local branches and any offline
// work are retained. The store checks the exact generation before moving a ref.
export async function keepBranch(name, incoming) {
  if (name.split("/").length > 2 || !name.split("/").every(valid))
    throw Error("Invalid repository name.");
  if (!(await catalog()).includes(name)) await catalog(name);
  const current = await openGitStore(await connection()).read(name);
  const branch = incoming.branch;
  const prior = current?.branches.get(branch);
  if (prior && !isAncestor(incoming, prior))
    throw Error(
      "Your offline copy has other changes. Save to a new branch first.",
    );
  const next = await importGit(current, incoming);
  await saveDevice(
    name,
    switchBranch(pointBranch(next, branch, incoming.head), branch),
    current,
  );
}
