// UNION VOTE'S PAGES AS THEIR DOCUMENTS LOAD THEM (index.html and ask.html: each one's module scripts), RUN AS THE BROWSER
// RUNS THEM, with a played window and the library's own code for where the tab goes (packages/entry-at-load.mjs says
// what is played and how).
// THE FAULTS THIS HOLDS OFF (gofractally/psibase#2892): Union Vote's page being loaded (and so drawing, asking its plugin and
// making the supervisor's frame) at union-vote's own address, where an app is not used; and the ask page, which is the
// body of Home's window and nothing by itself, drawing or asking anything at the top of a tab.
//   node --test "test/*.test.mjs"      (in packages/user/UnionVote)
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

import { entryAtLoad } from "../../../entry-at-load.mjs";
import { appAddressInDock, dockOrigin } from "../../../user/CommonApi/common/packages/common-lib/src/dock.ts";

const site = (name) => fileURLToPath(new URL(`../site/${name}`, import.meta.url));
/** What a document runs as it loads: its module scripts, in order (the pages have no other script of their own). */
const scriptsOf = (document) => [...readFileSync(site(document), "utf8").matchAll(/<script[^>]*type="module"[^>]*src="\/([^"]+)"/g)].map((m) => m[1]);
/** The document loaded at an address: every one of its scripts run, and what they did between them. */
const load = (document, address, framed, real) => {
    const scripts = scriptsOf(document);
    assert.ok(scripts.length > 0, `${document} runs a script`);
    const all = scripts.map((name) => entryAtLoad({ file: site(name), address, framed, real }));
    return { went: all.flatMap((one) => one.went), started: all.flatMap((one) => one.started) };
};
const NET = "https://union-vote.net.example:8443";
const HOME = "https://home.net.example:8443/@union-vote";
/** The ask page asks the library where Home is: the library's own answers, of the played address. */
const library = { "/common/common-lib.js": { appAddressInDock, dockOrigin } };

test("Union Vote's page: AT ITS OWN ADDRESS nothing starts (the page is not loaded), and the tab is handed to Home with the app open at the same place", () => {
    for (const [own, inHome] of [
        [`${NET}/`, `${HOME}/`],
        // A union and a motion, as the page's own links name them. An account whose name does not fit its number is
        // written `#…` in the record, and `%23…` in an address: it arrives in Home as it left.
        [`${NET}/?union=tradeunion`, `${HOME}/?union=tradeunion`],
        [`${NET}/?union=%23lahl5g6q6hxia`, `${HOME}/?union=%23lahl5g6q6hxia`],
        [`${NET}/?motion=7#said`, `${HOME}/?motion=7#said`],
    ]) {
        const page = load("index.html", own, false);
        assert.deepEqual(page.started, []);
        assert.deepEqual(page.went, [inHome]);
    }
});

test("Union Vote's page: IN HOME'S FRAME the tab goes nowhere and the page is loaded", () => {
    const page = load("index.html", `${NET}/`, true);
    assert.deepEqual(page.went, []);
    assert.deepEqual(page.started, ["import /main.js"]);
});

test("The ask page: AT THE TOP OF A TAB its placeholder is taken away and nothing else is done (the page is not loaded); the tab goes to Home with the app open at its front page", () => {
    const page = load("ask.html", `${NET}/ask.html?account=tradeunion`, false, library);
    assert.deepEqual(page.started, ["document.getElementById", "document.getElementById().replaceChildren"]);
    assert.deepEqual(page.went, [`${HOME}/`]);
});

test("The ask page: on a host with no network above it there is no Home, and the tab goes nowhere", () => {
    const page = load("ask.html", "https://localhost:8443/ask.html?account=tradeunion", false, library);
    assert.deepEqual(page.started, ["document.getElementById", "document.getElementById().replaceChildren"]);
    assert.deepEqual(page.went, []);
});

test("The ask page: IN HOME'S FRAME the tab goes nowhere and the page is loaded", () => {
    const page = load("ask.html", `${NET}/ask.html?account=tradeunion`, true, library);
    assert.deepEqual(page.went, []);
    assert.deepEqual(page.started, ["import /ask.js"]);
});
