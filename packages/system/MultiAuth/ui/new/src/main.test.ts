// THE PAGE'S ENTRY (main.ts, which new.html loads), RUN AS THE BROWSER RUNS IT AT LOAD, with a played window and the
// library's own `onlyInHome` (packages/entry-at-load.mjs says what is played and how).
// THE FAULT THIS HOLDS OFF: the "New shared account" page being drawn, with its hooks asked, at auth-multi's own
// address, where an app is not used (gofractally/psibase#2892). (That the hooks' file makes no plugin by being
// loaded, which happens before this entry's first line, is plugin-live.test.ts.)
import path from "node:path";
import ts from "typescript";
import { describe, expect, it } from "vitest";

import { entryAtLoad } from "../../../../../entry-at-load.mjs";

const load = (address: string, framed: boolean) => entryAtLoad({ file: path.resolve(__dirname, "main.ts"), address, framed, ts });

describe("The \"New shared account\" page is used in Home, never at its own address", () => {
    it("AT ITS OWN ADDRESS nothing starts, and the tab is handed to Home with the page open at the same place", () => {
        for (const [own, inHome] of [
            ["https://auth-multi.net.example:8443/new.html", "https://home.net.example:8443/@auth-multi/new.html"],
            ["https://auth-multi.net.example:8443/new.html?from=menu#invites", "https://home.net.example:8443/@auth-multi/new.html?from=menu#invites"],
        ]) {
            const page = load(own, false);
            expect(page.started).toEqual([]);
            expect(page.went).toEqual([inHome]);
        }
    });

    it("IN HOME'S FRAME the tab goes nowhere and the page is drawn", () => {
        const page = load("https://auth-multi.net.example:8443/new.html", true);
        expect(page.went).toEqual([]);
        expect(page.started).toEqual(["document.getElementById", "./page.mount"]);
    });
});
