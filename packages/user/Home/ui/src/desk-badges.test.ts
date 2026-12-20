// THE APPS' SWITCHES "Badges and alerts" AMONG THE ACCOUNT'S SETTINGS (desk.ts `cleanSettings`): what is taken of them
// from settings read from anywhere (this device's copy, the account's file). The apps are made-up ones.
import { describe, expect, it } from "vitest";

import { followsBadge } from "./badge-core";
import { cleanSettings } from "./desk";

describe("the apps' switches in the account's settings", () => {
    it("are taken as the apps switched off, and nothing else: not a switch that is on, a name that is no app's, or a word that is not off", () => {
        const taken = cleanSettings({ badges: { wallet1: false, talk3: true, "Not An App": false, files7: "off" } });
        expect(taken).toEqual({ badges: { wallet1: false } });
        expect(["wallet1", "talk3", "files7"].map((app) => followsBadge(taken.badges, app))).toEqual([false, true, true]);
    });
    it("a record that switches nothing off is taken as that", () => {
        expect(cleanSettings({ badges: {} })).toEqual({ badges: {} });
    });
    it("what is no record of them is not taken: a list, a word, nothing", () => {
        expect(cleanSettings({ badges: ["wallet1"] })).toEqual({});
        expect(cleanSettings({ badges: "wallet1" })).toEqual({});
        expect(cleanSettings({ badges: null })).toEqual({});
        expect(cleanSettings({})).toEqual({});
    });
});
