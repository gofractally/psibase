// THE PAGE'S ENTRY (main.tsx, which index.html and approve.html both load), RUN AS THE BROWSER RUNS IT AT LOAD, with
// a played window and the library's own `onlyInHome` (packages/entry-at-load.mjs says what is played and how; the
// page's own routes, ./lib/routes.ts, are the real ones).
// THE FAULT THIS HOLDS OFF: the Networks page, or the approval sheet (which nothing sends a tab to any more),
// drawing, asking or making its plugin at the app's own address, where an app is not used (gofractally/psibase#2892).
import path from "node:path";
import ts from "typescript";
import { describe, expect, it } from "vitest";

import * as routes from "@/lib/routes";

import { entryAtLoad } from "../../../../entry-at-load.mjs";

const load = (address: string, framed: boolean) => entryAtLoad({ file: path.resolve(__dirname, "main.tsx"), address, framed, ts, real: { "@/lib/routes": routes } });
const STARTED = ["clientPlugin", "react-dom/client.createRoot().render"];

describe("Networks is used in Home, never at its own address", () => {
    it("AT ITS OWN ADDRESS nothing starts, and the tab is handed to Home with the app open at the same place", () => {
        for (const [own, inHome] of [
            ["https://relay.net.example:8443/", "https://home.net.example:8443/@relay/"],
            ["https://relay.net.example:8443/network/other?x=1#here", "https://home.net.example:8443/@relay/network/other?x=1#here"],
            ["https://relay.net.example:8443/add?address=other.example", "https://home.net.example:8443/@relay/add?address=other.example"],
        ]) {
            const page = load(own, false);
            expect(page.started).toEqual([]);
            expect(page.went).toEqual([inHome]);
        }
    });

    it("IN HOME'S FRAME the tab goes nowhere and the page starts: its plugin is made and the page is drawn", () => {
        const page = load("https://relay.net.example:8443/", true);
        expect(page.went).toEqual([]);
        expect(page.started).toEqual(expect.arrayContaining(STARTED));
    });
});

// (The sheet is not a place in the app: at the top of a tab the tab goes to Home with the app's FRONT PAGE, and no
// request, account or fragment is carried. Home would otherwise open the sheet in the app's own frame, for a request
// nobody is asking, and keep it as the app's last place.)
describe("the approval sheet (approve.html) is shown by Home, never at the top of a tab", () => {
    it("AT THE TOP OF A TAB nothing starts, and the tab is handed to Home with the app's front page: no request, no account, nothing after #", () => {
        for (const own of ["/approve.html?request=7&user=alice", "/approve.html", "/approve.html?request=7&user=alice#asked"]) {
            const page = load(`https://relay.net.example:8443${own}`, false);
            expect(page.started, own).toEqual([]);
            expect(page.went, own).toEqual(["https://home.net.example:8443/@relay/"]);
        }
    });

    it("on a host with no network above it there is no Home: nothing starts, and the tab stays", () => {
        const page = load("https://localhost:8443/approve.html?request=7", false);
        expect(page.started).toEqual([]);
        expect(page.went).toEqual([]);
    });

    it("IN HOME'S FRAME the tab goes nowhere and the sheet starts: its plugin is made and the sheet is drawn", () => {
        const page = load("https://relay.net.example:8443/approve.html?request=7&user=alice", true);
        expect(page.went).toEqual([]);
        expect(page.started).toEqual(expect.arrayContaining(STARTED));
    });
});
