// THE PAGE'S ENTRY (main.tsx, which index.html loads), RUN AS THE BROWSER RUNS IT AT LOAD, with a played window
// (packages/entry-at-load.mjs says what is played and how).
//
// A TEMPORARY EXCEPTION to "an app is used in Home, never at its own address" (gofractally/psibase#2892): this is a
// LEGACY page (the legacy plugins and their supervisor). Such a page cannot ask for permission inside Home's frame:
// its supervisor sends the page's own frame to the prompt, which refuses to be framed. So the page starts wherever it
// is opened, as before, and is handed over when it is rewritten on the client plugin.
// THE FAULT THIS HOLDS OFF: the page handing its tab to Home, where its first question for a permission leaves it
// dead.
import path from "node:path";
import ts from "typescript";
import { describe, expect, it } from "vitest";

import { entryAtLoad } from "../../../../entry-at-load.mjs";

const load = (address: string, framed: boolean) => entryAtLoad({ file: path.resolve(__dirname, "main.tsx"), address, framed, ts });

describe("Config is a legacy page: it starts wherever it is opened", () => {
    it("AT ITS OWN ADDRESS, THE TOP OF A TAB, the page starts and the tab goes nowhere", () => {
        for (const own of ["https://config.net.example:8443/", "https://config.net.example:8443/packages?filter=installed#list"]) {
            const page = load(own, false);
            expect(page.went).toEqual([]);
            expect(page.started).toEqual(expect.arrayContaining(["document.getElementById", "react-dom/client.createRoot().render"]));
        }
    });

    it("IN A FRAME it starts too, and the tab goes nowhere", () => {
        const page = load("https://config.net.example:8443/", true);
        expect(page.went).toEqual([]);
        expect(page.started).toEqual(expect.arrayContaining(["document.getElementById", "react-dom/client.createRoot().render"]));
    });
});
