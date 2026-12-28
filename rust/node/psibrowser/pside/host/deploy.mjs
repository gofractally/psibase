// Development only. The network is a private dev directory managed by
// chain.mjs. No default node, web destination, stored key or remote proxy.
import fs from "node:fs/promises";
import path from "node:path";
import { isDeepStrictEqual } from "node:util";
import http from "node:http";
import { spawn } from "node:child_process";
import { setTimeout as sleep } from "node:timers/promises";
import { createHash, randomUUID } from "node:crypto";
import { fileURLToPath, pathToFileURL } from "node:url";
const read = async (file) => JSON.parse(await fs.readFile(file, "utf8"));
const expect = (value, msg) => {
  if (!value) throw Error(msg);
};
const hash = (bytes) => createHash("sha256").update(bytes).digest("hex");
const fileJson = (files, name) => JSON.parse(Buffer.from(files.get(name)).toString());
const wire = (data) => Buffer.from(JSON.stringify(data) + "\n");
// The account spelling is also a filesystem component and a Home origin.
export const isPrimary = (name) =>
  typeof name === "string" &&
  name.length <= 24 &&
  /^[a-z][a-z0-9]*(-[a-z0-9]+)*$/.test(name) &&
  !name.startsWith("x-");
export function appName(name) {
  expect(isPrimary(name), "Invalid local app account");
  return name;
}
const optional = async (file) =>
  read(file).catch((e) => {
    if (e.code !== "ENOENT") throw e;
    return null;
  });
async function context({ chain, prefix }) {
  const { localHost } = await import("./chain.mjs");
  const root = await fs.realpath(chain.data);
  const { host, socket, producer } = chain,
    chainId = String(chain.chainId).toLowerCase(),
    marker = await read(path.join(root, "dev.json"));
  const id = await fs.lstat(root),
    endpoint = await fs.lstat(socket);
  expect(
    id.uid === process.getuid() &&
      !(id.mode & 0o077) &&
      endpoint.isSocket() &&
      endpoint.uid === id.uid &&
      socket === path.join(root, "s") &&
      marker.marker === "pside-dev-chain-v1" &&
      marker.host === host &&
      marker.producer === producer &&
      /^lab[a-z]{6}$/.test(producer) &&
      host === localHost &&
      /^[0-9a-f]{64}$/.test(chainId) &&
      [marker.marker, chainId].includes(
        (await fs.readFile(path.join(root, "ready"), "utf8")).trim().toLowerCase(),
      ),
    "Only a running private PsiDE development node is supported",
  );
  const accountHost = (n) => n + "." + host;
  function request(service, uri, { body, cookie, raw = false } = {}) {
    return new Promise((resolve, reject) => {
      const headers = { Host: accountHost(service), "x-psibase-local": "1", Accept: "application/json" };
      if (body) headers["Content-Type"] = "application/graphql";
      if (cookie) headers.Cookie = "__Host-SESSION=" + cookie;
      const q = http.request(
        { socketPath: socket, method: body ? "POST" : "GET", path: uri, headers, agent: false },
        (res) => {
          const chunks = [];
          res
            .on("data", (b) => chunks.push(b))
            .on("error", reject)
            .on("end", () => {
              try {
                const data = Buffer.concat(chunks);
                expect(res.statusCode === 200, service + " " + uri + " returned HTTP " + res.statusCode);
                if (raw) return resolve(data);
                const json = JSON.parse(data);
                if (body)
                  expect(
                    !json.errors && json.data,
                    service + " query failed " + JSON.stringify(json.errors || []).slice(0, 180),
                  );
                resolve(body ? json.data : json);
              } catch (e) {
                reject(e);
              }
            });
        },
      );
      q.on("error", reject);
      q.setTimeout(18000, () => q.destroy(Error("Development chain timeout")));
      q.end(body);
    });
  }
  const gql = (service, body, cookie) => request(service, "/graphql", { body, cookie });
  const verify = async () => {
    expect((await request("home", "/common/chainid")).toLowerCase() === chainId, "Wrong chain ID");
    const h = await gql("explorer", "{blocks(last:1){edges{node{header{producer}}}}}");
    expect(h.blocks.edges[0].node.header.producer === producer, "Unexpected block producer");
  };
  await verify();
  const players = await gql(
    "accounts",
    '{alice:getAccount(accountName:"alice"){authService} bob:getAccount(accountName:"bob"){authService}}',
  );
  expect(
    players.alice?.authService === "auth-any" && players.bob?.authService === "auth-any",
    "Only the disposable TestUsers network is supported",
  );
  const cmd = path.join(await fs.realpath(prefix), "bin/psibase");
  const env = { HOME: root, TMPDIR: root, PATH: "/usr/bin:/bin" };
  const policy =
    "(version 1) (allow default) (deny network*) (allow network* (remote unix-socket (literal " +
    JSON.stringify(socket) +
    "))) (deny file-write*) (allow file-write* (subpath " +
    JSON.stringify(root) +
    ') (literal "/dev/null"))';
  async function cli(args, input) {
    await verify();
    return new Promise((resolve, reject) => {
      let out = "",
        err = "";
      const child = spawn(
        "/usr/bin/sandbox-exec",
        [
          "-p",
          policy,
          cmd,
          ...args,
          "--api",
          "http://" + host + "/",
          "--proxy",
          chain.proxy === "unix:s" ? "unix:s" : "unix:" + socket,
        ],
        { cwd: root, env, timeout: 240000 },
      );
      child.stdin.on("error", () => {});
      child.on("error", reject);
      child.stdout.on("data", (b) => (out += b));
      child.stderr.on("data", (b) => (err = (err + b).slice(-1800)));
      child.on("close", (code) =>
        code === 0
          ? resolve(out)
          : reject(
              Error("Development " + args[0] + " failed: " + (args[0] === "login" ? "no session" : err)),
            ),
      );
      child.stdin.end(input);
    });
  }
  const provision = async (who, value) => {
    appName(who.split("+")[0]);
    expect(/^[a-z0-9-]+(?:\+[1-9]\d{0,2})?$/.test(who), "Invalid resource recipient");
    const {getBillingConfig, billingToken} = await gql("vserver", "{getBillingConfig{enabled} billingToken{id}}");
    if (getBillingConfig === null || getBillingConfig?.enabled === false) return;
    expect(getBillingConfig?.enabled && Number.isInteger(billingToken?.id), "Missing development billing token");
    const key = path.join(root, "local-resources-" + who + ".json");
    const funded = await optional(key);
    if (funded) {
      expect(funded.chainId === chainId && funded.token === billingToken.id, "Wrong development chain");
      return;
    }
    await cli(
      ["push", "-"],
      wire([
        {
          sender: producer,
          service: "tokens",
          method: "transfer",
          data: {
            token_id: billingToken.id,
            from: { trustee: producer, beneficiary: producer, kind: 0, tag: "0" },
            to: { trustee: "vserver", beneficiary: who, kind: 31, tag: "0" },
            amount: { value },
            memo: "Local test storage",
            data: "",
            flags: 0,
            terms: 0,
          },
        },
      ]),
    );
    await fs.writeFile(key, wire({ chainId, token: billingToken.id, value }), { mode: 0o600, flag: "wx" });
  };
  return { root, gql, cli, request, verify, provision };
}

export { context as devContext };

const kit = (prefix, name) => import(pathToFileURL(path.join(prefix, "lib/PsiDE", name + ".mjs")).href);

// Called after verifyRelease has checked every byte of the locked build.
// These two SDK recipes reflect the service and query crates with a separate
// compiler helper. Neither an arbitrary sidecar nor a user-defined code map
// may select another account or add flags.
export function reflectedServices(files, source, account, code) {
  if (!["git", "appstore"].includes(source.selfHost?.app)) return null;
  expect(source.selfHost.format === 1 && fileJson(files, "source/pside.lock").profile === "pside-self" &&
    (source.selfHost.app !== "appstore" || account === "appstore") &&
    isDeepStrictEqual(code, {"server/service.wasm": "", "server/query.wasm": "+1"}),
    "Invalid self-hosted service recipe");
  const expected = new Set(["server/service.wasm", "server/query.wasm",
                            "server/service.schema.json", "server/query.schema.json"]);
  for (const file of files.keys())
    expect(!file.startsWith("server/") || expected.has(file), "Unexpected self-hosted file " + file);
  const roles = new Map();
  for (const [file, suffix] of Object.entries(code)) {
    const service = account + suffix;
    const schema = fileJson(files, file.replace(/\.wasm$/, ".schema.json"));
    expect(files.get(file)?.length && schema.service === service && !Object.hasOwn(schema, "flags") &&
      isDeepStrictEqual(schema, fileJson(files, "schema/" + service + ".json")) &&
      Array.isArray(schema.types?.types) && (suffix ? schema.actions?.serveSys : schema.actions),
      "Invalid reflected schema for @" + service);
    roles.set(file, {schema});
  }
  return roles;
}

// Use the checked schema in each linked module. A server file alone must
// never authorize a change to an unrelated account. Sibling primary accounts
// need a matching service component and, like +N accounts, must be new or
// owned by a previous installation of this very app.
export function moduleStem(account, sub) {
  const base = /^(service|query|validate|index[0-9]+|nodelocal)$/.test(account) ? "app-" + account : account;
  return base + (sub === 0 ? "" : sub === 1 ? "-query" : sub === 255 ? "-validate" : "-index" + (sub - 1));
}

async function plan(files, prefix, platform, list) {
  const { deployedCodeHash, installationActions } = await kit(prefix, "deploy");
  const { extractSchemas } = await kit(prefix, "schema");
  const { accountName } = await kit(prefix, "interface-compat");
  const { listing } = await kit(prefix, "publish");
  const manifest = fileJson(files, "psibase.json");
  const source = platform === "ai" ? {} : fileJson(files, "source/pside.json");
  const account = appName(manifest.account);
  expect(files.get("site/index.html")?.length, "The release needs site/index.html");
  const original = manifest.code ?? {};
  expect(typeof original === "object" && !Array.isArray(original), "Invalid code map");
  const reflected = reflectedServices(files, source, account, original);
  // Preserve verified snapshots for the App Store's Developer tab.
  const site = platform || source.selfHost ? new Map(files) : new Map(
    [...files].filter(
      ([p]) => /^(site|appstore|client|cli)\//.test(p) || ["profile.json", "terms-of-service.md"].includes(p),
    ),
  );
  const meta = site.has("profile.json") ? fileJson(site, "profile.json") : {};
  const title = String(source.name || "").trim();
  const name = title && Buffer.byteLength(title) <= 40 && !/[\x00-\x1f\x7f]/.test(title) ? title : account;
  const defaults = { name, category: "developer", summary: "Local development build for @" + account + "." };
  if (!meta?.name || !meta?.category || !meta?.summary) {
    expect(meta && typeof meta === "object" && !Array.isArray(meta), "Invalid app profile");
    site.set("profile.json", wire({ ...defaults, ...meta }));
  }
  // SDK listing() validates only site metadata. Server code is authorized
  // separately and installed atomically with this site below.
  const web = { ...manifest };
  delete web.code;
  site.set("psibase.json", wire(web));
  const card = list ? listing(reflected
    ? new Map([...site].filter(([name]) => !name.startsWith("server/")))
    : site, account) : {title:name};
  const parts = (source.components || []).filter(
    (p) =>
      ["service", "query", "verify"].includes(p.role) &&
      (p.role !== "service" || !source.implementation || p.language === source.implementation),
  );
  const modules = [];
  const code = {};
  for (const [file, wasm] of files) {
    if (!file.startsWith("server/") || !file.endsWith(".wasm")) continue;
    let info;
    if (reflected) {
      expect(reflected.has(file), "Unexpected self-hosted module " + file);
      info = reflected.get(file);
    } else {
      const embedded = extractSchemas(wasm).get("service.schema.json");
      expect(embedded, "No embedded service schema in " + file);
      info = JSON.parse(Buffer.from(embedded).toString("utf8"));
    }
    const schema = info.schema ?? info;
    const service = accountName(schema.service);
    const [base, suffix] = service.split("+");
    appName(base);
    const sub = Number(suffix || 0);
    const extra = base !== account;
    const part = parts.find((p) => p.account === service);
    expect(!extra || (part && !sub), "Cannot install unrelated service @" + service);
    expect(!modules.some((m) => m.service === service), "Duplicate service @" + service);
    const verifier = part?.role === "verify";
    expect(reflected || file === "server/" + service + ".wasm", "Invalid module name for @" + service);
    // The test network may install a newly owned, explicitly declared
    // verifier. Never take arbitrary flags or an action sender from source.
    expect(
      verifier
        ? service !== account &&
            schema.actions?.verifySys &&
            !info.server &&
            isDeepStrictEqual(info.flags, ["isVerify"])
        : isDeepStrictEqual(info.flags ?? [], []),
      "Unsupported service flags on @" + service,
    );
    const sidecar = "schema/" + service.replace(/\+1$/, "-rpc") + ".json";
    if (!reflected && files.has(sidecar))
      expect(isDeepStrictEqual(fileJson(files, sidecar), info), "Mismatched service schema for @" + service);
    const role = part?.role || (sub && schema.actions?.serveSys ? "query" : "service");
    if (role === "query") expect(schema.actions?.serveSys, "Missing serveSys on @" + service);
    const stem = reflected
      ? file.slice("server/".length, -".wasm".length)
      : extra ? "module-" + service : moduleStem(account, sub);
    const target = "server/" + stem + ".wasm";
    if (!extra) code[target] = sub ? "+" + sub : "";
    if (Object.hasOwn(original, file))
      expect(!extra && original[file] === code[target], "Incorrect code mapping for @" + service);
    site.set(target, wasm);
    if (!reflected) site.set("server/" + stem + ".schema.json", wire(schema));
    modules.push({
      service,
      role,
      file,
      sub,
      extra,
      target,
      schema,
      server: info.server,
      digest: deployedCodeHash(wasm),
    });
  }
  expect(
    modules.length <= 64 && Object.keys(original).every((f) => modules.some((m) => m.file === f)),
    "Invalid service code map or too many modules",
  );
  for (const part of parts)
    expect(
      modules.some((m) => m.service === part.account),
      "Missing declared service @" + part.account,
    );
  modules.sort(
    (a, b) =>
      Number(a.extra) - Number(b.extra) ||
      a.sub - b.sub ||
      (a.service < b.service ? -1 : a.service > b.service ? 1 : 0),
  );
  const primary = modules.find((m) => m.service === account);
  const queries = modules.filter((m) => m.role === "query" && !m.extra);
  const server =
    primary?.server ||
    (queries.length === 1 ? queries[0].service : null) ||
    (primary?.schema.actions?.serveSys ? account : null);
  expect(
    server ? modules.some((m) => m.service === server && m.schema.actions?.serveSys) : !queries.length,
    "The HTTP server must identify a service with serveSys in this release",
  );
  if (reflected) site.set("psibase.json", files.get("psibase.json"));
  else if (Object.keys(code).length) site.set("psibase.json", wire({ ...web, code }));
  else if (manifest.code === undefined) site.set("psibase.json", files.get("psibase.json"));
  return { account, site, modules, server, card, installationActions };
}

export function installation({ account, modules, server, card, installationActions }, folder, cid, create, list) {
  const actions = [];
  const add = (service, method, data, sender = account) => actions.push({ sender, service, method, data });
  for (const { service: name, sub } of modules) {
    if (!create.includes(name)) continue;
    if (sub) add("accounts", "preapproveAcc", { name });
    add("auth-delg", "newAccount", { name, owner: account, mode: "requireNew" });
  }
  if (server) add("http", "registerServer", { server });
  const code = [];
  for (const { service, sub, target: name, extra, digest: codeHash } of modules) {
    const as = extra ? service : account;
    add("setcode", "authCode", { service, codeHash, vmType: 0, vmVersion: 0 }, as);
    if (!extra) code.push({ sub, name });
    else {
      // Files.deploy resolves subaccounts relative to its sender. A separately
      // named companion uses the same staged CID under its own Files account.
      add("ipfs", "setPath", { path: folder, id: cid }, as);
      add("ipfs", "deploy", { folder, code: [{ sub: 0, name }], site: false }, as);
    }
  }
  if (code.length) add("ipfs", "deploy", { folder, code, site: false });
  for (const { service, schema, role } of modules) {
    // The same atomic transaction must first have created this exact
    // account with requireNew, delegated to the current app.
    if (role === "verify" && create.includes(service))
      add("setcode", "setFlags", { service, flags: 2 }, "setcode");
    add("packages", "setSchema", { schema }, service);
  }
  actions.push(...installationActions(account, folder, cid, []));
  if (list) add("appstore", "list", { folder: "/site", name: card.title, line: card.summary, category: card.category });
  return actions;
}

// Require the SDK's verified archive, exact release tree and matching toolchain.
// A cached receipt cannot authorize different code, files or an app name.
async function verifyRelease({ prefix, zip, release, report }) {
  const { readTree } = await kit(prefix, "host");
  const { fingerprint } = await kit(prefix, "files");
  const { nativeSdk } = await import("./native-sdk.mjs");
  const { recordedProfile } = await kit(prefix, "build-profiles");
  const { unpack } = await kit(prefix, "archive");
  const files = await readTree(release);
  const bundle = await fingerprint(files);
  const source = new Map(
    [...files].filter(([p]) => p.startsWith("source/")).map(([p, b]) => [p.slice(7), b]),
  );
  const pin = fileJson(source, "pside.lock");
  const account = appName(fileJson(files, "psibase.json").account);
  let proof;
  const starters = path.join(prefix, "starters");
  if (zip === path.join(starters, account + ".zip")) {
    // Only the package's own immutable ZIP can use its bundled build receipt.
    // A project-supplied statement can never select an alternative compiler.
    proof = await read(path.join(starters, account + ".json"));
    expect(proof.source === await fingerprint(source), "The starter source differs from its receipt");
  } else {
    recordedProfile(source, files, "release");
    const { installed, legacy } = await nativeSdk(source, prefix);
    const sdk = JSON.parse(installed);
    expect(
      ["sdk", "profile", "format", "algorithm"].every((k) => pin[k] === sdk[k]),
      "The bundled SDK differs from the release",
    );
    proof = typeof report === "string" ? await read(report) : report;
    expect((legacy ? proof?.buildProfile === undefined : proof?.buildProfile?.name === "release") &&
           proof?.source === await fingerprint(source),
           "Expected a verified release for this source");
  }
  const outputs = new Set([...files.keys()].filter((p) => !p.startsWith("source/")));
  expect(
    proof?.ok &&
      proof.status === "verified" &&
      proof.account === account &&
      proof.locked &&
      proof.sdk === pin.sdk &&
      proof.bundle === bundle &&
      proof.files.length === outputs.size &&
      proof.files.every(
        (f) => outputs.delete(f.path) && f.status === "match" && f.actual === hash(files.get(f.path)),
      ),
    "The verification does not match the development build",
  );
  expect(
    (await fingerprint(await unpack(new Uint8Array(await fs.readFile(zip))))) === bundle,
    "The ZIP is not this development build",
  );
  return { files, bundle };
}

export async function deploy({ chain, release, prefix, onLog = () => {}, zip, report, approval, list = false }) {
  expect(typeof list === "boolean", "Choose whether to list this app.");
  const local = await context({ chain, prefix });
  const checked = await verifyRelease({ prefix, release, zip, report });
  // Only an explicitly approved editor deployment may replace a network app.
  // Keep native platform enrollment on its own signed, pinned path.
  if (fileJson(checked.files, "source/pside.json").format === "network-v1") {
    const { installNetwork } = await import("./network.mjs");
    return installNetwork({ prefix, chain, api: local, ...checked, approval, onLog });
  }
  return installRelease(local, chain, prefix, checked, onLog, undefined, list);
}

// Called only by the native host at boot. No caller-provided account, bundle,
// filesystem location, or receipt. The two fingerprints belong to the signed
// desktop package and cover every file used by the installer. No ZIP limits or
// checks on editor builds are changed to accommodate the large SDK snapshot.
export async function installPlatform({ chain, enroll, signal, update, onLog = () => {} }) {
  const prefix = fileURLToPath(new URL("../", import.meta.url));
  try {
    await fs.access(path.join(prefix, "platform"));
  } catch (error) {
    if (error.code === "ENOENT") return;
    throw error;
  }
  const { platformPins } = await import("./platform-pins.mjs");
  const { readTree } = await kit(prefix, "host");
  const { fingerprint } = await kit(prefix, "files");
  const local = await context({ chain, prefix });
  for (const account of ["ai", "pside"]) {
    signal.throwIfAborted();
    const done = path.join(local.root, "platform-" + account + ".json");
    if (await optional(done)) continue;
    const pin = platformPins[account];
    expect(/^[a-f0-9]{64}$/.test(pin), "Missing platform fingerprint for @" + account);
    // Never adopt, replace, or enroll an existing app. Only resume an
    // unfinished installation of the same pinned package on the same chain.
    const prior = await optional(path.join(local.root, "deployment-" + account + ".json"));
    if (prior && (prior.platform !== true || prior.chainId !== chain.chainId ||
                  prior.bundle !== pin || prior.account !== account)) continue;
    if (!prior && (await local.gql("accounts", '{getAccount(accountName:"' + account + '"){authService}}')).getAccount) continue;
    update(account);
    const release = path.join(prefix, "platform", account);
    const stat = await fs.lstat(release);
    expect(stat.isDirectory() && await fs.realpath(release) === release,
           "Invalid platform directory for @" + account);
    const files = await readTree(release);
    const manifest = fileJson(files, "psibase.json");
    expect(manifest.account === account && !manifest.code &&
           ![...files.keys()].some(f => f.startsWith("server/")) &&
           files.get("client/client-plugin.wasm")?.length && await fingerprint(files) === pin,
           "Changed platform package for @" + account);
    signal.throwIfAborted();
    const installed = await installRelease(local, chain, prefix, { files, bundle: pin }, onLog, account);
    expect(installed.site === pin && installed.account === account, "Platform release changed during installation");
    await enroll(account);
    await fs.writeFile(done, wire({ chainId:chain.chainId, account, bundle:pin, cid:installed.cid }),
                       { flag:"wx", mode:0o600 });
  }
}

// The uploader prints a local plan, followed by a commit or a no-op receipt.
// Keep the plan, receipt and independent node lookup as separate checks.
// A packaged first install can finish writing before the CLI output is
// complete. Confirm it once with the exact same immutable input and path.
// The second command must report a no-op, never another write.
export async function confirmUpload({account, folder, stage, count, bytes, platform, upload, lookup, onLog}) {
  const native = platform === account && ["ai", "pside"].includes(account);
  const start = stage + ": " + count + " files, " + bytes + " bytes, folder id ";
  const dest = account + folder;
  const unchanged = dest + " is this folder already: nothing to do";
  const valid = /^bafybei[a-h][a-z2-7]{50}[aeimquy4]$/;
  const mismatch = "The staged release differs from the local folder";
  const missing = "The upload receipt differs from the local folder";
  const first = (await upload()).trimEnd().split(/\r?\n/);
  const plans = first.filter(line => line.startsWith(start));
  // Reject contradictory local plans even if a later attempt would agree.
  expect(plans.length <= 1 && !first.some(line =>
    /: \d+ files, \d+ bytes, folder id /.test(line) && !line.startsWith(start)), missing);
  const cid = plans[0]?.slice(start.length);
  if (cid !== undefined) expect(valid.test(cid), missing);
  const uploaded = id => "Uploaded. " + dest + " is now folder " + id;
  const complete = cid && first[0] === start + cid && [unchanged, uploaded(cid)].includes(first.at(-1));
  expect(complete || native, missing);
  let staged = await lookup();
  for (let n = 0; native && !staged && n < 16; ++n) {
    if (!n) onLog("Waiting for the private node to confirm @" + account);
    await sleep(250);
    staged = await lookup();
  }
  expect(valid.test(staged) && (!cid || staged === cid), mismatch);
  // Never use the remote CID as proof of the local plan. Reject every
  // conflicting receipt, even a valid-looking one in the middle of stdout.
  const agrees = line =>
    (!line.startsWith("Uploaded. ") || line === uploaded(staged)) &&
    (!line.includes(" is this folder already:") || line === unchanged) &&
    [...line.matchAll(/bafybei[a-z2-7]{52}/g)].every(([id]) => id === staged);
  if (native) expect(first.every(agrees), mismatch);
  if (!complete) {
    onLog("Confirming the staged Files receipt for @" + account);
    const retry = (await upload()).trimEnd().split(/\r?\n/);
    expect(retry[0] === start + staged && retry.at(-1) === unchanged &&
      retry.every(line => !line.startsWith("Uploaded. ") && agrees(line)), missing);
    expect(await lookup() === staged, mismatch);
  }
  return staged;
}

async function installRelease(local, chain, prefix, { files, bundle }, onLog, platform, list = Boolean(platform)) {
  const { root, gql, cli, request, provision } = local;
  const { createTree } = await kit(prefix, "host");
  const { fingerprint, byteCount } = await kit(prefix, "files");
  const { accountName } = await kit(prefix, "interface-compat");
  const { checkReleaseDependencies } = await kit(prefix, "interface-project");
  const releasePlan = await plan(files, prefix, platform, list);
  const { site, modules, account, card, server } = releasePlan;
  const chainId = chain.chainId.toLowerCase();
  const resolve = async (who, file) =>
    (
      await gql(
        "ipfs",
        '{resolve(account:"' + who + '",folder:"",path:' + JSON.stringify(file) + "){kind handle}}",
      )
    ).resolve?.handle || null;
  const contracts = {
    contract: (name) =>
      request("packages", "/schema?service=" + encodeURIComponent(accountName(name)), { raw: true }),
    querySchema: (name) => request(appName(name), "/pql-schema", { raw: true }),
    async plugin(name) {
      const cid = await resolve(appName(name), "/site/client/client-plugin.wasm");
      expect(/^baf[a-z2-7]{32,100}$/.test(cid), "Missing client plugin for @" + name);
      return request("ipfs", "/ipfs/" + cid, { raw: true });
    },
  };
  const dependencies = await checkReleaseDependencies(files, null, null, contracts);
  const siteId = await fingerprint(site);
  if (platform || fileJson(files, "source/pside.json").selfHost)
    expect(siteId === bundle, "Platform release differs from its pinned contents");
  const folder = "/local-" + siteId.slice(0, 24);
  const stateFile = path.join(root, "deployment-" + account + ".json");
  const saved = await optional(stateFile);
  expect(
    !saved || (saved.chainId === chainId && saved.account === account),
    "Release record is for another account or chain",
  );
  const save = async (value) => {
    const temp = stateFile + "." + randomUUID();
    await fs.writeFile(temp, wire(value), { mode: 0o600, flag: "wx" });
    await fs.rename(temp, stateFile);
  };
  const names = [account, ...modules.map((m) => m.service).filter((n) => n !== account)];
  const group = async (service, field) => {
    const result = await gql(service, "{" + names.map((n, i) => "n" + i + ":" + field(n)).join(" ") + "}");
    return new Map(names.map((n, i) => [n, result["n" + i]]));
  };
  const code = async () => {
    const rows = await group("setcode", (n) => 'code(account:"' + n + '"){codeHash}');
    return Object.fromEntries([...rows].map(([n, row]) => [n, row?.codeHash?.toLowerCase() || null]));
  };
  const listed = async () =>
    (await gql("appstore", '{app(account:"' + account + '"){card{version}}}')).app?.card?.version || null;
  const published = async () =>
    (await gql("ipfs", '{siteShown(account:"' + account + '")}')).siteShown;
  const current = await resolve(account, "/site"),
    catalog = await listed(),
    actual = await code();
  expect(await published() === current, "The published site differs from the staged site. Check Files before deploying.");
  const accounts = await group("accounts", (n) => 'getAccount(accountName:"' + n + '"){authService}');
  const owner = async (name) =>
    expect(
      (await gql("auth-delg", '{owner(account:"' + name + '"){owner}}')).owner?.owner === account,
      "Unexpected service owner for @" + name,
    );
  const previous = current && [saved, saved?.previous].find((r) => r?.cid === current);
  const services = modules.map((m) => m.service);
  const desired = modules.map((m) => m.digest);
  const roles = modules.map((m) => m.role);
  // Older records stored code in base, +1, +2... order. A UI-only app has
  // neither linked services nor code. Always check the base account too.
  const installed = previous
    ? (previous.services ?? previous.code.map((_, i) => (i ? account + "+" + i : account)))
    : [];
  const active = accounts.get(account);
  expect(
    (!active && (!saved || saved.creating === true)) || (saved && active?.authService === "auth-any"),
    "Refusing to take over @" + account + ". Choose an unused account.",
  );
  expect(
    (catalog === null || current === catalog) && (current ? previous && active : !saved?.cid || saved.previous === null),
    "Existing site does not match the local installation record",
  );
  expect(
    installed.every((n) => services.includes(n)) && (!previous?.server || server),
    "Cannot remove a deployed service or HTTP route. Use a fresh app account.",
  );
  const create = [];
  for (const name of names) {
    const i = installed.indexOf(name);
    expect(actual[name] === (i < 0 ? null : previous.code[i]), "Unexpected installed code at @" + name);
    if (name === account) continue;
    if (i < 0) {
      expect(!accounts.get(name), "Refusing to take over existing service @" + name);
      create.push(name);
    } else {
      expect(accounts.get(name)?.authService === "auth-delg", "Unexpected authority at @" + name);
      await owner(name);
    }
  }
  const checkFlags = async (service, role) => {
    const { code } = await gql("setcode", '{code(account:"' + service + '"){flags}}');
    expect(
      isDeepStrictEqual(code?.flags, role === "verify" ? ["isVerify"] : []),
      "Unexpected installed flags at @" + service,
    );
  };
  for (const { service, role } of modules)
    if (installed.includes(service)) {
      if (role === "verify")
        expect(
          previous.roles?.[installed.indexOf(service)] === "verify",
          "Cannot promote an existing service to a verifier",
        );
      await checkFlags(service, role);
    }
  expect(!catalog || list, "This app is listed. Keep its listing selected or withdraw it in App Store before deploying unlisted.");
  const unchanged =
    !!previous && Boolean(catalog) === list &&
    previous.site === siteId &&
    isDeepStrictEqual(installed, services) &&
    isDeepStrictEqual(previous.code, desired) &&
    (!Object.hasOwn(previous, "server") || previous.server === server);
  const record = {
    ...(platform ? { platform:true } : {}),
    chainId,
    account,
    name: card.title,
    listed: list,
    bundle,
    site: siteId,
    services,
    roles,
    server,
    code: desired,
    folder: unchanged ? previous.folder : folder,
    cid: current,
  };
  if (!unchanged) {
    if (!active) {
      onLog("Creating a disposable @" + account + " development account");
      await save({ ...record, cid: null, creating: true });
      await cli(["create", account, "--insecure"]);
      await save({ ...record, cid: null });
    }
    await provision(account, 50000000);
    const temp = await fs.mkdtemp(path.join(root, "release-"));
    try {
      const stage = path.join(temp, "app");
      await createTree(stage, site);
      onLog("Staging @" + account + " on the private development node");
      const objective = modules.filter((m) => m.extra).flatMap((m) => ["--objective", m.target]);
      const cid = await confirmUpload({
        account, folder, stage, count:site.size, bytes:byteCount(site), platform, onLog,
        upload: () => cli(["files", "upload", "--sender", account, "--to", folder, ...objective, stage]),
        lookup: () => resolve(account, folder),
      });
      record.cid = cid;
      await checkReleaseDependencies(files, null, dependencies, contracts);
      expect(
        (await resolve(account, "/site")) === current && (await published()) === current &&
          (await listed()) === catalog &&
          isDeepStrictEqual(await code(), actual),
        "The installed app changed during upload",
      );
      await save({ ...record, previous: previous ? { ...previous, previous: undefined } : null });
      onLog(
        "Installing " +
          (modules.length ? modules.length + (modules.length === 1 ? " service, " : " services, ") : "") +
          (list ? "site and App Store listing for @" : "unlisted site for @") +
          account,
      );
      await cli(["push", "-"], wire(installation(releasePlan, folder, cid, create, list)));
    } finally {
      await fs.rm(temp, { recursive: true, force: true });
    }
  }
  const updated = await code();
  expect(
    (await listed()) === (list ? record.cid : null) &&
      (await resolve(account, "/site")) === record.cid && (await published()) === record.cid &&
      modules.every((m) => updated[m.service] === m.digest),
    "Deployment verification failed",
  );
  for (const { service, schema, role } of modules) {
    await checkFlags(service, role);
    if (service !== account) await owner(service);
    const stored = await request("packages", "/schema?service=" + encodeURIComponent(service));
    expect(isDeepStrictEqual(stored, schema), "Incorrect service schema for @" + service);
  }
  await save(record);
  for (const name of names.slice(1)) await provision(name, 1000000);
  onLog("Verified @" + account + " on this development chain");
  return { ...record, unchanged, url: "https://home." + chain.host + ":" + chain.port + "/@" + account + "/" };
}
