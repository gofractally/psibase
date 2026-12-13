// Puts an app's page on a running chain: only the page, and only what changed.
//
//   yarn deploy <chain url> [--no-build] [-- <more options for psibase, e.g. --sign key.pem>]
//
// Run in the app's `ui` folder (its package.json's "deploy" script runs this). The account is the app's own
// (`"psibase": { "account": … }` in that package.json); it sends and pays, so it needs fuel. On a development
// chain no key is needed; elsewhere give `--sign`.
//
// What it does (packages/user/UI-LOOP.md):
//   1. `vite build` (the live data layer). Not `yarn build`: the type check and the lint are the checked build's.
//   2. The site is the folder `site` of the account's files in Files. `dist` is uploaded as a folder that nothing
//      names yet (`/ui-next`; the psibase tool sends only the chunks the chain does not have), and then ONE
//      transaction points each top-level name of the page (index.html, assets, …) in `/site` at the new content
//      and drops `/ui-next`. What else is in `/site` (the client plugin, `_csp`) is not read, sent or touched.
//      Files are stored compressed (Brotli, quality 11), as a package's are.
//
// The psibase tool: $PSIBASE, or `psibase` on the PATH.
import { execFileSync, spawnSync } from "child_process";
import { createHash } from "crypto";
import fs from "fs";
import path from "path";
import zlib from "zlib";

const appDir = process.cwd();
const facts = JSON.parse(fs.readFileSync(path.join(appDir, "package.json"), "utf8")).psibase;
if (!facts?.account) fail(`${appDir}/package.json has no "psibase": { "account": … }`);
const args = process.argv.slice(2);
const more = args.includes("--") ? args.splice(args.indexOf("--")).slice(1) : [];
const noBuild = args.includes("--no-build");
const api = args.find((arg) => !arg.startsWith("--"));
if (!api) fail("usage: yarn deploy <chain url> [--no-build] [-- <psibase options>]");
const psibase = process.env.PSIBASE || "psibase";
const account = facts.account;

function fail(words) {
    console.error(`deploy: ${words}`);
    process.exit(1);
}
const clock = () => Number(process.hrtime.bigint() / 1000000n);
const began = clock();
const steps = [];
const step = (name, run) => {
    const from = clock();
    const out = run();
    steps.push(`${name} ${((clock() - from) / 1000).toFixed(1)} s`);
    return out;
};
const tool = (list, input) => {
    const out = spawnSync(psibase, [...list, "-a", api, ...more], { input, encoding: "utf8" });
    if (out.error) fail(`could not run ${psibase} (set PSIBASE to the psibase tool): ${out.error.message}`);
    return { ok: out.status === 0, text: `${out.stdout}${out.stderr}` };
};
// A folder of the account's files: name -> { id, folder }. Null: there is no such folder.
const listed = (folder) => {
    const out = tool(["files", "ls", "-S", account, folder]);
    if (!out.ok) return null;
    const names = new Map();
    for (const line of out.text.split("\n")) {
        const said = line.match(/^\s+(file|folder)\s+\d+\s+(\S+)\s+(.+?)\/?$/);
        if (said) names.set(said[3], { id: said[2], folder: said[1] === "folder" });
    }
    return names;
};

if (!noBuild) step("build", () => execFileSync("yarn", ["vite", "build"], { stdio: ["ignore", "ignore", "inherit"] }));
const dist = path.join(appDir, "dist");
if (!fs.existsSync(path.join(dist, "index.html"))) fail("there is no dist/index.html: build first");

const site = step("ask the chain", () => listed("/site"));
if (!site) {
    // TEMPORARY, for the chains of this tree only: an app whose package does not yet say `site-store = "files"`
    // (Files itself, Home) still has its site in the deprecated Sites service there. DELETE THIS BLOCK when the
    // branch that moves every site into Files (claude/sites-out) is in the tree: after that, no `/site` folder
    // means the app is not installed, and that is the message.
    const out = step("upload (Sites)", () => tool(["upload", "-r", dist, "/", "-S", account]));
    if (!out.ok) fail(`the upload to Sites failed:\n${out.text}`);
    console.log(`deployed ${account} to ${api} (kept in Sites: every file of dist sent): ${steps.join(", ")}; ${((clock() - began) / 1000).toFixed(1)} s in all`);
    process.exit(0);
}

// The page as it is stored: each file compressed once (kept by content in .vite-cache/br, so a file that did not
// change is not compressed again).
const kept = path.join(appDir, ".vite-cache", "br");
const stage = path.join(appDir, ".vite-cache", "deploy");
step("compress", () => {
    fs.mkdirSync(kept, { recursive: true });
    // (The one removal here: this script's own folder under the app's .vite-cache, by its fixed name.)
    if (path.basename(stage) === "deploy" && path.basename(path.dirname(stage)) === ".vite-cache") fs.rmSync(stage, { recursive: true, force: true });
    const walk = (dir) => fs.readdirSync(dir, { withFileTypes: true }).flatMap((entry) => (entry.isDirectory() ? walk(path.join(dir, entry.name)) : [path.join(dir, entry.name)]));
    for (const file of walk(dist)) {
        const bytes = fs.readFileSync(file);
        const cached = path.join(kept, createHash("sha256").update(bytes).digest("hex"));
        if (!fs.existsSync(cached)) fs.writeFileSync(cached, zlib.brotliCompressSync(bytes, { params: { [zlib.constants.BROTLI_PARAM_QUALITY]: 11, [zlib.constants.BROTLI_PARAM_SIZE_HINT]: bytes.length } }));
        const to = `${path.join(stage, path.relative(dist, file))}.br`;
        fs.mkdirSync(path.dirname(to), { recursive: true });
        fs.copyFileSync(cached, to);
    }
});
const sent = step("upload", () => tool(["files", "upload", stage, "-S", account, "--to", "/ui-next"]));
if (!sent.ok) fail(`the upload failed:\n${sent.text}`);
const fresh = listed("/ui-next");
if (!fresh) fail("the uploaded folder is not there");
const changed = [...fresh].filter(([name, now]) => site.get(name)?.id !== now.id);
const actions = [
    // A file stored compressed is set by its name with `.br` (ipfs `setPath`); a folder says it of its own files.
    ...changed.map(([name, now]) => ({ sender: account, service: "ipfs", method: "setPath", data: { path: `/site/${name}${now.folder ? "" : ".br"}`, id: now.id } })),
    { sender: account, service: "ipfs", method: "unpin", data: { path: "/ui-next" } },
];
const set = step("set", () => tool(["push", "-"], JSON.stringify(actions)));
if (!set.ok) fail(`the page was uploaded but not set:\n${set.text}`);
const size = sent.text.match(/to upload[^\n]*/)?.[0] ?? "";
console.log(`deployed ${account} to ${api}: ${changed.length ? `changed ${changed.map(([name]) => name).join(", ")}` : "nothing changed"}; ${size}`);
console.log(`${steps.join(", ")}; ${((clock() - began) / 1000).toFixed(1)} s in all`);
