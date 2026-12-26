// Maintainer-only. Use the same package mirror as prepare-accounts.mjs.
import { readFile, writeFile } from "node:fs/promises";
import { createHash } from "node:crypto";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { readTree, home } from "./host.mjs";
import { cargoTools } from "./cargo-driver.mjs";
import "./sdk/jszip.js";

const mirror = process.env.PSIBASE_PACKAGE_DIR;
const base = fileURLToPath(new URL("./sdk/", import.meta.url));
const catalog = JSON.parse(await readFile(join(base, "accounts.json")));
const schemas = Object.create(null);
const digest = (bytes) => createHash("sha256").update(bytes).digest("hex");
const packages = new Map();
for (const [account, source] of Object.entries(catalog.accounts).sort(
  ([a], [b]) => (a < b ? -1 : a > b ? 1 : 0),
)) {
  const name = source.package;
  if (!name || !/^[A-Za-z0-9_-]+$/.test(name)) continue;
  if (!packages.has(name)) {
    const data = await readFile(join(mirror, name + ".psi"));
    if (digest(data) !== source.sha256)
      throw Error("Wrong package snapshot for " + name);
    packages.set(name, await globalThis.JSZip.loadAsync(data));
  }
  const entry = packages.get(name).file("service/" + account + ".json");
  if (!entry) continue;
  const { schema } = JSON.parse(await entry.async("string"));
  if (schema?.service === account) schemas[account] = schema;
}
if (!schemas.tokens || !schemas.nft)
  throw Error("Missing Tokens or NFT interface");
await writeFile(join(base, "interfaces.json"), JSON.stringify(schemas) + "\n");

// Pin the SDK-owned portion of each Cargo manifest semantically. The
// project can add local path dependencies without republishing the SDK.
const tools = await cargoTools(),
  baselines = {};
for (const [profile, path] of [
  ["tickets", "examples/tickets"],
  ["give", "templates/funding"],
]) {
  const manifest = {};
  for (const [name, data] of await readTree(join(home, path))) {
    if (name.endsWith("/Cargo.toml") && !name.startsWith("libraries/"))
      manifest[name] = tools.manifests([new TextDecoder().decode(data)])[0];
  }
  baselines[profile] = Object.fromEntries(
    Object.keys(manifest)
      .sort()
      .map((k) => [k, manifest[k]]),
  );
}
await writeFile(
  join(base, "cargo/workspace.json"),
  JSON.stringify(baselines) + "\n",
);
console.log("Exported", Object.keys(schemas).length, "PSIO service interfaces");

// Wallet live selections run on a client plugin, whose schema can differ
// from the query service on the same account. Bind the reviewed plugin AND
// its stored representation without loading or executing third-party Wasm.
const { brotliDecompressSync } = await import("node:zlib");
const clients = JSON.parse(
  await readFile(join(base, "client-api.json")),
).accounts;
const live = {};
for (const [id, c] of Object.entries(clients)) {
  if (!c.liveSha256 || !packages.has(c.package)) continue;
  const pkg = packages.get(c.package);
  const path = id + "/client/client-plugin.wasm";
  const raw = pkg.file("site/" + path) ?? pkg.file("data/" + path),
    br = pkg.file("site/" + path + ".br") ?? pkg.file("data/" + path + ".br");
  if (!raw && !br) continue;
  const stored = await (raw ?? br).async("nodebuffer");
  if (digest(raw ? stored : brotliDecompressSync(stored)) !== c.sha256)
    continue;
  let schema;
  for (const group of ["user", "system"]) {
    try {
      schema = await readFile(
        join(
          process.argv[2],
          "packages",
          group,
          c.package,
          "client-plugin/api/schema.bin",
        ),
      );
      break;
    } catch (e) {
      if (e.code !== "ENOENT") throw e;
    }
  }
  if (!schema || digest(schema) !== c.liveSha256) continue;
  live[id] = {
    plugin: c.sha256,
    stored: digest(stored),
    schema: schema.toString("base64"),
  };
}
if (!live.tokens) throw Error("Missing reviewed Tokens wallet interface");
await writeFile(
  join(base, "live-interfaces.json"),
  JSON.stringify(live) + "\n",
);
