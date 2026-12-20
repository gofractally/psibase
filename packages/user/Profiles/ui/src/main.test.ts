// THE PAGE'S ENTRY (main.ts, which index.html loads), RUN AS THE BROWSER RUNS IT AT LOAD, with a played window and
// the library's own `onlyInHome` (packages/entry-at-load.mjs says what is played and how).
// THE FAULT THIS HOLDS OFF: the Profile page being drawn, with its hooks asked, at the app's own address, where an
// app is not used (gofractally/psibase#2892). (That the hooks' file makes no plugin by being loaded, which happens
// before this entry's first line, is plugin-live.test.ts.)
import path from "node:path";
import ts from "typescript";
import { describe, expect, it } from "vitest";

import { entryAtLoad } from "../../../../entry-at-load.mjs";

const load = (address: string, framed: boolean) => entryAtLoad({ file: path.resolve(__dirname, "main.ts"), address, framed, ts });

describe("Profile is used in Home, never at its own address", () => {
    it("AT ITS OWN ADDRESS nothing starts, and the tab is handed to Home with Profile open at the same place", () => {
        for (const [own, inHome] of [
            ["https://profiles.net.example:8443/", "https://home.net.example:8443/@profiles/"],
            ["https://profiles.net.example:8443/?ask=chat#apps", "https://home.net.example:8443/@profiles/?ask=chat#apps"],
        ]) {
            const page = load(own, false);
            expect(page.started).toEqual([]);
            expect(page.went).toEqual([inHome]);
        }
    });

    it("IN HOME'S FRAME the tab goes nowhere and the page is drawn", () => {
        const page = load("https://profiles.net.example:8443/", true);
        expect(page.went).toEqual([]);
        expect(page.started).toEqual(["./page.mount"]);
    });
});
