// THE PAGE'S ENTRY (main.tsx, which index.html loads), RUN AS THE BROWSER RUNS IT AT LOAD, with a played window and
// the library's own `onlyInHome` (packages/entry-at-load.mjs says what is played and how).
// THE FAULT THIS HOLDS OFF: Chat making its plugin, starting its introducer or drawing at its own address, where an
// app is not used (gofractally/psibase#2892); and a handed link to a conversation losing its place on the way to
// Home.
import path from "node:path";
import ts from "typescript";
import { describe, expect, it } from "vitest";

import { entryAtLoad } from "../../../../entry-at-load.mjs";

const load = (address: string, framed: boolean) => entryAtLoad({ file: path.resolve(__dirname, "main.tsx"), address, framed, ts });

describe("Chat is used in Home, never at its own address", () => {
    it("AT ITS OWN ADDRESS nothing starts, and the tab is handed to Home with Chat open at the same place", () => {
        for (const [own, inHome] of [
            ["https://chat.net.example:8443/", "https://home.net.example:8443/@chat/"],
            ["https://chat.net.example:8443/c/alice4-bob7/info?from=mail#last", "https://home.net.example:8443/@chat/c/alice4-bob7/info?from=mail#last"],
            ["https://chat.net.example:8443/new-group", "https://home.net.example:8443/@chat/new-group"],
        ]) {
            const page = load(own, false);
            expect(page.started).toEqual([]);
            expect(page.went).toEqual([inHome]);
        }
    });

    it("IN HOME'S FRAME the tab goes nowhere and the page starts: its plugin, its introducer, its places and its picture", () => {
        const page = load("https://chat.net.example:8443/c/alice4-bob7", true);
        expect(page.went).toEqual([]);
        expect(page.started).toEqual(
            expect.arrayContaining(["clientPlugin", "@/peer.startPeer", "react-router-dom.createBrowserRouter", "dock.onRoute", "react-dom/client.createRoot().render"]),
        );
    });

    it("the page has no sign-in of its own: started in Home's frame, it asks for no sign-in and leaves for no sign-in page", () => {
        const page = load("https://chat.net.example:8443/", true);
        expect(page.started.filter((what) => /sign|switchTo|ownsTab|supervisor/i.test(what))).toEqual([]);
        expect(page.went).toEqual([]);
    });
});
