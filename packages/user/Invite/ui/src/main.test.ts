// THE PAGE'S ENTRY (main.ts, which index.html loads), RUN AS THE BROWSER RUNS IT AT LOAD, with a played window and
// the library's own `onlyInHome` (packages/entry-at-load.mjs says what is played and how).
// THE FAULT THIS HOLDS OFF: the inviter's page making its plugin, drawing or asking at the app's own address, where
// an app is not used (gofractally/psibase#2892).
// (The accept page, `/i/<id>`, is not this entry: it is another document with its own script, accept.ts, for a
// person who has no account yet. It stays at this app's address.)
import path from "node:path";
import ts from "typescript";
import { describe, expect, it } from "vitest";

import { entryAtLoad } from "../../../../entry-at-load.mjs";

const load = (address: string, framed: boolean) => entryAtLoad({ file: path.resolve(__dirname, "main.ts"), address, framed, ts });

describe("The inviter's page is used in Home, never at its own address", () => {
    it("AT ITS OWN ADDRESS nothing starts, and the tab is handed to Home with Invite open at the same place", () => {
        for (const [own, inHome] of [
            ["https://invite.net.example:8443/", "https://home.net.example:8443/@invite/"],
            // (The library writes a bare `?made` as `?made=`: the same query.)
            ["https://invite.net.example:8443/?made#list", "https://home.net.example:8443/@invite/?made=#list"],
        ]) {
            const page = load(own, false);
            expect(page.started).toEqual([]);
            expect(page.went).toEqual([inHome]);
        }
    });

    it("IN HOME'S FRAME the tab goes nowhere and the page starts: its plugin is made, the page's elements are found and the plugin's state is followed", () => {
        const page = load("https://invite.net.example:8443/", true);
        expect(page.went).toEqual([]);
        expect(page.started).toEqual(expect.arrayContaining(["clientPlugin", "document.getElementById", "clientPlugin().onState"]));
    });
});
