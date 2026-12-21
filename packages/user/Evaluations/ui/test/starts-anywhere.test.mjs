// THE PAGE'S ENTRY (main.tsx, which index.html loads), RUN AS THE BROWSER RUNS IT AT LOAD, with a played window
// (packages/entry-at-load.mjs says what is played and how).
//
// A TEMPORARY EXCEPTION to "an app is used in Home, never at its own address" (gofractally/psibase#2892): this is a
// LEGACY page (the legacy plugins and their supervisor). Such a page cannot ask for permission inside Home's frame:
// its supervisor sends the page's own frame to the prompt, which refuses to be framed. So the page starts wherever it
// is opened, as before, and is handed over when it is rewritten on the client plugin.
// THE FAULT THIS HOLDS OFF: the page handing its tab to Home, where its first question for a permission leaves it
// dead.
import assert from "node:assert/strict";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import ts from "typescript";

import { entryAtLoad } from "../../../../entry-at-load.mjs";

const load = (address, framed) => entryAtLoad({ file: fileURLToPath(new URL("../src/main.tsx", import.meta.url)), address, framed, ts });

const starts = (page) => {
    for (const what of ["document.getElementById", "react-dom/client.default.createRoot().render"]) assert.ok(page.started.includes(what), `${what} in ${JSON.stringify(page.started)}`);
};

test("Evaluations, a legacy page: AT ITS OWN ADDRESS, THE TOP OF A TAB, the page starts and the tab goes nowhere", () => {
    for (const own of ["https://evaluations.net.example:8443/", "https://evaluations.net.example:8443/7/2?group=3#proposal"]) {
        const page = load(own, false);
        assert.deepEqual(page.went, []);
        starts(page);
    }
});

test("Evaluations, a legacy page: IN A FRAME it starts too, and the tab goes nowhere", () => {
    const page = load("https://evaluations.net.example:8443/", true);
    assert.deepEqual(page.went, []);
    starts(page);
});
