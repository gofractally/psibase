// THE ACCOUNT PAGE AS index.html LOADS IT (its module scripts: site/entry.js), RUN AS THE BROWSER RUNS THEM, with a
// played window and the library's own `onlyInHome` (packages/entry-at-load.mjs says what is played and how).
// THE FAULT THIS HOLDS OFF: the account page being loaded (and so drawing, and making the supervisor's frame) at
// auth-sig's own address, where an app is not used (gofractally/psibase#2892).
//   node --test "test/*.test.mjs"      (in packages/system/AuthSig/ui)
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

import { entryAtLoad } from "../../../../entry-at-load.mjs";

const site = (name) => fileURLToPath(new URL(`../site/${name}`, import.meta.url));
/** What index.html runs as it loads: its module scripts, in order (the page has no other script of its own). */
const scripts = [...readFileSync(site("index.html"), "utf8").matchAll(/<script[^>]*type="module"[^>]*src="\/([^"]+)"/g)].map((m) => m[1]);
/** The page loaded at an address: every one of those scripts run, and what they did between them. */
const load = (address, framed) => {
    const all = scripts.map((name) => entryAtLoad({ file: site(name), address, framed }));
    return { went: all.flatMap((one) => one.went), started: all.flatMap((one) => one.started) };
};

test("The account page: AT ITS OWN ADDRESS nothing starts (the page is not loaded), and the tab is handed to Home with the app open at the same place", () => {
    assert.ok(scripts.length > 0, "index.html runs a script");
    for (const [own, inHome] of [
        ["https://auth-sig.net.example:8443/", "https://home.net.example:8443/@auth-sig/"],
        ["https://auth-sig.net.example:8443/?from=menu#/security", "https://home.net.example:8443/@auth-sig/?from=menu#/security"],
    ]) {
        const page = load(own, false);
        assert.deepEqual(page.started, []);
        assert.deepEqual(page.went, [inHome]);
    }
});

test("The account page: IN HOME'S FRAME the tab goes nowhere and the page is loaded", () => {
    const page = load("https://auth-sig.net.example:8443/", true);
    assert.deepEqual(page.went, []);
    assert.deepEqual(page.started, ["import /main.js"]);
});
