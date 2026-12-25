// Compile a second view wired to the sandbox transport. Keep all of these
// bindings out of the deployable release and its deterministic fingerprint.
import { sourceLayout } from "./layout.mjs";
const decode = (b) => new TextDecoder().decode(b);
const encode = (s) => new TextEncoder().encode(s);

export async function localView(files, build) {
  const view = new Map(files);
  const path = view.has("ui/lib/home.ts")
    ? "ui/lib/home.ts"
    : "src/lib/home.ts";
  const original = decode(view.get(path));
  const start = original.indexOf("export function home("),
    end = original.indexOf("const hex =", start);
  if (start === -1 || end === -1)
    throw Error(
      "This Tickets project needs its Home pass adapter in " + path + ".",
    );
  view.set(
    path,
    encode(
      original.slice(0, start) +
        "export function home(op,fields={}){return globalThis.psiPreview.home(op,fields)}\n" +
        original.slice(end),
    ),
  );
  return compileView(view, build);
}

// Keep the project's own UI, adapter and prepared queries. Only Home's
// client transport changes when this build runs against the test chain.
export function nativeView(files, build) {
  return compileView(new Map(files), build);
}

async function compileView(view, build) {
  for (const [key, data] of view) {
    if (
      (!key.startsWith("src/") && !key.startsWith("ui/")) ||
      !/\.(?:[tj]sx?|mjs)$/.test(key)
    )
      continue;
    const src = decode(data);
    const local = "../".repeat(key.split("/").length - 1) + "psi-preview.js";
    const changed = src.replace(
      /(["'])@psibase\/common-lib\1/g,
      JSON.stringify(local),
    );
    if (changed !== src) view.set(key, encode(changed));
  }
  view.set(
    "psi-preview.js",
    encode("export const {clientPlugin,account,dock}=globalThis.psiPreview;"),
  );
  const out = await build(sourceLayout(view));
  return out.files.get("site/app.js");
}
