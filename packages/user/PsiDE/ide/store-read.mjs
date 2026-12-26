// Public app data. Only same-origin proxy reads may use a browser session.
// The selected network identifies the currently
// listed version. The bytes themselves must reproduce that version locally.
import { accountNumber, accountName } from "./sdk/account-codec.mjs";
import { createPql } from "./sdk/live-host.mjs";

const encode = new TextEncoder();
const decode = new TextDecoder("utf-8", { fatal: true });
const MiB = 1024 * 1024,
  maxBytes = 64 * MiB,
  maxFiles = 4096;
const isCid = (id) =>
  typeof id === "string" && /^baf(?:yb|kr)ei[a-z2-7]{51}[aeimquy4]$/.test(id);
const directory = (id) => isCid(id) && id.startsWith("bafybei");
const check = (test, message) => {
  if (!test) throw Error(message);
};
const json = (bytes) => JSON.parse(decode.decode(bytes));
const text = (s) => encode.encode(s);

function endpoint(network) {
  const value = String(network).trim();
  check(
    /^(?:https?:\/\/)?[a-z0-9.-]+(?::[0-9]+)?\/?$/i.test(value),
    "Use a network domain or an HTTPS origin without credentials or a path.",
  );
  const url = new URL(value.includes("://") ? value : "https://" + value);
  const domain = url.hostname;
  check(
    domain
      .split(".")
      .every((part) => /^[a-z0-9](?:[a-z0-9-]*[a-z0-9])?$/.test(part)) &&
      !/^[0-9.]+$/.test(domain),
    "Use the network domain with service subdomains.",
  );
  check(
    url.protocol === "https:" ||
      domain === "localhost" ||
      domain.endsWith(".localhost"),
    "Public network reads require HTTPS. HTTP is available on localhost.",
  );
  const host = (app) => url.protocol + "//" + app + "." + url.host;
  // A same-network app can read through its own public data proxy, even
  // when the returned folder listing lacks cross-origin headers.
  const here = globalThis.location?.origin;
  const local = here === host("pside") || here === host("appstore");
  return {
    local,
    base: (app) => (local ? here + "/proxy/" + app : host(app)),
  };
}

async function limited(reply, max) {
  const reader = reply.body?.getReader();
  if (!reader) return new Uint8Array();
  let size = 0;
  const chunks = [];
  while (true) {
    const { done, value } = await reader.read();
    if (done) break;
    size += value.length;
    if (size > max) {
      await reader.cancel();
      throw Error("The store sent more bytes than expected.");
    }
    chunks.push(value);
  }
  if (chunks.length === 1) return chunks[0];
  const data = new Uint8Array(size);
  let at = 0;
  for (const chunk of chunks) {
    data.set(chunk, at);
    at += chunk.length;
  }
  return data;
}

function reader(network, token) {
  const { base, local } = endpoint(network);
  async function ask(app, path, max, body, type) {
    const controller = new AbortController();
    const timer = setTimeout(() => controller.abort(), 45000);
    try {
      let response;
      try {
        const headers = body == null ? {} : { "Content-Type": type };
        if (token)
          headers.Authorization =
            "Bearer " + token.trim().replace(/^bearer +/i, "");
        response = await fetch(base(app) + path, {
          method: body == null ? "GET" : "POST",
          headers,
          ...(body == null ? {} : { body }),
          // Browser-managed sessions stay on the selected network's own
          // PsiDE host. Only the native CLI can opt into bearer authentication.
          credentials: local ? "same-origin" : "omit",
          redirect: "error",
          cache: "no-store",
          referrerPolicy: "no-referrer",
          mode: "cors",
          signal: controller.signal,
        });
      } catch (cause) {
        const hint =
          path.includes("?first=") && globalThis.location
            ? " This network may limit folder reads by CID. Try @account, the network’s PsiDE, or the CLI."
            : " Check the network name, HTTPS certificate and browser access.";
        throw Error("Could not read " + app + " on this network." + hint, {
          cause,
        });
      }
      if (!response.ok) {
        await response.body?.cancel();
        if (response.status === 401 || response.status === 403)
          throw Error(
            app +
              " returned HTTP " +
              response.status +
              ". This network restricts public reads. Open its PsiDE while signed in to Home, or verify an exported app folder locally.",
          );
        throw Error(
          app +
            " " +
            path.split("?")[0] +
            " returned HTTP " +
            response.status +
            ".",
        );
      }
      return await limited(response, max);
    } finally {
      clearTimeout(timer);
    }
  }
  const pql = createPql({
    schema: (app) => ask(app, "/pql-schema", 2 * MiB),
    async post(app, type, body) {
      const binary = type === "application/x-pql";
      const bytes = await ask(
        app,
        binary ? "/pql" : "/graphql",
        2 * MiB,
        body,
        binary ? "application/octet-stream" : "application/graphql",
      );
      return { body: bytes, block: 0 };
    },
  });
  async function query(app, document) {
    const reply = await pql.post(
      app,
      "application/graphql",
      text(document),
      false,
    );
    const answer = json(reply.body);
    check(
      answer?.data && !answer.errors?.length,
      app +
        " could not answer the public query. " +
        String(answer?.errors?.[0]?.message || "").slice(0, 200),
    );
    return answer.data;
  }
  async function listed(account) {
    const result = await query(
      "appstore",
      "{app(account:" + JSON.stringify(account) + "){card{account version}}}",
    );
    const card = result?.app?.card;
    check(card, "@" + account + " is not currently listed in this App Store.");
    // A long, valid handle can be represented by a tagged u64 in the
    // public card. Only accept its exact round trip through Psibase.
    const id = accountNumber(account);
    check(
      card.account === account ||
        (id !== 0n && card.account === accountName(id)),
      "App Store returned a different account.",
    );
    check(directory(card.version), "This listing has no app folder CID.");
    return card.version;
  }
  async function page(account, path, id, after) {
    if (!account) {
      return json(
        await ask(
          "ipfs",
          "/ipfs/" + id + "?first=200&after=" + encodeURIComponent(after),
          MiB,
        ),
      );
    }
    // Files has a public folder-by-path API. Each page is bound to the
    // expected ID to catch a release that changes during traversal.
    const quote = JSON.stringify;
    const result = await query(
      "ipfs",
      "{folder(account:" +
        quote(account) +
        ",path:" +
        quote(path) +
        ",first:200,after:" +
        quote(after) +
        "){id count hasNextPage endCursor entries{name kind size handle encoding}}}",
    );
    return result.folder;
  }
  return {
    query,
    listed,
    async history(user) {
      // Account names are restricted before interpolation. No user SQL or
      // arbitrary event query is accepted by this API.
      check(/^[a-z0-9-]{1,24}$/.test(user), "Invalid App Store account.");
      const sql = 'SELECT folder_id, updated FROM "history.appstore.listed" WHERE app=\'' +
        user + "\' ORDER BY ROWID DESC LIMIT 100";
      return json(await ask("events", "/sql", 128 * 1024, text(sql), "application/sql"));
    },
    page,
    file: (id, size) => ask("ipfs", "/ipfs/" + id, size),
    contract: (account) =>
      ask(
        "packages",
        "/schema?service=" + encodeURIComponent(account),
        4 * MiB,
      ),
    querySchema: (account) => ask(account, "/pql-schema", 2 * MiB),
  };
}

export const networkContracts = (network) => {
  const env =
    typeof process !== "undefined" &&
    !globalThis.location &&
    process.versions?.node
      ? process.env
      : undefined;
  const login =
    network &&
    env?.CLPSI_LOGIN_NETWORK === network &&
    /^https:\/\//.test(network)
      ? env.CLPSI_LOGIN_TOKEN
      : undefined;
  const { contract, querySchema, page, file } = reader(network, login);
  return {
    contract,
    querySchema,
    async plugin(account) {
      const folder = await page(account, "/site/client", "", "");
      const item = folder?.entries?.find(
        (entry) => entry.name === "client-plugin.wasm",
      );
      check(
        item?.kind === "file" &&
          /^baf[a-z2-7]{32,100}$/.test(item.handle) &&
          item.size > 0 &&
          item.size <= 8 * MiB,
        "Missing client plugin for @" + account,
      );
      const data = await file(item.handle, Number(item.size));
      check(
        data.length === Number(item.size) &&
          base32((await fileNode(data)).cid) === item.handle,
        "Client plugin content mismatch",
      );
      return data;
    },
  };
};

// UnixFS v1 2025 exactly as in Ipfs/core. A raw chunk is at most 1 MiB.
// At the verifier's 64 MiB limit a file has at most 64 of 1,024 links,
// so one parent level is sufficient. Sizes include each child's DAG blocks.
const alphabet = "abcdefghijklmnopqrstuvwxyz234567";
function base32(bytes) {
  let bits = 0,
    buf = 0,
    out = "b";
  for (const byte of bytes) {
    buf = (buf << 8) | byte;
    bits += 8;
    while (bits >= 5) {
      bits -= 5;
      out += alphabet[(buf >>> bits) & 31];
    }
  }
  if (bits) out += alphabet[(buf << (5 - bits)) & 31];
  return out;
}
function varint(n) {
  const out = [];
  while (n >= 128) {
    out.push(128 | (n & 127));
    n = Math.floor(n / 128);
  }
  out.push(n);
  return out;
}
function field(tag, data) {
  return [tag, ...varint(data.length), ...data];
}
function link(node, name) {
  return field(18, [
    10,
    36,
    ...node.cid,
    ...field(18, name),
    24,
    ...varint(node.tsize),
  ]);
}
async function node(data, children = undefined) {
  const hash = new Uint8Array(await crypto.subtle.digest("SHA-256", data));
  const cid = Uint8Array.of(1, children ? 112 : 85, 18, 32, ...hash);
  return {
    cid,
    tsize:
      data.length + (children || []).reduce((total, c) => total + c.tsize, 0),
  };
}
async function fileNode(data) {
  if (data.length <= MiB) return node(data);
  const chunks = [],
    bytes = [],
    meta = [8, 2, 24, ...varint(data.length)];
  for (let i = 0; i < data.length; i += MiB) {
    const chunk = await node(data.subarray(i, i + MiB));
    chunks.push(chunk);
    bytes.push(...link(chunk, []));
    meta.push(32, ...varint(chunk.tsize));
  }
  bytes.push(...field(10, meta));
  return node(Uint8Array.from(bytes), chunks);
}
function compare(a, b) {
  for (let i = 0; i < Math.min(a.length, b.length); i++)
    if (a[i] !== b[i]) return a[i] - b[i];
  return a.length - b.length;
}
async function folderNode(children) {
  const data = [];
  children.sort((a, b) => compare(a.name, b.name));
  for (const entry of children) data.push(...link(entry, entry.name));
  data.push(10, 2, 8, 1);
  check(data.length <= 262144, "The directory exceeds the Files size limit.");
  return node(Uint8Array.from(data), children);
}
function sizeOf(entry) {
  const n = entry.size;
  check(
    (typeof n === "number" || (typeof n === "string" && /^\d+$/.test(n))) &&
      Number.isSafeInteger(Number(n)) &&
      Number(n) >= 0,
    "Invalid Files entry size.",
  );
  return Number(n);
}
function linkName(entry) {
  const { name, kind, handle, encoding } = entry;
  check(
    kind === "file" ? isCid(handle) : kind === "folder" && directory(handle),
    "Invalid Files entry type or CID.",
  );
  check(
    typeof name === "string" &&
      name &&
      !/[\\/\x00-\x1f\x7f]/.test(name) &&
      name !== "." &&
      name !== ".." &&
      decode.decode(text(name)) === name,
    "Invalid Files entry name.",
  );
  const br = encoding === "br";
  check(
    (br && kind === "file") || (encoding === "" && !name.endsWith(".br")),
    "Invalid Files entry encoding.",
  );
  const stored = br ? name + ".br" : name;
  check(text(stored).length <= 255, "Overlong Files link name.");
  return stored;
}

// Returns stored files by their canonical UnixFS names. In particular, an
// encoded page is returned as page.br, with the exact compressed bytes.
export async function readStore(network, account, log = () => {}) {
  return readTree(network, account, log, false);
}

// Selective proof for the Developer view. Omitted siblings still participate
// in their parent UnixFS hash. Never use this path for a release verification.
function skippedLink(entry, size) {
  const raw = [];
  let bits = 0, value = 0;
  for (const c of entry.handle.slice(1)) {
    value = (value << 5) | alphabet.indexOf(c);
    bits += 5;
    if (bits >= 8) raw.push((value >>> (bits -= 8)) & 255);
  }
  const cid = new Uint8Array(raw);
  check(cid.length === 36 && base32(cid) === entry.handle, "Invalid sibling CID.");
  let tsize = size;
  if (entry.kind === "file" && size > MiB) {
    check(size <= 1024 * MiB, "Unexpected sibling size.");
    const meta = [8, 2, 24, ...varint(size)];
    for (let i = 0; i < size; i += MiB) {
      const chunk = Math.min(MiB, size - i);
      tsize += link({cid, tsize:chunk}, []).length;
      meta.push(32, ...varint(chunk));
    }
    tsize += field(10, meta).length;
  }
  return { cid, tsize };
}

function developerPath(path, folder) {
  if (folder && ["source", "schema", "server", "appstore", "interfaces"].includes(path)) return true;
  return /^(source|schema|interfaces)\//.test(path) ||
    /^server\/[^/]+\.schema\.json$/.test(path) ||
    ["psibase.json", "profile.json", "appstore/developer.json"].includes(path);
}

async function readTree(network, account, log, developer) {
  const target = String(account).trim();
  const direct = directory(target);
  const user = direct ? "" : target.replace(/^@/, "");
  check(
    direct || (user.length <= 24 && /^[a-z0-9]+(-[a-z0-9]+)*$/.test(user)),
    "Choose an App Store account or a folder CID.",
  );
  const { listed, page, file } = reader(network);
  const cid = direct ? target : await listed(user);
  log("Read  " + (user ? "@" + user + " · " : "") + cid);
  const files = new Map();
  let bytes = 0, sdkBytes = 0,
    total = 0,
    entries = 0;
  async function walk(id, path, depth) {
    check(depth <= 16, "Folder depth exceeds the Files limit.");
    const children = [],
      names = new Set(),
      pending = [];
    let count,
      after = "";
    do {
      const part = await page(
        user,
        "/site" + (path ? "/" + path.slice(0, -1) : ""),
        id,
        after,
      );
      if (!path && user && part?.id !== cid)
        throw Error(
          "The listed folder for @" +
            user +
            " differs from its deployed /site. This may be a listing-only package or a changed release. No app was verified.",
        );
      check(
        part?.id === id && Array.isArray(part.entries),
        "Unexpected folder CID at " + (path || "/") + ".",
      );
      count ??= part.count;
      check(
        Number.isInteger(count) &&
          count >= 0 &&
          count <= 8192 &&
          part.count === count &&
          typeof part.hasNextPage === "boolean" &&
          part.entries.length <= 200,
        "Invalid folder page.",
      );
      for (const entry of part.entries) {
        check(++entries <= 8192, "Too many Files entries.");
        const stored = linkName(entry),
          size = sizeOf(entry);
        check(!names.has(entry.name), "Duplicate folder entry.");
        names.add(entry.name);
        const dest = path + stored;
        if (developer && !developerPath(dest, entry.kind === "folder")) {
          children.push({ ...skippedLink(entry, size), name: text(stored) });
        } else if (entry.kind === "folder") {
          const sub = await walk(entry.handle, dest + "/", depth + 1);
          check(sub.tsize === size, "Unexpected folder size at " + dest);
          children.push({ ...sub, name: text(stored) });
        } else {
          if (dest.startsWith("site/sdk/")) sdkBytes += size;
          else bytes += size;
          check(sdkBytes <= 512 * MiB, "SDK assets exceed the 512 MiB package budget.");
          check(
            ++total <= maxFiles && bytes <= maxBytes,
            "Verification supports up to 4,096 files and 64 MiB.",
          );
          pending.push({ dest, stored, size, id: entry.handle });
        }
      }
      check(names.size <= count, "Folder contains extra links.");
      if (!part.hasNextPage) break;
      check(
        part.entries.length &&
          part.endCursor === part.entries.at(-1).name &&
          names.size < count,
        "Invalid folder pagination.",
      );
      after = part.endCursor;
    } while (true);
    check(names.size === count, "Folder is incomplete.");
    // Bound network concurrency and reject short or substituted files before
    // exposing the tree to the verifier. No executable code is loaded here.
    for (let i = 0; i < pending.length; i += 6) {
      await Promise.all(
        pending.slice(i, i + 6).map(async (entry) => {
          const data = await file(entry.id, entry.size);
          check(data.length === entry.size, "Wrong file size at " + entry.dest);
          const item = await fileNode(data);
          check(
            base32(item.cid) === entry.id,
            "File CID mismatch at " + entry.dest,
          );
          children.push({ ...item, name: text(entry.stored) });
          files.set(entry.dest, data);
          if (files.size % 25 === 0) log("Checked  " + files.size + " files");
        }),
      );
    }
    const result = await folderNode(children);
    check(base32(result.cid) === id, "Folder CID mismatch at " + (path || "/"));
    return result;
  }
  await walk(cid, "", 0);
  if (user) {
    const manifest = files.get("psibase.json");
    check(
      manifest,
      "This listing has no psibase.json app manifest. It cannot verify a deployed app.",
    );
    check(manifest.length <= 262144, "Oversized app manifest.");
    const declared = json(manifest)?.account;
    check(
      declared === undefined || declared === user,
      "The app manifest names a different account.",
    );
    check(
      (await listed(user)) === cid,
      "The App Store changed during this read. Retry verification.",
    );
  }
  log("Checked  " + files.size + " files · " + (bytes + sdkBytes) + " bytes · " + cid);
  return {
    files: new Map([...files].sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))),
    cid,
  };
}

// A historical CID must either be in the account's listing events or in
// its authenticated current developer document. Never follow arbitrary URLs.
export async function readDeveloper(network, account, revision, log = () => {}) {
  const user = String(account).replace(/^@/, "");
  check(/^[a-z0-9]+(-[a-z0-9]+)*$/.test(user) && user.length <= 24, "Invalid App Store account.");
  const r = reader(network);
  // History is optional. Handle its failure immediately, even if the
  // authenticated current release is still downloading.
  const [current, events] = await Promise.all([
    readTree(network, user, log, true),
    r.history(user).catch(() => null),
  ]);
  const latest = current.cid;
  const history = [], seen = new Set();
  function add(version, label, source) {
    if (!directory(version) || seen.has(version) || history.length >= 100) return;
    seen.add(version);
    history.push({ version, label, source });
  }
  add(latest, "Current release", "appstore");
  try {
    check(Array.isArray(events), "Invalid release history.");
    for (const row of events) {
      const stamp = Number(row.updated);
      if (Number.isSafeInteger(stamp) && stamp >= 0 && stamp < 1e11)
        add(row.folder_id, new Date(1000 * stamp).toISOString(), "appstore");
    }
  } catch {
    log("Network event history unavailable. Showing the published release information.");
  }
  const metadata = current.files.get("appstore/developer.json");
  if (metadata && metadata.length <= 262144) {
    try {
      const doc = json(metadata);
      if (doc?.format === 1 && Array.isArray(doc.releases))
        for (const item of doc.releases.slice(0,100)) {
          if (item && typeof item.label === "string")
            add(item.version, item.label.slice(0,100), "publisher");
        }
    } catch { log("Invalid optional developer information."); }
  }
  const chosen = revision || latest;
  check(seen.has(chosen), "This revision is not in the selected app's release history.");
  const view = chosen === latest ? current : await readTree(network, chosen, log, true);
  const manifest = view.files.get("psibase.json");
  if (manifest) {
    check(manifest.length <= 262144 && json(manifest).account === user,
      "The release belongs to a different account.");
  } else if (chosen !== latest) throw Error("The historical release has no account manifest.");
  return { ...view, latest, history };
}

// Same-origin public App Store data only. Never send model-supplied queries.
export async function catalogPages(network, signal) {
  const client = reader(network);
  const items = [],
    seen = new Set();
  let after = "";
  for (let i = 0; i < 16; i++) {
    signal?.throwIfAborted();
    const data = await client.query(
      "appstore",
      "{apps(first:48,after:" +
        JSON.stringify(after) +
        "){edges{node{account name line category version}} hasNextPage endCursor}}",
    );
    const page = data.apps;
    if (!Array.isArray(page?.edges))
      throw Error("App Store catalog unavailable.");
    for (const edge of page.edges) {
      const card = edge?.node;
      if (
        !/^[a-z][a-z0-9-]{0,23}$/.test(card?.account) ||
        seen.has(card.account)
      )
        continue;
      seen.add(card.account);
      items.push({
        account: card.account,
        name: String(card.name).slice(0, 96),
        line: String(card.line).slice(0, 200),
        category: String(card.category).slice(0, 48),
        version: String(card.version).slice(0, 90),
      });
    }
    if (!page.hasNextPage) return { items, more: false };
    if (!page.endCursor || after === page.endCursor)
      throw Error("Inconsistent App Store cursor.");
    after = page.endCursor;
  }
  return { items, more: true };
}
