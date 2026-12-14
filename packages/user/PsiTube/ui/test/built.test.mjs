// THE SITE AS ASSEMBLED (`build.mjs`): what is in the folder the package
// takes, read as files. Each test says the fault it catches.
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { build } from "../build.mjs";

const ui = path.join(path.dirname(fileURLToPath(import.meta.url)), "..");
const out = build(fs.mkdtempSync(path.join(os.tmpdir(), "psitube-site-")));
const files = fs.readdirSync(out, { recursive: true }).filter((name) => fs.statSync(path.join(out, name)).isFile());
const text = (name) => fs.readFileSync(path.join(out, name), "utf8");
/** What a module of the site loads: its static imports, its dynamic ones, a thread it starts (`new URL("…", import.meta.url)`), and what a document names. */
const loads = (name) =>
    name.endsWith(".html")
        ? [...text(name).matchAll(/(?:src|href)="([^"]+)"/g)].map((m) => m[1])
        : [...text(name).matchAll(/^(?:import|export)\b[^;'"\n]*?\bfrom\s*["']([^"'\n]+)["']|^import\s*["']([^"'\n]+)["']|\bimport\(\s*["']([^"']+)["']\s*\)|\bnew URL\(\s*["']([^"']+)["']\s*,\s*import\.meta\.url\s*\)/gm)].map((m) => m[1] ?? m[2] ?? m[3] ?? m[4]);
const resolved = (from, to) => (to.startsWith("/") ? to.slice(1) : path.posix.join(path.posix.dirname(from), to));

// THE FAULT: the mock (dummy hooks, the stand-in for the vault that is not encryption) or a test file shipped in
// the site, or the real page importing one of them.
test("nothing of mock/ or test/ is in the site, by file or by name", () => {
    const mock = ["mock", "test"].flatMap((folder) => fs.readdirSync(path.join(ui, folder)).map((name) => fs.readFileSync(path.join(ui, folder, name), "utf8")));
    for (const name of files) {
        assert.ok(!/(^|\/)(mock|test)\//.test(name), name);
        assert.ok(!mock.includes(text(name)), `${name} is a file of mock/ or test/`);
        if (/\.(mjs|html|css)$/.test(name) && !name.startsWith("vendor/")) {
            assert.ok(!/mock\/|\/test\/|hooks\.mjs|psitube-mock/.test(text(name)), `${name} names the mock`);
            // The mock's and the test's stand-ins for the vault are an XOR: no page of the site scrambles bytes that way.
            assert.ok(!/\^\s*0x(5a|a7)\b/i.test(text(name)), `${name} has a stand-in seal`);
        }
    }
    // (And the document of the site is not the mock's: it starts the real hooks.)
    assert.match(text("index.html"), /src="\/src\/main\.mjs"/);
    assert.match(text("src/main.mjs"), /realHooks/);
});

// THE FAULT: a file of the page left out of the list (the page then fails at a visitor, not at the build), or a
// module that reaches outside the site for code.
test("every file the site loads is in the site, or is the node's common library", () => {
    const seen = new Set();
    const walk = (name) => {
        if (seen.has(name)) return;
        seen.add(name);
        for (const to of loads(name)) {
            if (to === "/common/common-lib.js" || to === "/common/preferences.js") continue;
            assert.ok(!/^[a-z]+:/.test(to) && !to.startsWith("//"), `${name} loads ${to} from outside the site`);
            const file = resolved(name, to);
            assert.ok(files.includes(file), `${name} loads ${to}, which is not in the site`);
            if (/\.(mjs|html)$/.test(file)) walk(file);
            else seen.add(file);
        }
    };
    walk("index.html");
    // And nothing is there that nothing loads (a stray file is a file somebody will think is used).
    assert.deepEqual(files.filter((name) => !seen.has(name)).sort(), []);
});

// THE FAULT: the sharing library loaded for a viewer who never turned sharing on (importing it makes an
// RTCPeerConnection): a static import of it anywhere in what the page loads at start.
test("the sharing library is reached only by a dynamic import, from the player", () => {
    const statics = (name) => [...text(name).matchAll(/^(?:import|export)\b[^;'"\n]*?\bfrom\s*["']([^"'\n]+)["']|^import\s*["']([^"'\n]+)["']/gm)].map((m) => resolved(name, m[1] ?? m[2]));
    const seen = new Set();
    const walk = (name) => {
        if (seen.has(name) || !files.includes(name)) return;
        seen.add(name);
        statics(name).forEach(walk);
    };
    walk("src/main.mjs");
    assert.ok(seen.has("vendor/hls.mjs") && seen.has("src/player.mjs"));
    assert.ok(!seen.has("vendor/p2p-hlsjs.mjs") && !seen.has("vendor/p2p-core.mjs") && !seen.has("src/p2p-config.mjs"), [...seen].join(" "));
    assert.match(text("src/player.mjs"), /import\("\.\.\/vendor\/p2p-hlsjs\.mjs"\)/);
});

// THE FAULT: the libraries' own imports left as package names (a browser cannot resolve them without an import
// map, which is an inline script the policy refuses).
test("the libraries name each other by file", () => {
    for (const name of files.filter((name) => name.startsWith("vendor/"))) for (const to of loads(name)) assert.ok(to.startsWith("./"), `${name} imports ${to}`);
});

// THE FAULT: a policy that lets the page run inline script, reach an outside address, or be framed by anybody.
test("the site's policy: its own files, the network's tracker over wss, the dock as its one frame", () => {
    const policy = fs.readFileSync(path.join(ui, "../site-settings/_csp"), "utf8");
    assert.ok(!policy.includes("\n") && policy.length <= 4096);
    const parts = Object.fromEntries(policy.split(";").filter(Boolean).map((part) => [part.split(" ")[0], part.split(" ").slice(1)]));
    assert.deepEqual(parts["script-src"], ["'self'"]);
    // (`blob:`: the playlist, which the page makes in memory and hls.js fetches by its blob address.)
    assert.deepEqual(parts["connect-src"], ["'self'", "blob:", "wss://x-swarm.{{root}}"]);
    assert.deepEqual(parts["frame-ancestors"], ["'self'", "home.{{root}}"]);
    assert.deepEqual(parts["frame-src"], ["supervisor.{{root}}"]);
    assert.deepEqual(parts["default-src"], ["'self'"]);
    for (const [name, values] of Object.entries(parts)) for (const value of values) assert.ok(/^'(self|none)'$|^(data|blob):$|^(wss:\/\/x-swarm|supervisor|home)\.\{\{root\}\}$/.test(value), `${name} ${value}`);
    assert.ok(!/unsafe|\*|http:|ws:\/\//.test(policy));
    // And the document needs nothing the policy refuses: no script or style written in it.
    assert.ok(!/<script(?![^>]*\bsrc=)[^>]*>|<style|\son[a-z]+=|style="/.test(text("index.html")));
});

// THE FAULT: something of the person's kept in the browser's own stores (an app keeps settings in the account's
// files, through its plugin, and nowhere else): the page's own code naming one of them.
test("the page's own code names no store of the browser", () => {
    for (const name of fs.readdirSync(path.join(ui, "src"))) {
        const found = fs.readFileSync(path.join(ui, "src", name), "utf8").match(/\b(localStorage|sessionStorage|indexedDB|openDatabase|document\.cookie|caches\.(open|match))\b/g);
        assert.equal(found, null, `src/${name} names ${found}`);
    }
});
