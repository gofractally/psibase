// Assemble the Git site, client plugin, terminal view and both on-chain components.
import { createHash } from "node:crypto";
import {
  copyFile,
  cp,
  mkdir,
  readFile,
  readdir,
  writeFile,
} from "node:fs/promises";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const base = dirname(fileURLToPath(import.meta.url));
const [plugin, services, dest] = process.argv.slice(2);
if (!plugin || !services || !dest)
  throw Error(
    "node assemble.mjs git_client_plugin.wasm SERVICE_BUILD NEW_DIRECTORY",
  );
const out = resolve(dest);
const config = JSON.parse(await readFile(join(base, "psibase.json"), "utf8"));
const roles = [
  ["git", "service", "", ["registerKey", "revokeKey", "getKey", "getKeys"]],
  ["r-git", "query", "+1", ["serveSys"]],
];
const encoded = (value) => JSON.stringify(value) + "\n";
const record = (value) =>
  value !== null && typeof value === "object" && !Array.isArray(value);
if (
  config.account !== "git" ||
  !record(config.code) ||
  Object.keys(config.code).length !== roles.length
)
  throw Error("Expected Git service and query roles in psibase.json.");

// Read each input once. The bytes checked here are the bytes we publish.
async function wasm(src, client = false) {
  const bytes = await readFile(src);
  // Services target psinode's wide arithmetic instructions. The client
  // must additionally validate in an ordinary browser.
  if (
    !bytes.subarray(0, 8).equals(Buffer.from("0061736d01000000", "hex")) ||
    (client && !WebAssembly.validate(bytes))
  )
    throw Error("Invalid Wasm input " + src);
  return bytes;
}
const artifacts = new Map([
  ["client/client-plugin.wasm", await wasm(plugin, true)],
  ["cli/cli.wasm", await wasm(join(dirname(plugin), "git_cli_view.wasm"), true)],
  [
    "schema/schema.graphql",
    await readFile(join(services, "r-git.query.graphql")),
  ],
]);
for (const [crate, role, suffix, actions] of roles) {
  const account = config.account + suffix;
  const path = "server/" + role;
  if (config.code[path + ".wasm"] !== suffix)
    throw Error("Invalid Git account mapping for " + role);
  const raw = await readFile(join(services, crate + ".schema.json"));
  const schema = JSON.parse(raw.toString("utf8"));
  if (schema?.service !== account || !record(schema.actions))
    throw Error("Expected the service schema for " + account);
  for (const action of actions)
    if (!record(schema.actions[action]?.params))
      throw Error("Missing or invalid " + account + " action " + action);
  // Files deploys each server role with its adjacent compact schema. Keep
  // the compiler's original account-named schemas for API discovery too.
  artifacts.set(path + ".wasm", await wasm(join(services, crate + ".wasm")));
  artifacts.set(path + ".schema.json", encoded(schema));
  artifacts.set("schema/" + account + ".json", raw);
}
await mkdir(out, { recursive: true });
if ((await readdir(out)).length) throw Error("Use an empty output directory.");
for (const p of ["profile.json", "site", "appstore", "terms-of-service.md"])
  await cp(join(base, p), join(out, p), { recursive: true });
await writeFile(join(out, "psibase.json"), encoded(config));
for (const p of ["client", "cli", "server", "schema"]) await mkdir(join(out, p));
for (const [path, bytes] of artifacts) await writeFile(join(out, path), bytes);
await writeFile(join(out, "site/_csp"), config.site["content-policy"]);
await copyFile(join(base, "appstore/img/icon.svg"), join(out, "site/icon.svg"));
for (const module of ["files", "git", "git-diff", "git-exchange", "git-store"])
  await copyFile(
    join(base, "../PsiDE/ide", module + ".mjs"),
    join(out, "site", module + ".mjs"),
  );

const {assembleLive}=await import("../PsiDE/ide/assemble-live.mjs");
await assembleLive(out,base,"git");

// Home opens a separate, static shell. Pin the actual release bytes, including
// the modules copied from PsiDE above. No user data, SDK or plugin is included.
const site = join(out, "site");
const sha256 = (data) => createHash("sha256").update(data).digest("hex");
const entry = await readFile(join(site, "index.html"), "utf8");
if (
  !entry.includes("<head>") ||
  entry.includes("git-offline") ||
  entry.includes("/common/")
)
  throw Error("Expected the standalone Git HTML entry point.");
const html = entry.replace(
  "<head>",
  '<head>\n    <meta name="git-offline" content="true" />',
);
const assets = { "index.html": sha256(html) };
for (const name of (await readdir(site)).sort()) {
  if (!/^[a-z0-9-]+\.(?:m?js|css|svg)$/.test(name)) continue;
  assets[name] = sha256(await readFile(join(site, name)));
}
for (const required of [
  "app.js",
  "app.css",
  "icon.svg",
  "install.mjs",
  "git-store.mjs",
  "offline-local.mjs",
  "versions.mjs",
])
  if (!assets[required]) throw Error("Missing offline Git asset " + required);
const worker = await readFile(join(base, "offline-worker.js"), "utf8");
const version = sha256(JSON.stringify({ assets, worker }));
await writeFile(
  join(site, "index.html"),
  entry.replace(
    "<head>",
    '<head>\n    <meta name="git-offline-version" content="' + version + '" />',
  ),
);
await mkdir(join(site, "__offline__"));
await writeFile(
  join(site, "__offline__", "sw.js"),
  "const BUILD = " + JSON.stringify({ version, assets, html }) + ";\n" + worker,
);
