// THE APPROVAL SHEET'S ENTRY (approve.ts, which approve.html loads), RUN AS THE BROWSER RUNS IT AT LOAD, with a played
// window and the library's own code for where Home is (packages/entry-at-load.mjs says what is played and how).
// THE FAULT THIS HOLDS OFF: the sheet making its plugin, watching a request, drawing or offering a sign-in at the top
// of a tab at Profile's own address (gofractally/psibase#2892). It is shown by Home, in its window for another app's
// question, and is not a place in Profile: at the top of a tab the tab goes to Home with Profile's front page.
import path from "node:path";
import ts from "typescript";
import { describe, expect, it } from "vitest";

import { entryAtLoad } from "../../../../entry-at-load.mjs";
import { hashedName, kindOf, readableName } from "../../../Tokens/ui/e2e/names.mjs";

/**
 * (The sheet asks the library where Home is: `entryAtLoad` answers that with the library's own code, of the played
 * address. Everything else of the library is played and written down, the watch of where the buttons stand with it.)
 */
const load = (address: string, framed: boolean) => entryAtLoad({ file: path.resolve(__dirname, "approve.ts"), address, framed, ts });
const ID = "0123456789abcdef0123456789abcdef";
/** The account the asking app ran as, as the address carries it: one whose number reads as its name, and one whose number is a hash. */
const NAMES = [readableName("oih"), hashedName("oih")];

describe("Profile's approval sheet is shown by Home, never at the top of a tab", () => {
    it("AT THE TOP OF A TAB nothing starts, and the tab is handed to Home with Profile's front page", () => {
        for (const own of [...NAMES.map((name) => `/approve.html?request=${ID}&user=${name}`), "/approve.html", `/approve.html?request=${ID}#x`]) {
            const page = load(`https://profiles.net.example:8443${own}`, false);
            expect(page.started, own).toEqual([]);
            expect(page.went, own).toEqual(["https://home.net.example:8443/@profiles/"]);
        }
    });

    it("on a host with no network above it there is no Home: nothing starts, and the tab stays", () => {
        const page = load(`https://localhost:8443/approve.html?request=${ID}`, false);
        expect(page.started).toEqual([]);
        expect(page.went).toEqual([]);
    });

    // (The watch of where the buttons stand, gofractally/psibase#2945. Planted, each seen red and restored: a stand-in
    // of the same shape that is always still, in place of the watch: `standing` was not started here; a watch made
    // outside `start`: `standing` was started at the top of a tab, in the two tests above.)
    it("IN HOME'S WINDOW the tab goes nowhere and the sheet starts: its plugin is made, where its buttons stand is watched, the request is watched and the plugin's state is followed", () => {
        for (const name of NAMES) {
            const page = load(`https://profiles.net.example:8443/approve.html?request=${ID}&user=${name}`, true);
            expect(page.went, kindOf(name)).toEqual([]);
            expect(page.started, kindOf(name)).toEqual(expect.arrayContaining(["./plugin-live.livePlugin", "standing", "./plugin-live.watchRequest", "./plugin-live.livePlugin().onState"]));
        }
    });
});
