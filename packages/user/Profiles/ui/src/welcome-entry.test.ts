// THE WELCOME PAGE'S ENTRY (welcome.ts, which welcome.html loads), RUN AS THE BROWSER RUNS IT AT LOAD, with a played
// window and the library's own `onlyInHome` (packages/entry-at-load.mjs says what is played and how).
// THE FAULT THIS HOLDS OFF: the welcome page making its plugin, drawing or asking at the app's own address, where an
// app is not used (gofractally/psibase#2892).
import path from "node:path";
import ts from "typescript";
import { describe, expect, it } from "vitest";

import { entryAtLoad } from "../../../../entry-at-load.mjs";

const load = (address: string, framed: boolean) => entryAtLoad({ file: path.resolve(__dirname, "welcome.ts"), address, framed, ts });

describe("Profile's welcome page is used in Home, never at its own address", () => {
    it("AT ITS OWN ADDRESS nothing starts, and the tab is handed to Home with the welcome page open there", () => {
        const page = load("https://profiles.net.example:8443/welcome.html", false);
        expect(page.started).toEqual([]);
        expect(page.went).toEqual(["https://home.net.example:8443/@profiles/welcome.html"]);
    });

    it("IN HOME'S FRAME the tab goes nowhere and the page starts: its plugin is made, its elements are found, the profile is watched and the plugin's state is followed", () => {
        const page = load("https://profiles.net.example:8443/welcome.html", true);
        expect(page.went).toEqual([]);
        expect(page.started).toEqual(expect.arrayContaining(["./plugin-live.livePlugin", "document.getElementById", "./plugin-live.watchMine", "./plugin-live.livePlugin().onState"]));
    });
});
