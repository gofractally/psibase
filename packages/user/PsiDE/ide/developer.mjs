// Shared by App Store and PsiDE. Render publisher data as text, never modules,
// scripts, markup or URLs to fetch. Only store-read talks to the network.


const decoder = new TextDecoder("utf-8", { fatal: true });
const directory = /^bafybei[a-z2-7]{51}[aeimquy4]$/;
export const appAccount = (value) =>
  typeof value === "string" && /^[a-z][a-z0-9-]{0,23}$/.test(value) &&
  !value.startsWith("x-") && !value.includes("--") && !value.endsWith("-");

export function releaseAddress(account, revision) {
  const app = String(account).trim().replace(/^@/, "");
  if (!appAccount(app)) throw Error("Enter a primary app account, such as git.");
  if (revision && (typeof revision !== "string" || !directory.test(revision)))
    throw Error("Invalid release folder ID.");
  return { account: app, revision: revision || undefined };
}

function json(bytes) {
  if (!bytes || bytes.length > 1024 * 1024) return;
  try {
    const data = JSON.parse(decoder.decode(bytes));
    if (data && typeof data === "object" && !Array.isArray(data)) return data;
  } catch { /* A malformed document remains inspectable as source. */ }
}
const short = (v, n) => typeof v === "string" && v.length <= n && !/[\x00-\x1f\x7f\u202a-\u202e\u2066-\u2069]/u.test(v) ? v : "";
export function displayFile(data, path) {
  if (!(data instanceof Uint8Array)) return "File unavailable.";
  const limit = 512 * 1024;
  try {
    const part = data.subarray(0, limit);
    if (!part.includes(0)) {
      // Stream mode avoids truncating a multibyte code point at the limit.
      const text = new TextDecoder("utf-8", {fatal:true}).decode(part, {stream:data.length>limit});
      if (data.length > limit) return text + "\n\nPreview limited to 512 KiB.";
      if (path.endsWith(".json")) {
        try {
          const formatted = JSON.stringify(JSON.parse(text), null, 2);
          if (formatted.length <= limit) return formatted;
        } catch { /* Show invalid JSON verbatim. */ }
      }
      return text;
    }
  } catch { /* binary */ }
  return "Binary file · " + data.length.toLocaleString() + " bytes";
}

export function releaseDetails(account, { files, cid, latest, history }) {
  if (!(files instanceof Map) || !directory.test(cid)) throw Error("Missing release data.");
  const source = new Map();
  const docs = [], schemas = [], metadata = [], paths = [];
  for (const path of [...files.keys()].sort()) {
    if (path.startsWith("source/")) {
      source.set(path.slice(7), files.get(path));
      paths.push(path);
    } else metadata.push(path);
    if (/^(?:source\/)?(?:release\/)?(?:schema\/.*\.json|server\/.*\.schema\.json|.*\.graphql|.*\.gql)$/i.test(path)) schemas.push(path);
    if (/(?:^|\/)(?:readme(?:\.\w+)?|[^/]+\.(?:md|mdx|rst))$/i.test(path) || /(?:^|\/)docs\/api\//.test(path)) docs.push(path);
  }
  const project = json(source.get("pside.json"));
  const manifest = json(files.get("appstore/developer.json") ?? source.get("release/appstore/developer.json"));
  const info = manifest?.format === 1 ? manifest : undefined;
  const doc = "source/" + short(info?.documentation, 512);
  const first = files.has(doc) ? doc : "source/README.md";
  if (files.has(first)) {
    if (docs.includes(first)) docs.splice(docs.indexOf(first), 1);
    docs.unshift(first);
  }
  const repo = info?.repository;
  const repository = {
    head: typeof info?.snapshot?.head === "string" && /^[0-9a-f]{40}$/.test(info.snapshot.head) ? info.snapshot.head : "",
    url: short(repo?.url, 512),
    path: short(repo?.path, 512),
    commit: typeof repo?.commit === "string" && /^(?:[a-f0-9]{40}|[a-f0-9]{64})$/.test(repo.commit) ? repo.commit : "",
  };
  const versions = new Map();
  function add(version, label, origin) {
    if (typeof version !== "string" || !directory.test(version) || versions.has(version) || versions.size >= 100) return;
    versions.set(version, {version, label:short(label,96) || version.slice(0,14) + "…", origin});
  }
  add(latest, "Current release", "App Store");
  const entries = Array.isArray(history) ? history : [];
  for (const row of entries) add(row?.version, row?.label, row?.source === "publisher" ? "Publisher" : "App Store");
  add(cid, "Selected release", "Selected");

  return {account, cid, latest, files, source, paths, docs, schemas, metadata, project, manifest:info, repository, versions:[...versions.values()]};
}

// A release may include notes for several service, client, live and query
// schemas. Match each independently. Stale notes must never change a type,
// invent an operation, or hide the current interface.
export async function pairDocumentation(release) {
  const attached = new Map();
  const digest = async data => Array.from(new Uint8Array(
    await crypto.subtle.digest("SHA-256",data)
  ), n=>n.toString(16).padStart(2,"0")).join("");
  const raw = release.source.get("docs/api-reference.json");
  const notes = raw?.length <= 1024 * 1024 ? json(raw) : null;
  const index = notes?.format === "psibase.explorer" && notes.version === 1 ? notes.schemas : null;
  for (const path of release.schemas.filter(p => /^schema\/[^/]+\.(?:json|graphql|gql)$/.test(p)).slice(0,64)) {
    const data = release.files.get(path);
    if (!data || data.length > 1024 * 1024) continue;
    const native = path.endsWith(".json") ? release.files.get(path.slice(0,-5)+".docs.json") : null;
    const doc = native?.length <= 262144 ? json(native) : null;
    const record = index && Object.hasOwn(index,path) ? index[path] : null;
    if (!doc && !record) continue;
    const hash = await digest(data);
    const trusted = doc?.format === "psibase.api-docs" && doc.version === 1 && doc.schemaSha256 === hash;
    const entries = record?.sha256 === hash ? record.entries : null;
    if (trusted || entries) attached.set(path,{native:trusted ? doc : null, entries});
  }
  return {...release, documentation:attached};
}

export async function inspectRelease(network, account, revision, log = () => {}) {
  const request = releaseAddress(account, revision);
  const { readDeveloper } = await import("./store-read.mjs");
  const result = await readDeveloper(network, request.account, request.revision, log);
  if (request.revision && result.cid !== request.revision)
    throw Error("The selected release changed. Choose a revision again.");
  return pairDocumentation(releaseDetails(request.account, result));
}
