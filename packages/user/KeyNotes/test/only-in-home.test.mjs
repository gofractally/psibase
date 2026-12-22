// THE PAGE'S ENTRY (notes.js, which index.html loads), RUN AS THE BROWSER RUNS IT AT LOAD, with a played window and
// the library's own `onlyInHome` (packages/entry-at-load.mjs says what is played and how).
// THE FAULT THIS HOLDS OFF: this page drawing, asking or making its plugin at the app's own address, where an app
// is not used (gofractally/psibase#2892).
import assert from "node:assert/strict";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

import { entryAtLoad } from "../../../entry-at-load.mjs";

const load = (address, framed) => entryAtLoad({ file: fileURLToPath(new URL("../site/notes.js", import.meta.url)), address, framed });

test("Key notes: AT ITS OWN ADDRESS nothing starts, and the tab is handed to Home with the app open at the same place", () => {
    for (const [own, inHome] of [
        ["https://notes-x.net.example:8443/", "https://home.net.example:8443/@notes-x/"],
        ["https://notes-x.net.example:8443/?to=bob#read", "https://home.net.example:8443/@notes-x/?to=bob#read"],
    ]) {
        const page = load(own, false);
        assert.deepEqual(page.started, []);
        assert.deepEqual(page.went, [inHome]);
    }
});

test("Key notes: IN HOME'S FRAME the tab goes nowhere and the page starts: its plugin is made, the page's elements are found and the plugin's state is followed", () => {
    const page = load("https://notes-x.net.example:8443/", true);
    assert.deepEqual(page.went, []);
    for (const what of ["clientPlugin", "document.getElementById", "clientPlugin().onState"]) assert.ok(page.started.includes(what), `${what} in ${JSON.stringify(page.started)}`);
});
