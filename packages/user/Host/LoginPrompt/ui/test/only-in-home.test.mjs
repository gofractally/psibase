// THE PAGE'S ENTRY (main.tsx, which index.html loads), RUN AS THE BROWSER RUNS IT AT LOAD, with a played window and
// the library's own `onlyInHome` (packages/entry-at-load.mjs says what is played and how).
// THE FAULT THIS HOLDS OFF: the old prompt's body (choose, import or create an account, with a key typed in)
// drawing and asking the supervisor at `host.<network>`'s own address, where nothing is used
// (gofractally/psibase#2892). It is used only as the frame of the supervisor's prompt page.
import assert from "node:assert/strict";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import ts from "typescript";

import { entryAtLoad } from "../../../../../entry-at-load.mjs";

const load = (address, framed) => entryAtLoad({ file: fileURLToPath(new URL("../src/main.tsx", import.meta.url)), address, framed, ts });

test("The old prompt's body: AT ITS OWN ADDRESS nothing starts, and the tab is handed to Home", () => {
    for (const [own, inHome] of [
        ["https://host.net.example:8443/", "https://home.net.example:8443/@host/"],
        ["https://host.net.example:8443/plugin/web/prompt/connect", "https://home.net.example:8443/@host/plugin/web/prompt/connect"],
        ["https://host.net.example:8443/import?from=menu", "https://home.net.example:8443/@host/import?from=menu"],
    ]) {
        const page = load(own, false);
        assert.deepEqual(page.started, []);
        assert.deepEqual(page.went, [inHome]);
    }
});

test("The old prompt's body: IN THE PROMPT PAGE'S FRAME the tab goes nowhere and the page starts: its queries' client is made and the page is drawn", () => {
    const page = load("https://host.net.example:8443/plugin/web/prompt/connect", true);
    assert.deepEqual(page.went, []);
    assert.deepEqual(page.started, ["new @tanstack/react-query.QueryClient", "document.getElementById", "react-dom/client.createRoot", "react-dom/client.createRoot().render"]);
});
