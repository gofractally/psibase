// Untrusted local bytes only. The build driver checks each entry's checksum and
// treats storage failures as misses. No project or SDK supplies a cache path.
const capacity = 256 * 1024 * 1024;
const maxEntries = 2048;
const validKey = (key) => typeof key === "string" && /^[a-f0-9]{64}$/.test(key);

function evict(rows, maxBytes) {
  let size = rows.reduce((n, row) => n + row.size, 0);
  if (size <= maxBytes && rows.length <= maxEntries) return [];
  rows.sort((a, b) => a.used - b.used);
  let count = 0;
  while (size > maxBytes || rows.length - count > maxEntries)
    size -= rows[count++].size;
  return rows.slice(0, count);
}

export async function openCompilerStore({ maxBytes = capacity } = {}) {
  if (!Number.isSafeInteger(maxBytes) || maxBytes < 1 || maxBytes > capacity)
    throw Error("Invalid compiler cache capacity");
  const store =
    typeof process !== "undefined" && process.versions?.node
      ? await diskStore(maxBytes)
      : await browserStore(maxBytes);
  return {
    async get(key) {
      if (!validKey(key)) throw Error("Invalid compiler cache key");
      return store.get(key);
    },
    async put(key, bytes) {
      if (!validKey(key)) throw Error("Invalid compiler cache key");
      if (!(bytes instanceof Uint8Array))
        throw Error("Expected compiler bytes");
      if (bytes.length > maxBytes) return;
      // Retain just this slice, never an entire Wasm heap. Snapshot before
      // any asynchronous I/O, including when given a Node Buffer.
      return store.put(key, new Uint8Array(bytes));
    },
    async clear() {
      return store.clear();
    },
  };
}

async function browserStore(maxBytes) {
  const db = await new Promise((resolve, reject) => {
    const req = indexedDB.open("pside-compiler-v1", 1);
    req.onupgradeneeded = () => {
      req.result.createObjectStore("bytes");
      const usage = req.result.createObjectStore("usage", {
        keyPath: "used",
        autoIncrement: true,
      });
      usage.createIndex("key", "key", { unique: true });
    };
    req.onerror = () => reject(req.error);
    req.onsuccess = () => resolve(req.result);
  });
  db.onversionchange = () => db.close();

  // One transaction covers the value, its eviction metadata, and any
  // removals. Workers and tabs can write concurrently without dangling rows.
  function transaction(run) {
    return new Promise((resolve, reject) => {
      const tx = db.transaction(["bytes", "usage"], "readwrite");
      let result;
      tx.onabort = () => reject(tx.error || Error("Cache transaction aborted"));
      tx.oncomplete = () => resolve(result);
      run(tx.objectStore("bytes"), tx.objectStore("usage"), (value) => {
        result = value;
      });
    });
  }
  // An auto-incrementing ID provides a single access order across workers.
  // Wall clocks can go backwards or tie repeatedly during a fast build.
  function touch(usage, key, size, next) {
    const old = usage.index("key").getKey(key);
    old.onsuccess = () => {
      if (old.result !== undefined) usage.delete(old.result);
      usage.add({ key, size });
      next?.();
    };
  }
  return {
    get(key) {
      return transaction((bytes, usage, done) => {
        const req = bytes.get(key);
        req.onsuccess = () => {
          const data = req.result;
          if (!(data instanceof Uint8Array) || data.length > maxBytes) return;
          touch(usage, key, data.length);
          done(data);
        };
      });
    },
    put(key, data) {
      return transaction((bytes, usage) => {
        bytes.put(data, key);
        touch(usage, key, data.length, () => {
          // Only read the small, bounded metadata store during eviction.
          const req = usage.getAll();
          req.onsuccess = () => {
            for (const row of evict(req.result, maxBytes)) {
              bytes.delete(row.key);
              usage.delete(row.used);
            }
          };
        });
      });
    },
    clear() {
      return transaction((bytes, usage) => {
        bytes.clear();
        usage.clear();
      });
    },
  };
}

async function diskStore(maxBytes) {
  const { constants, lstat, mkdir, open, readdir, rename, unlink } =
    await import("node:fs/promises");
  const { homedir } = await import("node:os");
  const { join, isAbsolute } = await import("node:path");
  const { randomUUID } = await import("node:crypto");
  const { env, platform } = process;
  const root =
    env.PSIDE_CACHE_DIR ??
    join(
      platform === "darwin"
        ? join(homedir(), "Library", "Caches")
        : platform === "win32"
          ? env.LOCALAPPDATA || join(homedir(), "AppData", "Local")
          : env.XDG_CACHE_HOME || join(homedir(), ".cache"),
      "PsiDE",
    );
  if (!isAbsolute(root))
    throw Error("Expected an absolute compiler cache directory");
  const dir = join(root, "compiler-v1");
  const owner = (stat) => !process.getuid || stat.uid === process.getuid();
  const safeDir = (stat) =>
    stat.isDirectory() &&
    owner(stat) &&
    (platform === "win32" || (stat.mode & 0o022) === 0);
  // In clpsi's permission sandbox the native host prepares the root and
  // grants access to compiler-v1 only.
  if (!process.permission) {
    await mkdir(root, { recursive: true, mode: 0o700 });
    if (!safeDir(await lstat(root))) throw Error("Unsafe compiler cache root");
  }
  await mkdir(dir, { mode: 0o700 }).catch((error) => {
    if (error.code !== "EEXIST") throw error;
  });
  const privateDir = (stat) =>
    safeDir(stat) && (platform === "win32" || !(stat.mode & 0o077));
  const initial = await lstat(dir);
  if (!privateDir(initial))
    throw Error("Expected a private compiler cache directory");

  async function check() {
    const current = await lstat(dir);
    if (
      !privateDir(current) ||
      current.dev !== initial.dev ||
      current.ino !== initial.ino
    )
      throw Error("Compiler cache directory changed");
  }
  function orMissing(error) {
    if (error.code !== "ENOENT") throw error;
  }
  // Date.now() can round a hit down to a time before a preceding write.
  function touch(file) {
    const now = (performance.timeOrigin + performance.now()) / 1000;
    return file.utimes(now, now);
  }
  // Index by immutable digest names. Directory scans collect only file
  // metadata, so concurrent CLI processes do not need a shared index lock.
  async function inventory() {
    const isTemp = (name) =>
      /^\.[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}\.tmp$/.test(name);
    const names = (await readdir(dir)).filter(
      (name) => validKey(name) || isTemp(name),
    );
    const rows = [];
    for (let i = 0; i < names.length; i += 32)
      await Promise.all(
        names.slice(i, i + 32).map(async (key) => {
          const file = join(dir, key);
          const stat = await lstat(file).catch(orMissing);
          if (!stat?.isFile()) return;
          if (isTemp(key)) {
            // Reclaim an interrupted write without racing other live builders.
            if (stat.mtimeMs < Date.now() - 86400000)
              await unlink(file).catch(orMissing);
            return;
          }
          rows.push({ file, size: stat.size, used: stat.mtimeMs });
        }),
      );
    return rows;
  }
  const remove = (row) => unlink(row.file).catch(orMissing);
  return {
    async get(key) {
      await check();
      if (!constants.O_NOFOLLOW) {
        const stat = await lstat(join(dir, key)).catch(orMissing);
        if (!stat?.isFile()) return;
      }
      const flags =
        constants.O_RDONLY | constants.O_NOFOLLOW | constants.O_NONBLOCK;
      const file = await open(join(dir, key), flags).catch(orMissing);
      if (!file) return;
      try {
        const stat = await file.stat();
        if (
          !stat.isFile() ||
          !owner(stat) ||
          stat.nlink !== 1 ||
          stat.size > maxBytes
        )
          return;
        const data = await file.readFile();
        await touch(file);
        return new Uint8Array(data.buffer, data.byteOffset, data.byteLength);
      } finally {
        await file.close();
      }
    },
    async put(key, data) {
      await check();
      const temp = join(dir, "." + randomUUID() + ".tmp");
      const file = await open(temp, "wx", 0o600);
      try {
        try {
          await file.writeFile(data);
          await touch(file);
        } finally {
          await file.close();
        }
        await rename(temp, join(dir, key));
      } catch (error) {
        await unlink(temp).catch(orMissing);
        throw error;
      }
      await Promise.all(evict(await inventory(), maxBytes).map(remove));
    },
    async clear() {
      await check();
      await Promise.all((await inventory()).map(remove));
    },
  };
}
