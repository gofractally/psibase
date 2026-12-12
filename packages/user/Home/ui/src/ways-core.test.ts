import { describe, expect, it } from "vitest";

import { LEVEL_NAMES } from "./pwa-core";
import { APP, COLUMNS, COLUMN_NAMES, COMPARE, COMPARE_NOTE, HERE_WEB, INSTALLED_GAINS, MODES, NOT_BUILT, WAYS, hereOf, mode, networkOf, titleOf, uncheckedHere, way } from "./ways-core";

const said = (claims: { what: string; goodFor: string; gets: readonly string[]; costs: readonly string[] }) => [claims.what, claims.goodFor, ...claims.gets, ...claims.costs].join(" ");
const all = (id: "web" | "installed") => said(way(id));
const built = (id: "light" | "full") => said(mode(id).built!);

describe("ways to use the network", () => {
    it("names the network", () => {
        expect(titleOf("psinet.example")).toBe("Ways to use psinet.example");
        expect(networkOf("home.psinet.example")).toBe("psinet.example");
        expect(networkOf("localhost")).toBe("localhost");
    });

    it("is three ways: the web, the installed app, and ONE desktop app in three modes", () => {
        expect(Object.keys(WAYS)).toEqual(["web", "installed"]);
        expect([way("web").title, way("installed").title, APP.title]).toEqual(["Web", "Installed app (PWA)", "Desktop app"]);
        expect(MODES.map((m) => [m.id, m.title])).toEqual([
            ["light", "Light"],
            ["state", "Full State"],
            ["full", "Full Validator"],
        ]);
        expect(APP.what).toMatch(/one program on a computer, in one of three modes/);
        // The mode is a setting of the one program, and HOW IT IS SET TODAY is said: when the program is started.
        expect(APP.what).toMatch(/not a separate install/);
        expect(APP.what).toMatch(/today it is chosen when the program is started/);
    });

    // WHAT IS NOT BUILT IS NEVER SAID AS BUILT.
    it("marks Full State as not built, claims nothing of it as done, and gives no way to start it", () => {
        const state = mode("state");
        expect(state.built).toBeUndefined();
        expect(NOT_BUILT).toBe("Not built into the app yet.");
        // Every sentence of it is in the future: nothing of it runs.
        for (const sentence of state.brief.split(/(?<=[.:]) /).filter((s) => /[a-z]/.test(s))) expect(sentence, sentence).toMatch(/\bwill\b|^Private and fast:$/);
        expect(MODES.filter((m) => !m.built).map((m) => m.id)).toEqual(["state"]);
        // The two the program has are the ones a device can be at, and each says how it is started.
        expect(mode("light").built!.run).toMatch(/--mode light/);
        expect(mode("full").built!.run).toMatch(/--mode full/);
        expect(JSON.stringify(MODES)).not.toMatch(/--mode state/);
    });

    it("has a column only for a level a device can be at, named as the dock names it, and says why Full State has none", () => {
        expect(COLUMNS).toEqual(["web", "installed", "light", "full"]);
        expect(COLUMN_NAMES).toBe(LEVEL_NAMES);
        for (const row of COMPARE) expect(Object.keys(row.cells).sort()).toEqual([...COLUMNS].sort());
        expect(COMPARE_NOTE).toMatch(/Full State has no column: it is not built/);
    });

    // WHAT MUST NEVER BE SOFTENED: whose word is taken.
    it("says the web trusts the provider for everything and may lose what the browser keeps", () => {
        expect(all("web")).toMatch(/trust the provider for everything/);
        expect(all("web")).toMatch(/may be lost when the browser clears its cache/);
        expect(all("web")).toMatch(/Nothing to install/);
        expect(way("web").goodFor).toMatch(/Demos and short/);
        // The sheet's line for somebody on the web says the same two things.
        expect(HERE_WEB).toMatch(/^You are here: Web, a browser tab\./);
        expect(HERE_WEB).toMatch(/may be cleared/);
        expect(HERE_WEB).toMatch(/the provider's word for everything/);
        expect(hereOf("web")).toBe(HERE_WEB);
        expect(hereOf("installed")).toBe("You are here: Installed (PWA).");
    });

    it("says the installed app still trusts the provider and the service worker", () => {
        expect(all("installed")).toMatch(/still trust the provider for everything, and the service worker/);
        // Protected storage is the browser's to grant: never promised.
        expect(all("installed")).toMatch(/when the browser grants/);
        // The owner's order: what it remembers and keeps comes first, the window last.
        expect(way("installed").gets[0]).toMatch(/remembers your settings/);
        expect(way("installed").gets.at(-1)).toMatch(/window of its own/);
        // Offline is said as it is built (README decision 31): the shell opens, the apps do not work.
        expect(all("installed")).toMatch(/Today the apps inside it still need the network/);
    });

    it("the sheet's three gains are the card's first three, in its order, and no stronger", () => {
        expect(INSTALLED_GAINS).toHaveLength(3);
        const card = way("installed").gets;
        expect(INSTALLED_GAINS[0]).toMatch(/^Remembers your settings/);
        expect(card[0]).toMatch(/^It remembers your settings/);
        // Kept safe from the clean-up ONLY where the browser grants it.
        expect(INSTALLED_GAINS[1]).toMatch(/More kept on this device/);
        expect(INSTALLED_GAINS[1]).toMatch(/where the browser grants/);
        expect(card[1]).toMatch(/^More can be kept on the device/);
        // OFFLINE AS IT IS: it opens; the apps inside still need the network. Never "works offline".
        expect(INSTALLED_GAINS[2]).toMatch(/^Opens with no network \(the apps inside still need it today\)$/);
        expect(card[2]).toMatch(/^It opens with no network/);
        expect(JSON.stringify([INSTALLED_GAINS, WAYS])).not.toMatch(/works? offline|work offline|parts work/i);
    });

    it("does not count sending a transaction to the network against a node of your own", () => {
        expect(mode("full").built!.costs.join(" ")).not.toMatch(/transaction/);
    });

    it("says light mode checks content without a service worker, and that queries are a provider's word", () => {
        expect(built("light")).toMatch(/checked against what the network published/);
        expect(built("light")).toMatch(/no service worker/);
        expect(built("light")).toMatch(/Queries are still answered by a provider, on its word/);
        // What is so on this head: only apps in the file store can be checked.
        expect(built("light")).toMatch(/Only an app published in the network's file store can be checked/);
        expect(built("light")).not.toMatch(/private|asks nobody/i);
        // The sheet's line of it: checked, and the same limit on queries; not "every" page (only what is published can be).
        expect(mode("light").brief).toMatch(/checked against the network/);
        expect(mode("light").brief).toMatch(/Queries are still a provider's word/);
        expect(mode("light").brief).not.toMatch(/private|asks nobody|every/i);
    });

    it("says the Full Validator runs every transaction itself, asks nobody, and what that costs", () => {
        expect(built("full")).toMatch(/asks nobody/);
        expect(built("full")).toMatch(/runs every transaction itself/);
        expect(built("full")).toMatch(/bandwidth and the disk to keep up/);
        expect(mode("full").brief).toMatch(/Runs every transaction itself.*takes nobody's word for the state/);
        expect(mode("full").brief).toMatch(/most work for your machine/);
    });

    it("promises a verified query answer nowhere but in the Full Validator", () => {
        const queries = COMPARE.find((row) => row.what === "Answers to queries")!;
        expect([queries.cells.web, queries.cells.installed, queries.cells.light]).toEqual(Array(3).fill("The provider's word"));
        const seen = COMPARE.find((row) => row.what === "Who learns what you look at")!;
        expect(seen.cells.full).toBe("Nobody");
        expect(seen.cells.light).toBe("The provider");
    });

    it("offers no download of the app", () => {
        expect(APP.action).toBe("Build from source");
        expect(APP.path).toBe("rust/node/psibrowser");
        expect(APP.note).toMatch(/no download yet/);
        // The sheet's press says the same: how to build it, with no download; a phone gets a line to read, not a press.
        expect(APP.how).toBe("How to build it");
        expect(APP.noDownload).toMatch(/No download yet: it is built from source/);
        expect(APP.elsewhere.lead).toBe("On a computer.");
        expect(APP.elsewhere.rest("psinet")).toMatch(/Open psinet there for how to build it\. On a phone, the installed app is the way\./);
        expect(JSON.stringify([APP, WAYS, MODES, COMPARE])).not.toMatch(/https?:\/\/[a-z]/);
    });

    it("says when this very page was shown unchecked", () => {
        expect(uncheckedHere({ light: "unverified" })).toBe(true);
        expect(uncheckedHere({ light: "verified" })).toBe(false);
        expect(uncheckedHere({ light: null })).toBe(false);
    });
});
