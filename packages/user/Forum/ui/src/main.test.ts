// THE PAGE'S ENTRY (main.tsx, which index.html loads), RUN AS THE BROWSER RUNS IT AT LOAD, with a played window and
// the library's own `onlyInHome` (packages/entry-at-load.mjs says what is played and how).
// THE FAULT THIS HOLDS OFF: Forum making its plugin, asking who is signed in or drawing at its own address, where an
// app is not used (gofractally/psibase#2892); and a handed link (a permalink, an invitation's secret after `#`)
// losing its place on the way to Home.
import path from "node:path";
import ts from "typescript";
import { describe, expect, it } from "vitest";

import { entryAtLoad } from "../../../../entry-at-load.mjs";

const load = (address: string, framed: boolean) => entryAtLoad({ file: path.resolve(__dirname, "main.tsx"), address, framed, ts });
/** What the entry goes on to do after its first wait (the plugin) is done by then. */
const settled = () => new Promise((done) => setTimeout(done, 0));

describe("Forum is used in Home, never at its own address", () => {
    it("AT ITS OWN ADDRESS nothing starts, and the tab is handed to Home with Forum open at the same place", async () => {
        for (const [own, inHome] of [
            ["https://forum.net.example:8443/", "https://home.net.example:8443/@forum/"],
            ["https://forum.net.example:8443/c/cats/t/12/3?sort=new#p3", "https://home.net.example:8443/@forum/c/cats/t/12/3?sort=new#p3"],
            ["https://forum.net.example:8443/c/cats/join#s3cret", "https://home.net.example:8443/@forum/c/cats/join#s3cret"],
        ]) {
            const page = load(own, false);
            await settled();
            expect(page.started).toEqual([]);
            expect(page.went).toEqual([inHome]);
        }
    });

    it("IN HOME'S FRAME the tab goes nowhere and the page starts: its plugin is asked for and the page is drawn", async () => {
        const page = load("https://forum.net.example:8443/c/cats", true);
        await settled();
        expect(page.went).toEqual([]);
        expect(page.started).toEqual(expect.arrayContaining(["@/plugin.loadPlugin", "react-dom/client.createRoot().render"]));
    });
});
