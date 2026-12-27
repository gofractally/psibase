import { readSource } from "./source.mjs";
import { createWriteStream } from "node:fs";
import { readFile, writeFile } from "node:fs/promises";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { serve } from "../lib/PsiDE/host.mjs";
import { startChain, socketRequest } from "./chain.mjs";
import { importJournals, installedApps } from "./installed.mjs";
import { installStarters } from "./starters.mjs";
import { installPlatform } from "./deploy.mjs";
import { register } from "./register.mjs";
import { devIdentity } from "./identity.mjs";
import { randomBytes } from "node:crypto";

process.umask(0o077);
const prefix = fileURLToPath(new URL("../", import.meta.url)),
  dir = resolve(process.argv[2]);
const logFile = join(dir, "Developer.log");
const log = createWriteStream(logFile, { flags: "a", mode: 0o600 });
function onLog(message) {
  const value = String(message)
    .replace(/(bearer|password|authorization|#workspace=).*/gi, "[private]")
    .slice(-2000);
  log.write(new Date().toISOString() + " " + value + "\n");
  if (state.ready || state.failure) return;
  if (value.includes("Booting isolated local chain")) state.phase = "install";
  const steps = [...value.matchAll(/boot:\s+(\d+) of the (\d+) transactions/g)];
  const step = steps.at(-1);
  if (step) {
    state.done = Number(step[1]);
    state.total = Number(step[2]);
    state.phase = state.done === state.total ? "check" : "install";
  }
  if (value.startsWith("Local chain ready at block")) {
    state.phase = "account";
    state.done = state.total;
    state.head = Number(value.split(" ").at(-1));
  }
}
const send = (msg) => process.stdout.write(JSON.stringify(msg) + "\n");
const state = {
  ready: false,
  phase: "start",
  done: 0,
  total: 0,
  startedAt: Date.now(),
  job: null,
  apps: [],
};
console.log = (...v) => onLog(v.join(" "));
let server,
  chain,
  closing = false,
  task = null;
const abort = new AbortController();
async function shutdown() {
  if (closing) return;
  closing = true;
  server?.close();
  abort.abort();
  try {
    await chain?.stop();
    await started.catch(() => {});
    await task?.catch(() => {});
  } catch {}
  log.end(() => process.exit(0));
}
process.stdin.on("data", shutdown).on("end", shutdown).resume();
for (const sig of ["SIGTERM", "SIGHUP", "SIGINT"]) process.once(sig, shutdown);
process.stdout.on("error", shutdown);
const config = { prefix, dir, signal: abort.signal, onLog };
let developer;
async function enroll(app) {
  return register({
    chain,
    prefix,
    account: "deskdev",
    app,
    publicKey: developer.publicKey,
    privateKey: developer.privateKey,
    onLog,
  });
}
async function boot() {
  chain = await startChain({
    ...config,
    // Keep the pre-merge local chain intact. Its native table assignments
    // cannot be reused. Workspace and hosted trust records stay in place.
    dir: join(dir, "Network-v33"),
    onSetup: (change) => Object.assign(state, change),
  });
  await importJournals(chain);
  const location = join(chain.data, "developer-" + chain.chainId + ".key");
  try {
    await writeFile(location, randomBytes(64), { flag: "wx", mode: 0o600 });
  } catch (e) {
    if (e.code !== "EEXIST") throw e;
  }
  developer = devIdentity(chain.chainId, "deskdev", await readFile(location));
  await enroll();
  await installStarters({
    ...config, chain, enroll,
    update: (app) => Object.assign(state, {phase: "starter", starter: app}),
  }).catch((e) => {
    state.starterError = "Could not install @" + (state.starter || "the starter app") +
      ". Reopen PsiDE to retry. See Developer.log for details.";
    onLog(state.starterError + " " + e.message.slice(0, 250));
  });
  await installPlatform({
    chain, enroll, signal:abort.signal, onLog,
    update: (app) => Object.assign(state, {phase: "starter", starter:app}),
  }).catch((e) => {
    state.starterError = "Could not install the packaged development apps. See Developer.log for details.";
    onLog(state.starterError + " " + e.message.slice(0, 250));
  });
  state.apps = await installedApps(chain, onLog);
  if (closing) return;
  send({
    event: "chain",
    port: chain.port,
    cert: chain.cert,
    root: Buffer.from(developer.root).toString("hex"),
    chainId: chain.chainId,
  });
  Object.assign(state, {
    ready: true,
    phase: "ready",
    chainId: chain.chainId,
    head: chain.head,
    producer: chain.producer,
  });
  onLog("Local chain ready · " + chain.chainId);
  const head = async () => {
    if (closing) return;
    try {
      const res = await socketRequest(chain.socket, "explorer." + chain.host, "/graphql", {
        query: "{blocks(last:1){edges{node{header{blockNum}}}}}",
      });
      state.head = JSON.parse(res.text).data.blocks.edges[0].node.header.blockNum;
    } catch {}
    if (!closing && state.ready) setTimeout(head, 3000).unref();
  };
  void head();
  chain.closed.then(() => {
    state.ready = false;
    if (!closing) {
      state.failure = "The local node stopped. Quit and reopen PsiDE.";
      onLog(state.failure);
    }
  });
}
const started = boot().catch((e) => {
  if (!closing) {
    onLog("Could not start local chain. " + e.message);
    state.ready = false;
    state.failure =
      "The chain could not start. " + e.message.slice(-240) + " Quit and reopen PsiDE to retry.";
  }
});
async function nativeRequest(req, reply) {
  try {
    const chunks = [];
    let size = 0;
    for await (const buf of req) {
      if ((size += buf.length) > 48 * 1024 * 1024) throw Error("The input exceeds 48 MiB.");
      chunks.push(buf);
    }
    const data = JSON.parse(Buffer.concat(chunks).toString());
    if (data.action === "status") return reply(200, state);
    if (data.action === "githubHelp") {
      const { openGitHubHelp } = await import("./github-help.mjs");
      return reply(200, await openGitHubHelp(data));
    }
    if (data.action === "clone") {
      const { clone } = await import("./actions.mjs");
      return reply(200, await clone(config, data));
    }
    const { run } = await import("./actions.mjs");
    if (data.action !== "run" || !state.ready || task)
      throw Error("Wait for the local chain and the previous build to finish.");

    const job = (state.job = { active: true, steps: ["Preparing a separate build…"], ok: false });
    const update = (msg) => {
      onLog(msg);
      job.steps = [...job.steps.slice(-70), String(msg).slice(-500)];
    };
    task = run({ ...config, chain, update }, data)
      .then(async (result) => {
        await enroll(result.account);
        state.apps = await installedApps(chain, onLog);
        const installed = state.apps.find((app) => app.account === result.account);
        if (!installed) throw Error("The local site does not match the deployment record in Files.");
        job.result = result;
        job.ok = true;
        update("Installed on this Mac · @" + result.account);
      })
      .catch((e) => {
        job.error = e.message;
        update("Stopped · " + e.message);
      })
      .finally(() => {
        task = null;
        job.active = false;
      });
    reply(200, { ok: true });
  } catch (e) {
    reply(400, { error: e.message });
  }
}
try {
  server = await serve({ port: 0, workspace: join(dir, "Workspace"), nativeRequest,
    readSource: (url,res) => readSource(state.ready ? chain : null,url,res) });
  send({ event: "editor", address: server.workspaceURL });
} catch (e) {
  send({ event: "failed", message: e.message });
  onLog(e.message);
}
