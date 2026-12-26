// A shallow GitHub checkout. The UI keeps a browser Git repository separately.
// Never place credentials in a URL, a returned record or a diagnostic.
import { safePath } from "./files.mjs";

const MiB = 1024 * 1024;
const limits = { entries: 4096, files: 2048, each: 8 * MiB, total: 32 * MiB };
const encode = new TextEncoder();
const decode = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true });
const check = (ok, message) => {
  if (!ok) throw Error(message);
};
const oid = (sha) => {
  check(
    typeof sha === "string" && /^[0-9a-f]{40}$/.test(sha),
    "Invalid Git object ID.",
  );
  return sha;
};
const conflict =
  "The GitHub branch changed or rejected the update. Fetch it and review the differences.";
const invalid = "Incomplete or invalid GitHub response. Fetch again.";
const large =
  "Choose a smaller project (2048 files, 8 MiB each, 32 MiB in total).";
const keyFile = /\.(?:p12|pem|key|pfx)$/i;

function repoName(value) {
  check(
    typeof value === "string" &&
      /^[a-zA-Z0-9](?:[a-zA-Z0-9-]{0,37}[a-zA-Z0-9])?\/[a-zA-Z0-9_.-]{1,100}$/.test(
        value,
      ) &&
      !/\/\.{1,2}$/.test(value) &&
      !value.includes("github_pat_"),
    "Use a GitHub repository name in owner/repository format.",
  );
  return value;
}

function branchPath(value) {
  check(
    typeof value === "string" &&
      value.length <= 255 &&
      !value.startsWith("-") &&
      !value.includes("..") &&
      !value.includes("github_pat_") &&
      value
        .split("/")
        .every(
          (part) =>
            /^[A-Za-z0-9_-][A-Za-z0-9_.-]*$/.test(part) &&
            !/\.$|\.lock$/i.test(part),
        ),
    "Choose an existing branch with a simple Git branch name.",
  );
  return "heads/" + value;
}

async function responseJSON(response, limit, list = false) {
  const reader = response.body?.getReader();
  check(reader, invalid);
  const parts = [];
  let size = 0;
  try {
    while (true) {
      const { value, done } = await reader.read();
      if (done) break;
      if ((size += value.length) > limit) {
        await reader.cancel();
        throw Error();
      }
      parts.push(value);
    }
    const data = new Uint8Array(size);
    let offset = 0;
    for (const part of parts) {
      data.set(part, offset);
      offset += part.length;
    }
    const parsed = JSON.parse(decode.decode(data));
    if (parsed && typeof parsed === "object" && Array.isArray(parsed) === list)
      return parsed;
  } catch {}
  throw Error(invalid);
}

// Preserve temporary credentials only for the local standalone editor and
// command-line clients. An installed app must use its scoped Vault connection.
export function standaloneGitHub(page = globalThis.window) {
  return (
    !page ||
    (page.parent === page &&
      !page.document.querySelector(
        'meta[name="pside-host"][content="psibase"]',
      ) &&
      (page.location.protocol === "file:" ||
        ["localhost", "127.0.0.1", "[::1]"].includes(page.location.hostname)))
  );
}

function client({ repo, token = "", credential, signal }, writing) {
  const base = "https://api.github.com/repos/" + repoName(repo);
  check(
    credential
      ? !token &&
          typeof credential.request === "function" &&
          (!writing || credential.write === true)
      : typeof token === "string" &&
          (!token
            ? !writing
            : standaloneGitHub() &&
              /^github_pat_[A-Za-z0-9_]{1,256}$/.test(token)),
    "Use a fine-grained GitHub token for this repository.",
  );
  return async (
    path,
    method = "GET",
    body,
    max = MiB,
    pageSize = 0,
    allowMissing = false,
  ) => {
    const headers = {
      Accept: "application/vnd.github+json",
      "X-GitHub-Api-Version": "2026-03-10",
    };
    if (token) headers.Authorization = "Bearer " + token;
    if (body) headers["Content-Type"] = "application/json";
    signal?.throwIfAborted();
    const timer = AbortSignal.timeout(60000);
    let response;
    try {
      const request = {
        method,
        body: body && JSON.stringify(body),
        signal: signal ? AbortSignal.any([signal, timer]) : timer,
      };
      response = credential
        ? await credential.request({ repo, path, ...request })
        : await fetch(base + path, {
            ...request,
            headers,
            credentials: "omit",
            redirect: "error",
            cache: "no-store",
            referrerPolicy: "no-referrer",
          });
    } catch {
      if (method === "PATCH")
        throw Error(
          "The update could not be confirmed. Fetch the branch before retrying.",
        );
      signal?.throwIfAborted();
      throw Error(
        "Cannot reach GitHub. Check connectivity and repository access.",
      );
    }
    if (!response.ok) {
      await response.body?.cancel().catch(() => {});
      if (response.status === 404 && method === "GET" && allowMissing)
        return null;
      if (response.status === 404)
        throw Error(
          "Repository or branch unavailable. Check permissions and create an initial commit if needed.",
        );
      if ([409, 422].includes(response.status))
        throw Error(
          method === "GET"
            ? "Choose a repository with an existing commit and branch."
            : conflict,
        );
      if ([401, 403, 429].includes(response.status))
        throw Error(
          "GitHub denied the request. Check Contents permissions and API limits.",
        );
      throw Error("GitHub request failed (" + response.status + ").");
    }
    if (!pageSize) return responseJSON(response, max);
    const rows = await responseJSON(response, max, true);
    signal?.throwIfAborted();
    check(rows.length <= pageSize, invalid);
    // Never follow a URL supplied by the server. The next request is built
    // from the same repository and explicit page number. If CORS hides Link,
    // offer another page when this one is full.
    const link = response.headers.get("link");
    const more = link
      ? /(?:^|,)\s*<[^>]*>\s*;\s*rel="next"/i.test(link)
      : rows.length === pageSize;
    return { rows, more };
  };
}

// Shared by the full-history client. All endpoints use this same bounded,
// credential-scoped transport. Only explicit GET probes can treat 404 as absent.
export {
  client as githubClient,
  limits as githubLimits,
  browseName,
  oid as githubOid,
  readBlob,
  asBase64,
  preserved,
  validateFiles,
};

function pageNumber(page) {
  check(
    Number.isSafeInteger(page) && page > 0,
    "Choose a positive page number.",
  );
  return page;
}

function displayText(value, limit) {
  return String(value ?? "")
    .replace(/github_pat_[a-zA-Z0-9_]+/g, "[redacted]")
    .replace(
      /[\x00-\x08\x0b\x0c\x0e-\x1f\x7f-\x9f\u202a-\u202e\u2066-\u2069]/gu,
      "",
    )
    .slice(0, limit);
}

// Read-only browsing accepts GitHub names outside the smaller set supported
// by the sync client, including Unicode and names with punctuation.
function browseName(value) {
  check(
    typeof value === "string" &&
      value.length <= 1024 &&
      decode.decode(encode.encode(value)) === value &&
      !/[~^:?*\[\\\x00-\x20\x7f-\x9f\u202a-\u202e\u2066-\u2069]/u.test(value) &&
      !value.includes("..") &&
      !value.includes("@{") &&
      !value.includes("github_pat_") &&
      !value.endsWith(".") &&
      value
        .split("/")
        .every((p) => p && !p.startsWith(".") && !p.endsWith(".lock")),
    "Invalid GitHub branch name.",
  );
  return value;
}

function branchEntry(row) {
  const name = browseName(row?.name);
  check(typeof row.protected === "boolean", invalid);
  return { name, head: oid(row.commit?.sha), protected: row.protected };
}

export async function githubBranch(options) {
  const call = client(options, false);
  const name = browseName(options.branch);
  const row = branchEntry(await call("/branches/" + encodeURIComponent(name)));
  check(row.name === name, invalid);
  return row;
}

export async function githubBranches(options) {
  const { repo, progress, page = 1 } = options;
  const call = client(options, false);
  const path = "/branches?per_page=100&page=" + pageNumber(page);
  progress?.("Reading GitHub branches…");
  const defaultBranch = (await call("")).default_branch;
  browseName(defaultBranch);
  const { rows, more } = await call(path, "GET", undefined, MiB, 100);
  const names = new Set();
  const branches = rows.map((row) => {
    const branch = branchEntry(row);
    check(!names.has(branch.name), invalid);
    names.add(branch.name);
    return branch;
  });
  return { repo, defaultBranch, branches, more };
}

export async function githubHistory(options) {
  const { progress, page = 1 } = options;
  const call = client(options, false);
  const head = oid(options.head);
  const path = "/commits?sha=" + head + "&per_page=30&page=" + pageNumber(page);
  progress?.("Reading GitHub commits…");
  const { rows, more } = await call(path, "GET", undefined, 4 * MiB, 30);
  if (page === 1) check(rows[0]?.sha === head, invalid);
  const ids = new Set();
  const commits = rows.map((row) => {
    const sha = oid(row?.sha);
    const detail = row.commit;
    check(
      !ids.has(sha) &&
        typeof detail?.message === "string" &&
        Array.isArray(row.parents) &&
        row.parents.length <= limits.entries,
      invalid,
    );
    ids.add(sha);
    const date = detail.author?.date ?? detail.committer?.date ?? "";
    check(
      typeof date === "string" &&
        date.length <= 64 &&
        (!date || Number.isFinite(Date.parse(date))),
      invalid,
    );
    return {
      sha,
      message: displayText(detail.message, 4000),
      author: displayText(
        detail.author?.name ?? row.author?.login ?? detail.committer?.name,
        200,
      ),
      date,
      parents: row.parents.map((p) => oid(p?.sha)),
    };
  });
  return { commits, more };
}

async function readHead(call, branch) {
  const ref = branchPath(branch);
  const item = await call("/git/ref/" + ref);
  check(item.ref === "refs/" + ref && item.object?.type === "commit", invalid);
  return oid(item.object.sha);
}

// A hidden file is outside a PsiDE workspace. It stays in the base tree.
// Reject links, gitlinks and ambiguous paths even inside preserved folders.
function preserved(path) {
  check(
    typeof path === "string" &&
      path.length <= 512 &&
      decode.decode(encode.encode(path)) === path &&
      !/[\\:\x00-\x1f\x7f\u202a-\u202e\u2066-\u2069]/u.test(path),
    "Unsafe repository path.",
  );
  const parts = path.split("/");
  check(
    parts.length <= 12 &&
      parts.every(
        (x) =>
          x &&
          x.trim() === x &&
          !x.endsWith(".") &&
          !/^(?:\.git|__proto__)$/i.test(x),
      ),
    "Unsafe or too deeply nested repository path.",
  );
  return parts.some(
    (x) => x.startsWith(".") || x === "node_modules" || x === "target",
  );
}

function validateFiles(rows) {
  const names = new Map();
  const dirs = new Set();
  let size = 0,
    count = 0;
  for (const [path, item] of rows) {
    const parts = path.split("/");
    for (let n = 1; n <= parts.length; ++n) {
      const prefix = parts.slice(0, n).join("/");
      const key = prefix.normalize("NFC").toLowerCase();
      check(
        !names.has(key) || names.get(key) === prefix,
        "Repository paths differ only in case or Unicode normalization.",
      );
      names.set(key, prefix);
      if (n < parts.length) {
        check(
          !rows.has(prefix),
          "A file would replace a directory or vice versa.",
        );
        dirs.add(prefix);
      }
    }
    if (preserved(path)) continue;
    safePath(path);
    check(!keyFile.test(path), "Keep key material outside the project.");
    check(
      ++count <= limits.files &&
        item.size <= limits.each &&
        (size += item.size) <= limits.total,
      large,
    );
  }
  check(rows.size + dirs.size <= limits.entries, large);
  return dirs;
}

async function readTree(call, tree) {
  const result = await call(
    "/git/trees/" + oid(tree) + "?recursive=1",
    "GET",
    undefined,
    4 * MiB,
  );
  check(
    result.sha === tree &&
      result.truncated === false &&
      Array.isArray(result.tree),
    "GitHub returned an incomplete or truncated tree.",
  );
  check(result.tree.length <= limits.entries, large);
  const files = new Map(),
    folders = new Set();
  for (const entry of result.tree) {
    const { path, mode, type, sha, size } = entry || {};
    preserved(path);
    check(!files.has(path) && !folders.has(path), "Duplicate GitHub path.");
    oid(sha);
    if (type === "tree" && mode === "040000") {
      folders.add(path);
      continue;
    }
    check(
      type === "blob" && ["100644", "100755"].includes(mode),
      "Symlinks, submodules and special Git modes are unsupported.",
    );
    check(Number.isSafeInteger(size) && size >= 0, invalid);
    files.set(path, { mode, sha, size });
  }
  const expected = validateFiles(files);
  check(
    folders.size === expected.size &&
      [...expected].every((p) => folders.has(p)),
    invalid,
  );
  return files;
}

async function remote(call, branch, expected) {
  const head = await readHead(call, branch);
  if (expected) check(head === expected, conflict);
  return commitAt(call, branch, head);
}

async function commitAt(call, branch, head) {
  const item = await call("/git/commits/" + head);
  check(item.sha === head && Array.isArray(item.parents), invalid);
  const tree = oid(item.tree?.sha);
  const info = {
    head,
    tree,
    branch,
    parent: item.parents.length ? oid(item.parents[0]?.sha) : null,
    author: String(item.author?.name || "").slice(0, 200),
    message: String(item.message || "").slice(0, 4000),
  };
  return { info, rows: await readTree(call, tree) };
}

async function blobId(bytes) {
  const prefix = encode.encode("blob " + bytes.length + "\0");
  const data = new Uint8Array(prefix.length + bytes.length);
  data.set(prefix);
  data.set(bytes, prefix.length);
  const hash = new Uint8Array(await crypto.subtle.digest("SHA-1", data));
  return Array.from(hash, (b) => b.toString(16).padStart(2, "0")).join("");
}

async function readBlob(call, { sha, size }) {
  const row = await call(
    "/git/blobs/" + sha,
    "GET",
    undefined,
    size * 2 + 4096,
  );
  check(
    row.sha === sha &&
      row.encoding === "base64" &&
      row.size === size &&
      typeof row.content === "string",
    invalid,
  );
  let bytes;
  try {
    bytes = Uint8Array.from(atob(row.content.replace(/[\r\n]/g, "")), (c) =>
      c.charCodeAt(0),
    );
  } catch {
    throw Error(invalid);
  }
  check(
    bytes.length === size && (await blobId(bytes)) === sha,
    "GitHub blob failed its Git identity check.",
  );
  return bytes;
}

function asBase64(bytes) {
  let text = "";
  for (let i = 0; i < bytes.length; i += 8192)
    text += String.fromCharCode(...bytes.subarray(i, i + 8192));
  return btoa(text);
}

export async function fetchGitHub(options) {
  return checkout(options);
}

// The branch is a display label here. Resolve exactly the requested commit,
// even if the branch has moved or the selected commit has multiple parents.
export async function fetchGitHubRevision(options) {
  browseName(options.branch);
  return checkout(options, oid(options.head));
}

async function checkout(options, selected) {
  const { repo, progress } = options;
  const stop = new AbortController();
  const signal = options.signal
    ? AbortSignal.any([options.signal, stop.signal])
    : stop.signal;
  const call = client({ ...options, signal }, false);
  const branch = options.branch || (await call("")).default_branch;
  const { info, rows } = selected
    ? await commitAt(call, branch, selected)
    : await remote(call, branch);
  if (selected) {
    info.author = displayText(info.author, 200);
    info.message = displayText(info.message, 4000);
  }
  const pending = [...rows].filter(([path]) => !preserved(path));
  const files = new Map(pending.map(([path]) => [path, null]));
  const blobs = new Map();
  let completed = 0;
  // Bound parallel reads and share repeated blobs. No partial checkout escapes.
  await Promise.all(
    Array.from({ length: 4 }, async () => {
      while (pending.length) {
        const [path, item] = pending.shift();
        if (!blobs.has(item.sha)) blobs.set(item.sha, readBlob(call, item));
        const data = await blobs.get(item.sha);
        check(data.length === item.size, invalid);
        files.set(path, data.slice());
        signal.throwIfAborted();
        progress?.("Fetched " + ++completed + " of " + files.size + " files");
      }
    }),
  ).catch((error) => {
    stop.abort();
    throw error;
  });
  return { ...info, repo, files, preserved: rows.size - files.size };
}

// Check ancestry using immutable commit IDs when the branch advanced more
// than one commit. A changed branch name or a rewritten history cannot serve
// as proof that this snapshot descends from the last imported revision.
export async function isGitHubAhead(options) {
  const call = client(options, false);
  const old = oid(options.previous),
    head = oid(options.head);
  if (old === head) return false;
  const result = await call(
    "/compare/" + old + "..." + head + "?per_page=1",
    "GET",
    undefined,
    4 * MiB,
  );
  return (
    result.status === "ahead" &&
    result.merge_base_commit?.sha === old &&
    result.base_commit?.sha === old &&
    result.ahead_by > 0 &&
    result.behind_by === 0
  );
}

export async function pushGitHub(options) {
  const { repo, branch, head, message, removed = [], progress } = options;
  const call = client(options, true);
  oid(head);
  branchPath(branch);
  check(
    typeof message === "string" &&
      message.trim() &&
      message.length <= 4096 &&
      !message.includes("\0") &&
      (!options.token || !message.includes(options.token)) &&
      !/github_pat_[a-zA-Z0-9_]{12,}/.test(message),
    "Enter a nonempty commit message without secrets.",
  );
  check(
    options.files instanceof Map &&
      options.files.size > 0 &&
      options.files.size <= limits.files,
    large,
  );
  check(
    Array.isArray(removed) && new Set(removed).size === removed.length,
    "Invalid removal list.",
  );
  // Snapshot the review before the first await. The project may be edited in another tab.
  const files = new Map(),
    changes = [],
    blobs = new Map();
  let size = 0;
  for (const [path, data] of options.files) {
    safePath(path);
    check(!preserved(path) && !keyFile.test(path), "Unsafe file for GitHub.");
    check(
      data instanceof Uint8Array &&
        data.length <= limits.each &&
        (size += data.length) <= limits.total,
      large,
    );
    const copy = new Uint8Array(data);
    const text = new TextDecoder().decode(copy);
    check(
      (!options.token || !text.includes(options.token)) &&
        !/-----BEGIN [\w ]*PRIVATE KEY-----|github_pat_[a-zA-Z0-9_]{20,}|\bsk-[a-zA-Z0-9_-]{20,}/.test(
          text,
        ),
      "Remove possible credentials from the project before pushing.",
    );
    files.set(path, copy);
  }
  const deletions = removed.map((p) => safePath(p));
  const { info, rows } = await remote(call, branch, head);
  const known = new Set([...rows.values()].map((v) => v.sha));
  for (const path of deletions) {
    const prior = rows.get(path);
    check(
      prior && !files.has(path) && !preserved(path),
      "Only absent, tracked project paths can be removed.",
    );
    changes.push({ path, type: "blob", mode: prior.mode, sha: null });
    rows.delete(path);
  }
  for (const [path, bytes] of files) {
    const prior = rows.get(path);
    const sha = await blobId(bytes);
    if (prior?.sha === sha) continue;
    const mode = prior?.mode ?? "100644";
    if (!known.has(sha)) blobs.set(sha, bytes);
    rows.set(path, { mode, sha, size: bytes.length });
    changes.push({ path, type: "blob", mode, sha });
  }
  validateFiles(rows);
  if (!changes.length) return { ...info, repo, files, unchanged: true };
  let sent = 0;
  for (const [sha, bytes] of blobs) {
    progress?.("Uploading " + ++sent + " of " + blobs.size + " changed blobs");
    const result = await call("/git/blobs", "POST", {
      encoding: "base64",
      content: asBase64(bytes),
    });
    check(result.sha === sha, "GitHub returned a different blob ID.");
  }
  const created = await call(
    "/git/trees",
    "POST",
    { base_tree: info.tree, tree: changes },
    4 * MiB,
  );
  const tree = oid(created.sha);
  check(!created.truncated && tree !== info.tree, invalid);
  // Check the complete resulting tree before creating a commit or moving the ref.
  const actual = await readTree(call, tree);
  check(
    actual.size === rows.size &&
      [...rows].every(([path, expected]) => {
        const next = actual.get(path);
        return (
          next?.sha === expected.sha &&
          next.mode === expected.mode &&
          next.size === expected.size
        );
      }),
    "The candidate Git tree changed unrelated files. Branch left untouched.",
  );
  const commit = await call("/git/commits", "POST", {
    message,
    tree,
    parents: [head],
  });
  const next = oid(commit.sha);
  check(
    commit.tree?.sha === tree &&
      commit.parents?.length === 1 &&
      commit.parents[0].sha === head &&
      next !== head,
    invalid,
  );
  check((await readHead(call, branch)) === head, conflict);
  // A concurrent push after this read still fails the server's fast-forward check.
  const result = await call("/git/refs/" + branchPath(branch), "PATCH", {
    sha: next,
    force: false,
  });
  check(
    result.ref === "refs/heads/" + branch &&
      result.object?.type === "commit" &&
      result.object.sha === next,
    "Update unconfirmed. Fetch GitHub before retrying.",
  );
  return {
    repo,
    branch,
    files,
    head: next,
    parent: head,
    tree,
    message,
    author: String(commit.author?.name || "").slice(0, 200),
    unchanged: false,
  };
}
