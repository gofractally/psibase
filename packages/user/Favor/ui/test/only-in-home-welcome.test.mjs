// THE PAGE'S ENTRY (welcome.ts, which welcome.html loads), RUN AS THE BROWSER RUNS IT AT LOAD, with a played window and
// the library's own `onlyInHome` (packages/entry-at-load.mjs says what is played and how).
// THE FAULT THIS HOLDS OFF: this page drawing, asking or making its plugin at the app's own address, where an app
// is not used (gofractally/psibase#2892).
import assert from "node:assert/strict";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import ts from "typescript";

import { entryAtLoad } from "../../../../entry-at-load.mjs";

const load = (address, framed) => entryAtLoad({ file: fileURLToPath(new URL("../src/welcome.ts", import.meta.url)), address, framed, ts });

test("Favor's welcome page: AT ITS OWN ADDRESS nothing starts, and the tab is handed to Home with the app open at the same place", () => {
    for (const [own, inHome] of [
        ["https://favor.net.example:8443/welcome.html?inviter=alice&invite=7", "https://home.net.example:8443/@favor/welcome.html?inviter=alice&invite=7"],
    ]) {
        const page = load(own, false);
        assert.deepEqual(page.started, []);
        assert.deepEqual(page.went, [inHome]);
    }
});

test("Favor's welcome page: IN HOME'S FRAME the tab goes nowhere and the page starts: its plugin is made, the page's elements are found and the plugin's state is followed", () => {
    const page = load("https://favor.net.example:8443/welcome.html?inviter=alice&invite=7", true);
    assert.deepEqual(page.went, []);
    for (const what of ["clientPlugin", "document.getElementById", "clientPlugin().onState"]) assert.ok(page.started.includes(what), `${what} in ${JSON.stringify(page.started)}`);
});
