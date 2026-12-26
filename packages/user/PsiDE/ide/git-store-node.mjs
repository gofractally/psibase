// Private, application-owned CLI repository directory, independent of a
// user's Git index/config. Objects use native Git's loose representation.
// A single atomic rename publishes all branch and tracking refs together.
import { constants } from "node:fs";
import { link, lstat, mkdir, open, rename, unlink } from "node:fs/promises";
import { join, resolve } from "node:path";
import { deflateSync, inflateSync } from "node:zlib";
import { gitObjectId, normalizeRepo } from "./git.mjs";
import { objectIndex, sameRepo, splitRepo, joinRepo } from "./git-store.mjs";

const limit = 256 * 1024 * 1024;
async function directory(path) {
  await mkdir(path, { recursive:true, mode:0o700 });
  if (!(await lstat(path)).isDirectory()) throw Error("Invalid Git store directory.");
}

async function bytes(path) {
  const handle = await open(path, constants.O_RDONLY | constants.O_NOFOLLOW | constants.O_NONBLOCK);
  try {
    const stat = await handle.stat();
    if (!stat.isFile() || stat.size > limit + 1024*1024)
      throw Error("Unsupported Git store file.");
    return await handle.readFile();
  } finally { await handle.close(); }
}

async function readObject(path, id) {
  const data = inflateSync(await bytes(path), {maxOutputLength:limit+64});
  const end = data.indexOf(0);
  const header = end > 0 && end < 64 && /^(blob|tree|commit) ([0-9]+)$/.exec(data.toString("utf8",0,end));
  const payload = data.subarray(end+1);
  if (!header || String(payload.length) !== header[2] || await gitObjectId(header[1],payload) !== id)
    throw Error("Corrupt Git object " + id);
  return { kind: header[1], bytes: new Uint8Array(payload) };
}

async function addObject(path, id, {kind,bytes}) {
  if (bytes.length > limit || await gitObjectId(kind,bytes) !== id)
    throw Error("Invalid Git object " + id);
  const data = deflateSync(Buffer.concat([Buffer.from(kind+" "+bytes.length+"\0"),bytes]));
  const tmp = path+"."+crypto.randomUUID();
  const fd = await open(tmp,"wx",0o600);
  try {
    await fd.writeFile(data);
    await fd.sync();
    try {
      await link(tmp,path);
    } catch (error) {
      // A prior interrupted save may already have left this immutable object.
      if (error.code !== "EEXIST") throw error;
      const prior = await readObject(path,id);
      if (prior.kind !== kind || Buffer.compare(prior.bytes,bytes))
        throw Error("Conflicting Git objects.");
    }
  } finally {
    await fd.close();
    await unlink(tmp);
  }
}

export async function openGitDirectory(path) {
  const root = resolve(path), objects = join(root,"objects");
  await directory(root);
  await directory(objects);
  const refs = join(root,"refs.json"), lock = refs+".lock";
  const objectFile = async id => {
    const shard = join(objects,id.slice(0,2));
    await directory(shard);
    return join(shard,id.slice(2));
  };
  async function index() {
    let data;
    try { data = await bytes(refs); }
    catch (error) { if (error.code === "ENOENT") return null; throw error; }
    const record = JSON.parse(data);
    for (const name of ["commits","branches","tracking","upstreams"])
      if (record[name]) record[name]=new Map(record[name]);
    record.anchors = new Set(record.anchors);
    return record;
  }
  return {
    async read() {
      const record = await index();
      if (!record) return null;
      const objects = new Map();
      for (const id of objectIndex(record))
        objects.set(id,await readObject(await objectFile(id),id));
      return joinRepo(record,objects);
    },
    async save(next, previous) {
      const repo = { ...normalizeRepo(next), writeID:crypto.randomUUID() };
      const handle = await open(lock,"wx",0o600);
      let published = false;
      try {
        const before = await index();
        if (!sameRepo(before,previous))
          throw Error("Git repository changed. Reopen before saving.");
        const additions = new Map();
        const record = splitRepo(repo,before,(id,object)=>additions.set(id,object));
        // History order is derived from the current branch on load.
        delete record.history;
        const json = JSON.stringify(record,(_,value)=>
          value instanceof Map || value instanceof Set ? [...value] : value);
        if (Buffer.byteLength(json)>limit) throw Error("Git index exceeds storage budget.");
        for (const [id,object] of additions)
          await addObject(await objectFile(id),id,object);
        await handle.writeFile(json);
        await handle.sync();
        await rename(lock,refs);
        published = true;
        return repo;
      } finally {
        await handle.close();
        if (!published) await unlink(lock);
      }
    },
  };
}
