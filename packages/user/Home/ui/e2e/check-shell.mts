// Run after a Home production build. The immutable index and the offline
// shell must describe the files as written, including Vite's final imports.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { existsSync, readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("../dist/", import.meta.url));
const read = (name: string) => readFileSync(path.join(root, name));
const hash = (data: Uint8Array | string) => createHash("sha256").update(data).digest("hex").slice(0, 16);
const names = read("_immutable.txt").toString().split("\n").filter(Boolean);
assert(names.length && !names.includes("sw.js"));
for (const name of names) assert(existsSync(path.join(root, name)), "Missing immutable file " + name);

const worker = read("sw.js").toString();
const built = /JSON\.parse\(("(?:[^"\\]|\\.)*")\)/g;
const encoded = Array.from(worker.matchAll(built), item => JSON.parse(item[1]) as string).find(text => text.startsWith('{"version":'));
assert(encoded, "Home's production service worker must contain its shell manifest");
const { version, files } = JSON.parse(encoded) as { version: string; files: { url: string; revision: string }[] };
assert(files.some(file => file.url === "/index.html"));
assert.equal(version, hash(JSON.stringify(files)));
for (const file of files) assert.equal(file.revision, hash(read(file.url)), "Stale precache revision for " + file.url);
console.log(`Checked ${names.length} immutable assets and ${files.length} precache revisions.`);
