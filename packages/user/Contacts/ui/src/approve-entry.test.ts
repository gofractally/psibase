// THE APPROVAL SHEET'S ENTRY (approve.ts, which approve.html loads), RUN AS THE BROWSER RUNS IT AT LOAD, with a played
// window and the library's own `onlyInHome` (packages/entry-at-load.mjs says what is played and how).
//
// approve.html is the question's sheet: Home shows it, in a frame over the app that asked. It is NOT A PLACE IN THE
// APP: nothing sends a tab to it any more, and opened at the top of a tab it starts nothing and the tab goes to Home
// with the app's FRONT PAGE (gofractally/psibase#2892). No request, no account and nothing after `#` is carried:
// Home would otherwise open the sheet in the app's own frame, for a request nobody is asking, and keep it as the
// app's last place.
// THE FAULT THIS HOLDS OFF: the sheet drawing, asking or making its plugin at the top of a tab; and the sheet's own
// address handed on to Home.
import path from "node:path";
import ts from "typescript";
import { describe, expect, it } from "vitest";

import { entryAtLoad } from "../../../../entry-at-load.mjs";

const load = (address: string, framed: boolean) => entryAtLoad({ file: path.resolve(__dirname, "approve.ts"), address, framed, ts });

describe("Contacts' approval sheet is shown by Home, never at the top of a tab", () => {
    it("AT THE TOP OF A TAB nothing starts, and the tab is handed to Home with the app's front page: no request, no account, nothing after #", () => {
        for (const own of ["/approve.html?request=7&user=alice", "/approve.html", "/approve.html?request=7&user=alice#asked"]) {
            const page = load(`https://contacts.net.example:8443${own}`, false);
            expect(page.started, own).toEqual([]);
            expect(page.went, own).toEqual(["https://home.net.example:8443/@contacts/"]);
        }
    });

    it("on a host with no network above it there is no Home: nothing starts, and the tab stays", () => {
        const page = load("https://localhost:8443/approve.html?request=7", false);
        expect(page.started).toEqual([]);
        expect(page.went).toEqual([]);
    });

    it("IN HOME'S FRAME the tab goes nowhere and the sheet starts: its plugin is made, the sheet's elements are found and the plugin's state is followed", () => {
        const page = load("https://contacts.net.example:8443/approve.html?request=7&user=alice", true);
        expect(page.went).toEqual([]);
        expect(page.started).toEqual(expect.arrayContaining(["@/lib/live.livePlugin", "document.getElementById", "@/lib/live.livePlugin().onState"]));
    });
});
