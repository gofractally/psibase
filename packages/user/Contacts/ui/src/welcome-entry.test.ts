// THE PAGE'S ENTRY (welcome.ts, which welcome.html loads), RUN AS THE BROWSER RUNS IT AT LOAD, with a played window and
// the library's own `onlyInHome` (packages/entry-at-load.mjs says what is played and how).
// THE FAULT THIS HOLDS OFF: this page drawing, asking or making its plugin at the app's own address, where an app
// is not used (gofractally/psibase#2892).
import path from "node:path";
import ts from "typescript";
import { describe, expect, it } from "vitest";

import { entryAtLoad } from "../../../../entry-at-load.mjs";

const load = (address: string, framed: boolean) => entryAtLoad({ file: path.resolve(__dirname, "welcome.ts"), address, framed, ts });

describe("Contacts' welcome page is used in Home, never at its own address", () => {
    it("AT ITS OWN ADDRESS nothing starts, and the tab is handed to Home with the app open at the same place", () => {
        for (const [own, inHome] of [
            ["https://contacts.net.example:8443/welcome.html?inviter=alice&invite=7", "https://home.net.example:8443/@contacts/welcome.html?inviter=alice&invite=7"],
        ]) {
            const page = load(own, false);
            expect(page.started).toEqual([]);
            expect(page.went).toEqual([inHome]);
        }
    });

    it("IN HOME'S FRAME the tab goes nowhere and the page starts: its plugin is made, the page's elements are found and the plugin's state is followed", () => {
        const page = load("https://contacts.net.example:8443/welcome.html?inviter=alice&invite=7", true);
        expect(page.went).toEqual([]);
        expect(page.started).toEqual(expect.arrayContaining(["@/lib/live.livePlugin", "document.getElementById", "@/lib/live.livePlugin().onState"]));
    });
});
