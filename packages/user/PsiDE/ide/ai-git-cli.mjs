// Node-only Git snapshot reader. Read regular SHA-1 objects and local heads,
// never a command, credential, filter, config, remote, hook, index or alternate.
import { constants } from "node:fs";
import {
  readdir,
  lstat,
  open,
  mkdir,
  writeFile,
  chmod,
} from "node:fs/promises";
import { join } from "node:path";
import { createHash } from "node:crypto";
import { inflateSync, deflateSync } from "node:zlib";
import {
  branchName,
  checkoutGit,
  commitRefs,
  entries,
  importGit,
  normalizeRepo,
} from "./git.mjs";
import { safePath } from "./files.mjs";

const MiB = 1024 * 1024;
const natural = (condition) => {
  if (!condition)
    throw Error("Invalid or unsupported Git object in local project.");
};
function charge(budget, size) {
  if (size < 0 || size > budget.left)
    throw Error("Local Git history exceeds the snapshot limit.");
  budget.left -= size;
}
async function stat(path) {
  try {
    return await lstat(path);
  } catch (e) {
    if (e.code !== "ENOENT") throw e;
  }
}
async function directory(path) {
  const info = await stat(path);
  if (!info) return false;
  if (!info.isDirectory())
    throw Error("Expected a regular local Git directory without links.");
  return true;
}
async function read(path, max) {
  const info = await stat(path);
  if (!info) return;
  natural(info.isFile() && info.size <= max);
  const handle = await open(
    path,
    constants.O_RDONLY | constants.O_NOFOLLOW | constants.O_NONBLOCK,
  );
  try {
    const size = (await handle.stat()).size;
    natural(size === info.size);
    const bytes = Buffer.alloc(size);
    let offset = 0;
    while (offset < size) {
      const { bytesRead } = await handle.read(bytes, offset, size - offset);
      natural(bytesRead > 0);
      offset += bytesRead;
    }
    return bytes;
  } finally {
    await handle.close();
  }
}
const sha = (b) => createHash("sha1").update(b).digest();
const id = (value) => {
  natural(/^[a-f0-9]{40}$/.test(value));
  return value;
};

async function localRefs(git) {
  const refs = new Map();
  const put = (name, oid) => {
    refs.set(branchName(name), id(oid));
    natural(refs.size <= 256);
  };
  const packed = await read(join(git, "packed-refs"), 4 * MiB);
  for (const line of packed?.toString().split("\n") || []) {
    const m = /^([0-9a-f]{40}) refs\/heads\/(.+)$/.exec(line);
    if (m) put(m[2], m[1]);
  }
  async function loose(folder, prefix = "", depth = 0) {
    natural(depth <= 16);
    if (!(await directory(folder))) return;
    for (const entry of await readdir(folder, { withFileTypes: true })) {
      if (entry.name.startsWith(".") || entry.name.endsWith(".lock")) continue;
      const path = join(folder, entry.name);
      if (entry.isDirectory())
        await loose(path, prefix + entry.name + "/", depth + 1);
      else put(prefix + entry.name, (await read(path, 256))?.toString().trim());
    }
  }
  if (await directory(join(git, "refs")))
    await loose(join(git, "refs", "heads"));
  const head = (await read(join(git, "HEAD"), 1024))?.toString().trim();
  if (!head) throw Error("Missing local Git HEAD.");
  if (head.startsWith("ref: refs/heads/")) {
    const branch = branchName(head.slice(16));
    if (!refs.size) return null;
    natural(refs.has(branch));
    return { branch, refs };
  }
  const branch = "detached-" + id(head).slice(0, 12);
  natural(!refs.has(branch));
  put(branch, head);
  return { branch, refs };
}

// Expand one Git pack delta. Bound every input, output and copy range.
function applyDelta(base, patch, budget) {
  let offset = 0;
  const byte = () => {
    natural(offset < patch.length);
    return patch[offset++];
  };
  function length() {
    let result = 0;
    for (let shift = 0; shift <= 28; shift += 7) {
      const next = byte();
      result += (next & 127) * 2 ** shift;
      if (!(next & 128)) return result;
    }
    throw Error("Invalid Git delta length.");
  }
  natural(length() === base.length);
  const size = length();
  charge(budget, size);
  const out = Buffer.alloc(size);
  let at = 0;
  while (offset < patch.length) {
    const flag = byte();
    if (flag & 128) {
      let start = 0,
        count = 0;
      for (let i = 0; i < 4; i++)
        if (flag & (1 << i)) start += byte() * 256 ** i;
      for (let i = 0; i < 3; i++)
        if (flag & (16 << i)) count += byte() * 256 ** i;
      count ||= 65536;
      natural(start + count <= base.length && at + count <= size);
      out.set(base.subarray(start, start + count), at);
      at += count;
    } else {
      natural(flag > 0 && offset + flag <= patch.length && at + flag <= size);
      out.set(patch.subarray(offset, offset + flag), at);
      at += flag;
      offset += flag;
    }
  }
  natural(at === size);
  return out;
}

// Pack index v2 maps SHA-1 IDs to byte offsets. Only inflate objects needed
// by local branches. Delta bases are internal and never become model inputs.
async function packs(objects) {
  const locations = new Map(),
    dir = join(objects, "pack"),
    disk = { left: 128 * MiB };
  if (!(await directory(dir))) return locations;
  for (const file of await readdir(dir)) {
    if (!/^pack-[0-9a-f]{40}\.idx$/.test(file)) continue;
    const index = await read(join(dir, file), 4 * MiB);
    natural(
      index?.length >= 1072 &&
        index.readUInt32BE(0) === 0xff744f63 &&
        index.readUInt32BE(4) === 2,
    );
    const n = index.readUInt32BE(1028),
      start = 1032;
    natural(
      n <= 30000 &&
        locations.size + n <= 30000 &&
        index.length === start + 28 * n + 40,
    );
    const data = await read(join(dir, file.slice(0, -4) + ".pack"), disk.left);
    natural(
      data?.length >= 32 &&
        data.toString("ascii", 0, 4) === "PACK" &&
        [2, 3].includes(data.readUInt32BE(4)) &&
        data.readUInt32BE(8) === n,
    );
    charge(disk, data.length);
    const keys = new Map();
    for (let i = 0; i < n; i++) {
      const oid = index.toString("hex", start + 20 * i, start + 20 * (i + 1));
      const offset = index.readUInt32BE(start + 24 * n + 4 * i);
      natural(offset >= 12 && offset < data.length - 20 && !keys.has(offset));
      keys.set(offset, oid);
      locations.set(oid, { data, offset, keys });
    }
  }
  return locations;
}

async function objectsAt(git) {
  const root = join(git, "objects"),
    memo = new Map(),
    budget = { left: 128 * MiB };
  natural(await directory(root));
  const table = await packs(root);
  async function get(oid, depth = 0) {
    if (memo.has(oid)) return memo.get(oid);
    natural(depth <= 64 && memo.size < 30000);
    const pack = table.get(oid);
    let kind, bytes;
    if (!pack) {
      const dir = join(root, oid.slice(0, 2));
      natural(await directory(dir));
      const input = await read(join(dir, oid.slice(2)), 128 * MiB);
      natural(!!input);
      const raw = inflateSync(input, { maxOutputLength: budget.left + 64 });
      const end = raw.indexOf(0);
      natural(end > 0 && end <= 64);
      bytes = raw.subarray(end + 1);
      charge(budget, bytes.length);
      kind = raw.toString("ascii", 0, end).split(" ")[0];
      natural(raw.toString("ascii", 0, end) === kind + " " + bytes.length);
    } else {
      const { data, offset, keys } = pack;
      let at = offset;
      const byte = () => {
        natural(at < data.length - 20);
        return data[at++];
      };
      let flag = byte(),
        size = flag & 15;
      const type = (flag >> 4) & 7;
      for (let shift = 4; flag & 128; shift += 7) {
        natural(shift <= 25);
        flag = byte();
        size += (flag & 127) * 2 ** shift;
      }
      let base;
      if (type === 6) {
        let part = byte(),
          distance = part & 127;
        while (part & 128) {
          part = byte();
          distance = (distance + 1) * 128 + (part & 127);
          natural(distance <= offset);
        }
        natural(distance > 0 && keys.has(offset - distance));
        base = await get(keys.get(offset - distance), depth + 1);
      } else if (type === 7) {
        base = await get(id(data.toString("hex", at, at + 20)), depth + 1);
        at += 20;
      }
      charge(budget, size);
      bytes = inflateSync(data.subarray(at), {
        maxOutputLength: Math.max(1, size),
      });
      natural(bytes.length === size);
      if (base) {
        kind = base.kind;
        bytes = applyDelta(base.bytes, bytes, budget);
      } else kind = [null, "commit", "tree", "blob"][type];
    }
    natural(["commit", "tree", "blob"].includes(kind));
    const record = { kind, bytes };
    memo.set(oid, record);
    return record;
  }
  return get;
}

export async function loadLocalGit(dir) {
  const git = join(dir, ".git");
  if (!(await directory(git))) return null;
  // Git's shallow file names actual commits. Validate the original commit
  // bytes and tree as usual. Only traversal stops at a declared boundary.
  const shallow = new Set();
  const text = (await read(join(git, "shallow"), 2 * MiB))?.toString() ?? "";
  if (text) for (const line of text.replace(/\n$/, "").split("\n")) {
    if (!/^[0-9a-f]{40}$/.test(line) || shallow.size >= 30000)
      throw Error("Invalid local Git shallow boundary.");
    shallow.add(line);
  }
  const names = await localRefs(git);
  if (!names) return null;
  const { branch, refs } = names,
    get = await objectsAt(git);
  const objects = new Map(),
    commits = new Map(),
    pending = new Set(refs.values());
  for (const oid of pending) {
    const object = await get(oid);
    objects.set(oid, object);
    const { kind, bytes } = object;
    if (kind === "commit") {
      const fields = commitRefs(bytes);
      const message = bytes.toString("utf8", bytes.indexOf("\n\n") + 2).trim();
      commits.set(oid, {
        oid,
        ...fields,
        message,
        author: fields.authorLine.split(" <")[0],
        epoch: Number(fields.authorLine.split(" ").at(-2)),
      });
      pending.add(fields.tree);
      if (!shallow.has(oid)) for (const id of fields.parents) pending.add(id);
    } else if (kind === "tree") {
      for (const row of entries(bytes)) pending.add(row.oid);
    }
    natural(pending.size <= 30000);
  }
  const boundary = new Set([...shallow].filter(oid => commits.has(oid)));
  const repo = await importGit(null, {
    branch,
    head: refs.get(branch),
    objects,
    commits,
  }, boundary);
  return normalizeRepo({ ...repo, branches: refs });
}

// Write only a new, local repository. No inherited remotes or Git config.
// Put hidden Git-only paths in the index as skip-worktree without restoring
// dotfiles or loading anything from the original working directory.
export async function saveLocalGit(dir, repo) {
  const git = join(dir, ".git");
  await mkdir(git, { mode: 0o700 });
  async function put(path, bytes) {
    const parts = path.split("/"),
      name = parts.pop();
    const folder = join(git, ...parts);
    await mkdir(folder, { recursive: true, mode: 0o700 });
    await writeFile(join(folder, name), bytes, { flag: "wx", mode: 0o600 });
  }
  for (const [oid, { kind, bytes }] of repo.objects) {
    id(oid);
    const wire = Buffer.concat([
      Buffer.from(kind + " " + bytes.length + "\0"),
      bytes,
    ]);
    await put(
      "objects/" + oid.slice(0, 2) + "/" + oid.slice(2),
      deflateSync(wire),
    );
  }
  for (const [name, oid] of repo.branches)
    await put("refs/heads/" + branchName(name), id(oid) + "\n");
  if (repo.shallow?.size)
    await put("shallow", [...repo.shallow].map(id).join("\n") + "\n");
  await put("HEAD", "ref: refs/heads/" + branchName(repo.branch) + "\n");
  const { files, modes } = await checkoutGit(repo);
  const header = Buffer.alloc(12);
  header.write("DIRC");
  header.writeUInt32BE(3, 4);
  header.writeUInt32BE(files.size, 8);
  const entries = [header];
  for (const [path, bytes] of [...files].sort(([a], [b]) =>
    Buffer.compare(Buffer.from(a), Buffer.from(b)),
  )) {
    const name = Buffer.from(path);
    let skip = false;
    try {
      safePath(path);
    } catch {
      skip = true;
    }
    const start = skip ? 64 : 62;
    const entry = Buffer.alloc(Math.ceil((start + name.length + 1) / 8) * 8);
    entry.writeUInt32BE(parseInt(modes.get(path), 8), 24);
    sha(
      Buffer.concat([Buffer.from("blob " + bytes.length + "\0"), bytes]),
    ).copy(entry, 40);
    entry.writeUInt16BE(Math.min(name.length, 4095) | (skip ? 0x4000 : 0), 60);
    if (skip) entry.writeUInt16BE(0x4000, 62);
    name.copy(entry, start);
    entries.push(entry);
    if (
      !skip &&
      modes.get(path) === "100755" &&
      (await stat(join(dir, path)))?.isFile()
    )
      await chmod(join(dir, path), 0o700);
  }
  const data = Buffer.concat(entries);
  await put("index", Buffer.concat([data, sha(data)]));
}
