// THE APPROVAL SHEET'S ENTRY (approve.ts, which approve.html loads), RUN AS THE BROWSER RUNS IT AT LOAD, with a played
// window and the library's own `onlyInHome` (packages/entry-at-load.mjs says what is played and how).
//
// approve.html is the question's sheet: the dock frames it, and the host sends a top-level page to it. Unlike the
// app's page it is NOT handed to Home at the top of a tab (gofractally/psibase#2892: whether it answers there at all
// is the host's to decide, in one place).
// THE FAULT THIS HOLDS OFF: the sheet leaving for Home, where it would open in the app's place with no word of who
// asked, and the question the person was sent to answer never being put.
import path from "node:path";
import ts from "typescript";
import { describe, expect, it } from "vitest";

import { entryAtLoad } from "../../../../entry-at-load.mjs";

const load = (framed: boolean) => entryAtLoad({ file: path.resolve(__dirname, "approve.ts"), address: "https://contacts.net.example:8443/approve.html?request=7&user=alice", framed, ts });

describe("Contacts' approval sheet is the question's sheet, wherever it is opened", () => {
    it("AT THE TOP OF A TAB it starts and the tab goes nowhere: its plugin is made, the sheet's elements are found and the plugin's state is followed", () => {
        const page = load(false);
        expect(page.went).toEqual([]);
        expect(page.started).toEqual(expect.arrayContaining(["@/lib/live.livePlugin", "document.getElementById", "@/lib/live.livePlugin().onState"]));
    });

    it("IN THE DOCK'S FRAME it starts too", () => {
        const page = load(true);
        expect(page.went).toEqual([]);
        expect(page.started).toEqual(expect.arrayContaining(["@/lib/live.livePlugin", "document.getElementById", "@/lib/live.livePlugin().onState"]));
    });
});
