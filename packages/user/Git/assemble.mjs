// Assemble the Git site, native client plugin and both on-chain components.
import {
  cp,
  copyFile,
  readFile,
  mkdir,
  readdir,
  writeFile,
} from "node:fs/promises";
import { createHash } from "node:crypto";
import { resolve, dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
const base = dirname(fileURLToPath(import.meta.url));
const [plugin, services, dest] = process.argv.slice(2);
if (!plugin || !services || !dest)
  throw Error(
    "node assemble.mjs git_client_plugin.wasm SERVICE_BUILD NEW_DIRECTORY",
  );
const out = resolve(dest);
await mkdir(out, { recursive: true });
if ((await readdir(out)).length) throw Error("Use an empty output directory.");
for (const p of [
  "psibase.json",
  "profile.json",
  "site",
  "appstore",
  "terms-of-service.md",
])
  await cp(join(base, p), join(out, p), { recursive: true });
for (const p of ["client", "server", "schema"]) await mkdir(join(out, p));
for (const [src, dst] of [
  [plugin, "client/client-plugin.wasm"],
  [join(services, "git.wasm"), "server/git.wasm"],
  [join(services, "r-git.wasm"), "server/git+1.wasm"],
]) {
  // Service modules target psinode, including its wide arithmetic instructions.
  // The client plugin must additionally validate in an ordinary browser.
  const bytes = await readFile(src);
  if (
    !bytes.subarray(0, 8).equals(Buffer.from("0061736d01000000", "hex")) ||
    (dst.startsWith("client/") && !WebAssembly.validate(bytes))
  )
    throw Error("Invalid Wasm input " + src);
  await copyFile(src, join(out, dst));
}
for (const [src, dst] of [
  ["git.schema.json", "git.json"],
  ["r-git.schema.json", "git+1.json"],
  ["r-git.query.graphql", "schema.graphql"],
])
  await copyFile(join(services, src), join(out, "schema", dst));
const config = JSON.parse(await readFile(join(base, "psibase.json"), "utf8"));
await writeFile(join(out, "site/_csp"), config.site["content-policy"]);
await copyFile(join(base, "appstore/img/icon.svg"), join(out, "site/icon.svg"));
for (const module of ["files", "git", "git-diff", "git-exchange", "git-store"])
  await copyFile(
    join(base, "../PsiDE/ide", module + ".mjs"),
    join(out, "site", module + ".mjs"),
  );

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
