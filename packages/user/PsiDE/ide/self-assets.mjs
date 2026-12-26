// Bootstrap toolchains are authenticated SDK inputs. Projects cannot supply
// SDK binaries or select a compiler, encoder or executable on the host.
import { localInput } from "./project.mjs";
import { safePath } from "./files.mjs";

const encode = s => new TextEncoder().encode(s);
const decode = data => new TextDecoder("utf-8", {fatal:true}).decode(data);
const json = value => encode(JSON.stringify(value, null, 2) + "\n");
export const sha256 = async data => Array.from(
  new Uint8Array(await crypto.subtle.digest("SHA-256", data)),
  x => x.toString(16).padStart(2, "0"),
).join("");
const groups = ["web","rust","cpp","cargo","self"];
const generated = new Set([
  "sdk/self-assets.json", "sdk/test-chain.wasm", "sdk/debug-service.wasm",
  ...groups.map(g => "sdk/" + g + ".lock"),
]);
export function bootstrapInput(name) {
  return name.startsWith("sdk/") && !generated.has(name);
}

let encoder;
async function compressionTool() {
  const mod = await import("./sdk/brotli.mjs");
  await mod.default(await localInput("sdk/brotli.wasm"));
  return mod.compress;
}

// A bounded read followed by immediate compression keeps raw Cargo libraries
// out of the build result. Encoding runs in the same Wasm module on both hosts.
export async function sdkAssets(out, add, log) {
  const compress = await (encoder ??= compressionTool());
  const index = await localInput("sdk/self-assets.json");
  const { format, inputs } = JSON.parse(decode(index));
  if (format !== 1 || !Array.isArray(inputs) || inputs.length > 2048)
    throw Error("Invalid SDK bootstrap manifest.");
  const hashes = new Map(), lists = new Map();
  async function emit(path, bytes) {
    const dest = "site/" + path;
    const hash = await sha256(bytes);
    hashes.set(path, { hash, size:bytes.length });
    if (bytes.length > 131072) {
      const packed = compress(bytes, { quality:3 });
      if (packed.length < bytes.length) return add(dest + ".br", packed);
    }
    add(dest, bytes);
  }
  for (const path of ["sdk/test-chain.wasm", "sdk/debug-service.wasm"]) {
    const bytes = out.get("site/" + path);
    if (!bytes) throw Error("Compiler omitted " + path);
    out.delete("site/" + path);
    await emit(path, bytes);
  }
  await emit("sdk/self-assets.json", index);
  let count = 0;
  for (const [path, size, digest] of inputs) {
    if (!bootstrapInput(safePath(path)) || hashes.has(path))
      throw Error("Invalid bootstrap input " + path);
    const bytes = await localInput(path);
    if (bytes.length !== size || await sha256(bytes) !== digest)
      throw Error("Bootstrap asset differs from the installed lock: " + path);
    if (path.endsWith("-inputs.json")) lists.set(path, JSON.parse(decode(bytes)));
    await emit(path, bytes);
    if (++count % 50 === 0) log("SDK  Encoded " + count + " of " + inputs.length);
  }
  // Recompute the successor SDK locks using the edited driver sources and
  // decoded asset digests. Never copy a lock from the candidate release.
  for (const group of groups) {
    const names = lists.get("sdk/" + group + "-inputs.json");
    if (!Array.isArray(names) || names.length !== new Set(names).size)
      throw Error("Invalid SDK driver list " + group);
    const rows = [];
    for (const path of names.toSorted()) {
      const item = hashes.get(path);
      const bytes = out.get("site/" + safePath(path));
      if (!item && !bytes) throw Error("Missing SDK driver " + path);
      rows.push([path, item?.hash ?? await sha256(bytes)]);
    }
    await emit("sdk/" + group + ".lock", json({
      format:1, profile:"pside-" + group,
      algorithm:"sha256-file-list-v1", sdk:await sha256(encode(JSON.stringify(rows))),
    }));
  }
  return hashes;
}

// The service worker pins decoded responses, including assets hosted as .br.
export async function ideOffline(out, worker, input, assets) {
  const marker = '<script type="module" src="desk.mjs"></script>';
  if (!input.includes(marker) || !input.includes("<head>") || input.includes("pside-offline-version"))
    throw Error("Expected an unassembled PsiDE entry point.");
  const online = input.replace("<head>", '<head>\n<meta name="pside-host" content="psibase"><meta name="psibase-plugins" content="host-only">')
    .replace(marker, '<script type="module" src="offline-panel.mjs"></script>\n    ' + marker);
  const html = online.replace(/<meta name="(?:pside-host|psibase-plugins)" [^>]+>/g,"")
    .replace("<head>", '<head><meta name="pside-offline" content="local">');
  const files = [];
  const paths = [...out.keys()].filter(n => n.startsWith("site/") && !n.startsWith("site/sdk/")).map(n=>n.slice(5));
  for (const path of [...paths, ...assets.keys()].sort()) {
    if (!/^(?:[a-z0-9-]+\.(?:mjs|css)|mark\.svg|(?:examples|templates|sdk)\/.+)$/.test(path)) continue;
    const row = assets.get(path), bytes = out.get("site/" + path);
    const group = /^sdk\/cpp\/(fs|wasi)\.mjs$/.test(path) ? "web"
      : path.match(/^sdk\/(rust|cargo|cpp)\//)?.[1] ?? "web";
    files.push([path.split("/").map(encodeURIComponent).join("/"), row?.hash ?? await sha256(bytes), row?.size ?? bytes.length, group]);
  }
  const version = await sha256(encode(JSON.stringify({html,files,worker})));
  out.set("site/index.html", encode(online.replace("<head>",'<head><meta name="pside-offline-version" content="'+version+'">')));
  out.set("site/offline.js", encode("const BUILD = "+JSON.stringify({version,html,files})+";\n"+worker));
}
