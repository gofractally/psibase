// Regenerate the local preview's pinned Home markup and CSS after an SDK update.
// node prepare-home.mjs [PSIBASE_CHECKOUT] [--check]
import { readFile, writeFile } from "node:fs/promises";
import { resolve } from "node:path";

const checkout =
  process.argv.slice(2).find((arg) => arg !== "--check") ?? "../psibase";
const ui = resolve(checkout, "packages/user/Home/ui");
const read = (name) => readFile(resolve(ui, name), "utf8");
const dock = await read("src/dock.css");
const launcher = await read("src/launcher.css");
const html = await read("index.html");
const between = (source, start, end) => {
  const from = source.indexOf(start),
    to = source.indexOf(end, from + start.length);
  if (from < 0 || to < 0) throw Error("Review changed Home layout · " + start);
  return source.slice(from, to);
};
const css = [
  between(dock, ":root {", "/* ---- WHAT THE BAR OPENS"),
  between(dock, "#stage {", "/* A frame whose page"),
  between(launcher, "#launcher, .lx-air {", "#launcher input {"),
  between(launcher, ":is(#launcher, .lx-air) .launch {", "/* A folder:"),
]
  .join("\n")
  .replace(/\/\*[\s\S]*?\*\//g, "")
  .replaceAll(":root", ":host")
  .replaceAll("html, body", ".dock")
  .replace(/\bbody\b/g, ".dock")
  .replaceAll("position: fixed", "position: absolute")
  .replace(/env\(safe-area-inset-\w+, 0px\)/g, "0px")
  .replaceAll(/\n\s*\n/g, "\n")
  .trim();
const header = (between(html, '<header id="top">', "</header>") + "</header>")
  .replace(/<!--[\s\S]*?-->/g, "")
  .replace(
    /<(?:button|span) id="(?:intro|up|win)"[^>]*><\/(?:button|span)>/g,
    "",
  )
  .replace(/\s+(aria-haspopup|aria-expanded|aria-controls)="[^"]+"/g, "")
  .replace(/>\s+</g, "><");
const icon = html.match(
  /<link rel="icon" href="(data:image\/svg\+xml,[^"]+)"/,
)?.[1];
const threshold = (await read("src/desk.ts")).match(
  /width <= (\d+) \? "narrow" : "wide"/,
)?.[1];
if (
  !icon ||
  !threshold ||
  /url\(|@import|<script|\son\w+=|\x60|\$\{/i.test(css + header)
)
  throw Error("Review changed Home resources before importing.");
const fragment =
  "// BEGIN HOME ASSETS\n" +
  "const dockCSS = `" +
  css +
  "`;\n" +
  "const headerHTML = `" +
  header +
  "`;\n" +
  "const homeIcon = " +
  JSON.stringify(icon) +
  ";\n" +
  "const narrowAt = " +
  threshold +
  ";\n// END HOME ASSETS";
const file = new URL("./home-shell.mjs", import.meta.url);
const old = await readFile(file, "utf8");
const updated = old.replace(
  /\/\/ BEGIN HOME ASSETS[\s\S]*?\/\/ END HOME ASSETS/,
  () => fragment,
);
if (!updated.includes(fragment))
  throw Error("Missing Home assets insertion point");
if (process.argv.includes("--check")) {
  if (old !== updated)
    throw Error("Local preview differs from Home. Review and regenerate.");
} else await writeFile(file, updated);
console.log(
  "Home dock, launcher and network icon · " + threshold + "px breakpoint",
);
