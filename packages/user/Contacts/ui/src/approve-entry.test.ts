// THE APPROVAL SHEET'S ENTRY (approve.ts, which approve.html loads), RUN AS THE BROWSER RUNS IT AT LOAD, with a played
// window and the library's own `onlyInHome` (packages/entry-at-load.mjs says what is played and how).
//
// approve.html is the question's sheet: Home frames it over the app that asked. Nothing sends a tab to it any more
// (the host's hop to an approval and the library's `proceed` are gone), so opened at the top of a tab it is a page
// at its own address like any other, and is handed to Home (gofractally/psibase#2892).
// THE FAULT THIS HOLDS OFF: the sheet drawing, asking or making its plugin at the app's own address, where an app
// is not used.
import path from "node:path";
import ts from "typescript";
import { describe, expect, it } from "vitest";

import { entryAtLoad } from "../../../../entry-at-load.mjs";

const load = (address: string, framed: boolean) => entryAtLoad({ file: path.resolve(__dirname, "approve.ts"), address, framed, ts });

describe("Contacts' approval sheet is used in Home, never at its own address", () => {
    it("AT ITS OWN ADDRESS, THE TOP OF A TAB, nothing starts, and the tab is handed to Home at the same place, its query and what follows # kept", () => {
        const page = load("https://contacts.net.example:8443/approve.html?request=7&user=alice#asked", false);
        expect(page.started).toEqual([]);
        expect(page.went).toEqual(["https://home.net.example:8443/@contacts/approve.html?request=7&user=alice#asked"]);
    });

    it("IN HOME'S FRAME the tab goes nowhere and the sheet starts: its plugin is made, the sheet's elements are found and the plugin's state is followed", () => {
        const page = load("https://contacts.net.example:8443/approve.html?request=7&user=alice", true);
        expect(page.went).toEqual([]);
        expect(page.started).toEqual(expect.arrayContaining(["@/lib/live.livePlugin", "document.getElementById", "@/lib/live.livePlugin().onState"]));
    });
});
