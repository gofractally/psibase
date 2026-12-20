// THE PAGE'S ENTRY (main.tsx, which index.html loads), RUN AS THE BROWSER RUNS IT AT LOAD, with a played window and
// the library's own `onlyInHome` (packages/entry-at-load.mjs says what is played and how).
// THE FAULT THIS HOLDS OFF: this page drawing, asking or making its plugin at the app's own address, where an app
// is not used (gofractally/psibase#2892).
import assert from "node:assert/strict";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import ts from "typescript";

import { entryAtLoad } from "../../../../entry-at-load.mjs";

const load = (address, framed) => entryAtLoad({ file: fileURLToPath(new URL("../src/main.tsx", import.meta.url)), address, framed, ts });

test("Evaluations: AT ITS OWN ADDRESS nothing starts, and the tab is handed to Home with the app open at the same place", () => {
    for (const [own, inHome] of [
        ["https://evaluations.net.example:8443/", "https://home.net.example:8443/@evaluations/"],
        ["https://evaluations.net.example:8443/7/2?group=3#proposal", "https://home.net.example:8443/@evaluations/7/2?group=3#proposal"],
    ]) {
        const page = load(own, false);
        assert.deepEqual(page.started, []);
        assert.deepEqual(page.went, [inHome]);
    }
});

test("Evaluations: IN HOME'S FRAME the tab goes nowhere and the page starts: the page is drawn", () => {
    const page = load("https://evaluations.net.example:8443/", true);
    assert.deepEqual(page.went, []);
    for (const what of ["document.getElementById", "react-dom/client.default.createRoot().render"]) assert.ok(page.started.includes(what), `${what} in ${JSON.stringify(page.started)}`);
});
