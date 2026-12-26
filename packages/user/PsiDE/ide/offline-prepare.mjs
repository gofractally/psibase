// Run on an assembled, uncompressed site only. No build-time or user paths are
// accepted by the worker. It gets the exact list and digest of published files.
import { createHash } from "node:crypto";
import { readFile, writeFile, readdir, lstat } from "node:fs/promises";
import { join } from "node:path";

const text = name => readFile(new URL(name, import.meta.url), "utf8");
const digest = data => createHash("sha256").update(data).digest("hex");

export async function prepareOffline(site) {
  const entry = join(site, "index.html");
  const source = await readFile(entry, "utf8");
  const marker = '<script type="module" src="desk.mjs"></script>';
  if (!source.includes(marker) || source.includes('src="offline-panel.mjs"'))
    throw Error("Expected a new PsiDE site with one editor entry point.");
  const online = source.replace(marker, '<script type="module" src="offline-panel.mjs"></script>\n    ' + marker);
  const html = online.replace(/<meta name="(?:pside-host|psibase-plugins)" [^>]+>/g,"")
    .replace("<head>", '<head><meta name="pside-offline" content="local">');
  if (html.includes('name="pside-host"')) throw Error("Unexpected Home client in offline shell.");
  await writeFile(join(site,"offline-panel.mjs"), await text("./offline-panel.mjs"));
  const files = [];
  for (const path of (await readdir(site,{recursive:true})).sort()) {
    if (!/^(?:[a-z0-9-]+\.(?:mjs|css)|mark\.svg|(?:examples|templates|sdk)\/.+)$/.test(path)) continue;
    // Directories are present in the recursive list too.
    const info = await lstat(join(site,path));
    if (info.isDirectory()) continue;
    if (!info.isFile() || path.includes("\\") || path.split("/").some(part => part.startsWith(".")))
      throw Error("Unsafe asset in assembled PsiDE site.");
    const bytes = await readFile(join(site,path));
    // The Cargo bridge imports these two small adapters even for pure Rust.
    // Keep the adapters common. Only the C++ SDK needs Clang and wasm-ld.
    const group = /^sdk\/cpp\/(fs|wasi)\.mjs$/.test(path) ? "web"
      : path.match(/^sdk\/(rust|cargo|cpp)\//)?.[1] ?? "web";
    files.push([path.split("/").map(encodeURIComponent).join("/"),digest(bytes),bytes.length,group]);
  }
  const worker = await text("./offline-worker.js");
  const version = digest(JSON.stringify({html,files,worker}));
  await writeFile(entry, online.replace("<head>",'<head><meta name="pside-offline-version" content="'+version+'">'));
  await writeFile(join(site,"offline.js"), "const BUILD = "+JSON.stringify({version,html,files})+";\n"+worker);
}
