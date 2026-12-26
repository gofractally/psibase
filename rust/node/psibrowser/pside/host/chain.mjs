import { supplier } from "./source-packages.mjs";
import { materialize } from "./package-cache.mjs";
import fs from "node:fs";
import path from "node:path";
import http from "node:http";
import { spawn } from "node:child_process";
import { randomBytes } from "node:crypto";
import { setTimeout as sleep } from "node:timers/promises";

import { readableProducer } from "./identity.mjs";
export function newProducer() {
  for (let n = 0; n < 100; n++) {
    const name = "lab" + Array.from(randomBytes(6), (v) => String.fromCharCode(97 + (v % 26))).join("");
    if (readableProducer(name)) return name;
  }
  throw Error("Could not generate a readable producer name");
}
const marker = "pside-dev-chain-v1";
// This reserved site and its child origins are routed by the WebKit
// data store's private proxy directly to the pinned loopback gateway.
export const localHost = "pside.test";
export function socketRequest(socket, host, uri, body) {
  return new Promise((resolve, reject) => {
    const req = http.request(
      {
        socketPath: socket,
        path: uri,
        method: body ? "POST" : "GET",
        agent: false,
        headers: { Host: host, "Content-Type": "application/json", Connection: "close" },
      },
      (res) => {
        const buf = [];
        res
          .on("data", (b) => buf.push(b))
          .on("error", reject)
          .on("end", () => resolve({ status: res.statusCode, text: Buffer.concat(buf).toString() }));
      },
    );
    req.setTimeout(12000, () => req.destroy(Error("Chain query timeout")));
    req.on("error", reject);
    req.end(body ? JSON.stringify(body) : undefined);
  });
}
function launch(prefix, args, opts) {
  const child = spawn(prefix, args, { ...opts, stdio: ["ignore", "pipe", "pipe"] });
  const closed = new Promise((resolve) => {
    child.once("error", (e) => resolve({ error: e.message }));
    child.once("close", (code, signal) => resolve({ code, signal }));
  });
  return { child, closed };
}
async function terminate(proc) {
  if (!proc) return;
  if (proc.child.exitCode === null && !proc.child.signalCode) proc.child.kill("SIGTERM");
  const timer = setTimeout(() => proc.child.kill("SIGKILL"), 18000);
  try {
    return await proc.closed;
  } finally {
    clearTimeout(timer);
  }
}
function developmentScope(root, socket) {
  const profile =
    "(version 1) (allow default) (deny network*) (allow network* (local unix-socket (literal " +
    JSON.stringify(socket) +
    ")) (remote unix-socket (literal " +
    JSON.stringify(socket) +
    "))) (deny file-write*) (allow file-write* (subpath " +
    JSON.stringify(root) +
    ') (literal "/dev/null"))';
  return ["-p", profile];
}
export async function startChain({
  prefix,
  dir,
  host = localHost,
  onLog = () => {},
  onSetup = () => {},
  signal,
} = {}) {
  if (host !== localHost) throw Error("Unexpected local development hostname");
  prefix = fs.realpathSync(prefix);
  const packages = path.join(prefix, "share/psibase/packages");
  const server = path.join(prefix, "bin/psinode-rs"),
    cli = path.join(prefix, "bin/psibase");
  for (const f of [server, cli, "/usr/bin/sandbox-exec", path.join(packages, "index.json")]) fs.accessSync(f);
  fs.mkdirSync(dir, { recursive: true, mode: 0o700 });
  const root = fs.realpathSync(dir);
  if (fs.statSync(root).uid !== process.getuid())
    throw Error("Development chain directory must belong to the current user");
  if (fs.statSync(root).mode & 0o077) {
    if (fs.readdirSync(root).length) throw Error("Please choose a private directory with mode 0700");
    fs.chmodSync(root, 0o700);
  }
  const stamp = path.join(root, "dev.json");
  if (!fs.existsSync(stamp)) {
    if (fs.readdirSync(root).length) throw Error("Refusing to use an existing unrelated directory");
    const producer = newProducer();
    fs.writeFileSync(stamp, JSON.stringify({ marker, host, producer }), { flag: "wx", mode: 0o600 });
  }
  const info = JSON.parse(fs.readFileSync(stamp));
  // The old value is read from disk only. No request ever uses it.
  const migrateHost = ["pside.lvh.me", "pside.localhost"].includes(info.host) && host === localHost;
  if (info.marker !== marker || (!migrateHost && info.host !== host) || !/^lab[a-z]{6}$/.test(info.producer))
    throw Error("Wrong development chain");
  let { producer } = info;
  const db = path.join(root, "db");
  const socket = path.join(root, "s");
  if (Buffer.byteLength(socket) > 102) throw Error("Use a shorter local chain path for macOS Unix sockets");
  const opts = {
    cwd: root,
    env: {
      HOME: root,
      TMPDIR: root,
      CLPSI_HOME: path.join(root, "clpsi"),
      XDG_CACHE_HOME: path.join(root, "cache"),
      PSIBASE_NATIVE_AOT_CACHE: path.join(root, "cache/aot"),
      PATH: "/usr/bin:/bin",
    },
  };
  const args = developmentScope(root, socket);
  const lock = path.join(root, "running");
  // A stale lock can only be reclaimed if neither its exact owner nor the
  // Unix endpoint is alive. Never attach to, or signal, any existing node.
  if (fs.existsSync(lock)) {
    const owner = Number(fs.readFileSync(lock, "utf8"));
    let active = true;
    if (Number.isSafeInteger(owner) && owner > 0) {
      try {
        process.kill(owner, 0);
      } catch (e) {
        if (e.code === "ESRCH") active = false;
      }
    }
    if (!active) {
      try {
        await socketRequest(socket, "x-admin." + host, "/native/admin/status");
        active = true;
      } catch (e) {
        if (!["ECONNREFUSED", "ENOENT"].includes(e.code)) active = true;
      }
    }
    if (active) throw Error("This local chain is already running");
    fs.unlinkSync(lock);
  }
  fs.writeFileSync(lock, String(process.pid), { flag: "wx", mode: 0o600 });
  let proc, boot, gateway, stopping;
  const errors = [];
  const stop = () =>
    (stopping ??= (async () => {
      await gateway?.close();
      await terminate(boot);
      const stopped = await terminate(proc);
      fs.rmSync(lock, { force: true });
      return stopped;
    })());
  function check() {
    if (signal?.aborted || stopping) throw Error("Stopped");
    if (proc && (proc.child.exitCode !== null || proc.child.signalCode))
      throw Error("Local node exited unexpectedly " + errors.join(" "));
  }
  try {
    signal?.throwIfAborted();
    const abort = () => void stop();
    signal?.addEventListener("abort", abort, { once: true });
    const readyFile = path.join(root, "ready");
    // Older interrupted first boots could use an opaque producer name.
    // Hold the directory lock before writing. Never rename a live producer.
    if (!fs.existsSync(readyFile) && !readableProducer(producer)) {
      producer = newProducer();
      const temp = stamp + "." + process.pid;
      fs.writeFileSync(temp, JSON.stringify({ marker, host, producer }), { mode: 0o600, flag: "wx" });
      fs.renameSync(temp, stamp);
      onLog("Selected a readable account for the local producer");
    }
    // If a first boot was interrupted, preserve its uncommitted database
    // separately. Never boot over a previously ready developer network.
    if (!fs.existsSync(readyFile) && fs.existsSync(db)) {
      fs.renameSync(db, path.join(root, "interrupted-" + Date.now()));
    }
    if (fs.existsSync(readyFile) && !fs.existsSync(path.join(db, "state")))
      throw Error("Previous chain database is missing");
    onSetup({ phase: fs.existsSync(readyFile) ? "resume" : "start", producer });
    const config =
      "p2p = off\nmount = $PSIBASE_DATADIR/packages\nhttp-timeout = 12\nhealth-span = 60\n[logger.stderr]\ntype = console\nfilter = Severity >= info\nformat = [{Severity}] {Message}\n";
    fs.mkdirSync(db, { recursive: true, mode: 0o700 });
    fs.writeFileSync(path.join(db, "config"), config, { mode: 0o600 });
    const spawnLocal = (cmd) => launch("/usr/bin/sandbox-exec", [...args, ...cmd], opts);
    proc = spawnLocal([server, db, "-l", socket, "-p", producer, "--host", host, "--insecure-test-mode"]);
    function progress(data) {
      const line = data.toString().trim();
      if (/chain.s boot:|Starting block production|Listening on/.test(line))
        onLog(
          line
            .split("\n")
            .filter((s) => /chain.s boot:|Starting block production|Listening on/.test(s))
            .join("\n"),
        );
      if (!/password|private key|secret/i.test(line)) {
        errors.push(line.slice(0, 300));
        if (errors.length > 4) errors.shift();
      }
    }
    proc.child.stdout.on("data", progress);
    proc.child.stderr.on("data", progress);
    const wait = async (fn, ms = 50000) => {
      let error;
      const end = Date.now() + ms;
      while (Date.now() < end) {
        check();
        try {
          const v = await fn();
          if (v) return v;
        } catch (e) {
          error = e;
        }
        await sleep(250);
      }
      throw Error("Timeout waiting for local chain. " + (error?.message || ""));
    };
    await wait(async () => {
      const r = await socketRequest(socket, "x-admin." + host, "/native/admin/status");
      if (r.status !== 200 || r.text.includes("startup")) return;
      return JSON.parse(r.text);
    });
    // psibase interprets URL.path() without percent-decoding. Use the
    // process-local socket name when the CLI path contains spaces etc.
    const base = "http://" + host + "/",
      proxy = /^[a-zA-Z0-9_./-]+$/.test(socket) ? "unix:" + socket : "unix:s";
    if (!fs.existsSync(readyFile)) {
      check();
      const names=["DevDefault","TestUsers","VerifyR1"];
      const pins=path.join(packages,"external-apps.lock.json");
      const lock=fs.existsSync(pins)?JSON.parse(fs.readFileSync(pins,"utf8")):undefined;
      const supply=supplier({prefix,dir:root,lock,signal:signal??new AbortController().signal,onLog});
      const selected=await materialize({packages,cache:path.join(root,"bundles"),names,lock,onLog,supply});
      check();
      onLog("Booting isolated local chain from verified packages");
      // Include local compression and the entire ordered boot sequence
      // in the existing watchdog budget, even on a busy development Mac.
      const bootTimeout = 420;
      boot = spawnLocal([
        cli,
        "boot",
        "--boot-timeout",
        String(bootTimeout),
        "-a",
        base,
        "--proxy",
        proxy,
        "-p",
        producer,
        "--package-source",
        selected,
        ...names,
      ]);
      let text = "";
      const log = (b) => {
        text = (text + b.toString()).slice(-2600);
      };
      boot.child.stdout.on("data", log);
      boot.child.stderr.on("data", log);
      const timer = setTimeout(() => boot?.child.kill("SIGTERM"), bootTimeout * 1000);
      const result = await boot.closed;
      clearTimeout(timer);
      boot = null;
      if (result.code !== 0) throw Error("Boot failed: " + (result.error || text));
    }
    onSetup({ phase: "check" });
    // A reopened producer can serve the last block from a previous session
    // before producing its first new block. That stale head expires any
    // transaction prepared against it, including the developer enrollment.
    let firstHead;
    const header = await wait(async () => {
      const r = await socketRequest(socket, "explorer." + host, "/graphql", {
        query: "query { blocks(last:1) { edges { node { header { blockNum producer } } } } }",
      });
      const header = JSON.parse(r.text)?.data?.blocks?.edges?.[0]?.node?.header;
      if (header?.producer !== producer || header.blockNum == null) return;
      firstHead ??= BigInt(header.blockNum);
      if (BigInt(header.blockNum) > firstHead) return header;
    });
    const chainId = await wait(async () => {
      const response = await socketRequest(socket, "transact." + host, "/common/chainid");
      const id = JSON.parse(response.text);
      if (response.status === 200 && typeof id === "string" && /^[a-f0-9]{64}$/i.test(id))
        return id.toLowerCase();
    });
    check();
    if (fs.existsSync(readyFile)) {
      const saved = fs.readFileSync(readyFile, "utf8").trim();
      if (saved !== marker && saved !== chainId) throw Error("Unexpected development chain ID");
    }
    fs.writeFileSync(readyFile, chainId, { mode: 0o600 });
    onLog("Local chain ready at block " + header.blockNum);
    const { openGateway } = await import("./gateway.mjs");
    check();
    gateway = await openGateway({ socket, host, root, opts });
    if (stopping) await gateway.close();
    check();
    // After validating the old chain ID and opening the new listener, switch
    // the marker atomically under the node lock. No chain data is reset.
    if (migrateHost) {
      const temp = stamp + "." + process.pid + ".new";
      fs.writeFileSync(temp, JSON.stringify({ ...info, producer, host }), { mode: 0o600, flag: "wx" });
      fs.renameSync(temp, stamp);
      onLog("Reopened the same chain at " + host);
    }
    const { port, cert, fingerprint, spki } = gateway;
    const meta = {
      host,
      chainId,
      data: root,
      prefix,
      base,
      proxy,
      socket,
      port,
      cert,
      fingerprint,
      spki,
      url: "https://home." + host + "/",
      producer,
      head: header.blockNum,
      pid: proc.child.pid,
    };
    return Object.defineProperty({ ...meta, stop }, "closed", { value: proc.closed });
  } catch (e) {
    await stop();
    throw e;
  }
}
