// THE PAGE'S ENTRY (main.tsx, which index.html loads), RUN AS THE BROWSER RUNS IT AT LOAD, with a played window and
// the library's own `onlyInHome` (packages/entry-at-load.mjs says what is played and how).
// THE FAULT THIS HOLDS OFF: Mail making its plugin, asking for an account or drawing at its own address, where an app
// is not used (gofractally/psibase#2892); and a handed link losing its place on the way to Home.
import path from "node:path";
import ts from "typescript";
import { describe, expect, it } from "vitest";

import { entryAtLoad } from "../../../../entry-at-load.mjs";

const load = (address: string, framed: boolean) => entryAtLoad({ file: path.resolve(__dirname, "main.tsx"), address, framed, ts });

describe("Mail is used in Home, never at its own address", () => {
    it("AT ITS OWN ADDRESS nothing starts, and the tab is handed to Home with Mail open at the same place", () => {
        for (const [own, inHome] of [
            ["https://mail.net.example:8443/", "https://home.net.example:8443/@mail/"],
            ["https://mail.net.example:8443/?to=bob7#write", "https://home.net.example:8443/@mail/?to=bob7#write"],
        ]) {
            const page = load(own, false);
            expect(page.started).toEqual([]);
            expect(page.went).toEqual([inHome]);
        }
    });

    it("IN HOME'S FRAME the tab goes nowhere and the page starts: its plugin is made and the page is drawn", () => {
        const page = load("https://mail.net.example:8443/", true);
        expect(page.went).toEqual([]);
        expect(page.started).toEqual(expect.arrayContaining(["clientPlugin", "react-dom/client.createRoot().render"]));
    });

    it("the page has no sign-in of its own: started in Home's frame, it asks for no sign-in and leaves for no sign-in page", () => {
        const page = load("https://mail.net.example:8443/", true);
        expect(page.started.filter((what) => /sign|switchTo|ownsTab|supervisor/i.test(what))).toEqual([]);
        expect(page.went).toEqual([]);
    });
});
