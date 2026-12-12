import { describe, expect, it } from "vitest";

import { APP, COLUMNS, COMPARE, WAYS, networkOf, titleOf, uncheckedHere, way } from "./ways-core";

const all = (id: Parameters<typeof way>[0]) => [way(id).what, way(id).goodFor, ...way(id).gets, ...way(id).costs].join(" ");

describe("ways to use the network", () => {
    it("names the network", () => {
        expect(titleOf("psinet.example")).toBe("Ways to use psinet.example");
        expect(networkOf("home.psinet.example")).toBe("psinet.example");
        expect(networkOf("localhost")).toBe("localhost");
    });

    it("is three ways, the app in two modes", () => {
        expect(WAYS.map((w) => w.id)).toEqual(["web", "installed", "light", "full"]);
        expect(COLUMNS).toEqual(["web", "installed", "light", "full"]);
        for (const row of COMPARE) expect(Object.keys(row.cells).sort()).toEqual([...COLUMNS].sort());
        expect(new Set(WAYS.map((w) => w.title)).size).toBe(4);
    });

    // WHAT MUST NEVER BE SOFTENED: whose word is taken.
    it("says the web trusts the provider for everything and may lose what the browser keeps", () => {
        expect(all("web")).toMatch(/trust the provider for everything/);
        expect(all("web")).toMatch(/may be lost when the browser clears its cache/);
        expect(all("web")).toMatch(/Nothing to install/);
        expect(way("web").goodFor).toMatch(/Demos and short/);
    });

    it("says the installed web app still trusts the provider and the service worker", () => {
        expect(all("installed")).toMatch(/still trust the provider for everything, and the service worker/);
        // Protected storage is the browser's to grant: never promised.
        expect(all("installed")).toMatch(/when the browser grants/);
        // The owner's order: what it remembers and keeps comes first, the window last.
        expect(way("installed").gets[0]).toMatch(/remembers your settings/);
        expect(way("installed").gets.at(-1)).toMatch(/window of its own/);
        // Offline is said as it is built (README decision 31): the shell opens, the apps do not work.
        expect(all("installed")).toMatch(/Today the apps inside it still need the network/);
    });

    it("does not count sending a transaction to the network against a node of your own", () => {
        expect(way("full").costs.join(" ")).not.toMatch(/transaction/);
    });

    it("says light mode checks content without a service worker, and that queries are a provider's word", () => {
        expect(all("light")).toMatch(/checked against what the network published/);
        expect(all("light")).toMatch(/no service worker/);
        expect(all("light")).toMatch(/Queries are still answered by a provider, on its word/);
        // What is so on this head: only apps in the file store can be checked.
        expect(all("light")).toMatch(/Only an app published in the network's file store can be checked/);
        expect(all("light")).not.toMatch(/private|asks nobody/i);
    });

    it("says full mode asks nobody and what that costs", () => {
        expect(all("full")).toMatch(/asks nobody/);
        expect(all("full")).toMatch(/bandwidth and the disk to keep up/);
    });

    it("promises a verified query answer nowhere but in full mode", () => {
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
        expect(JSON.stringify([APP, WAYS, COMPARE])).not.toMatch(/https?:\/\/[a-z]/);
    });

    it("says when this very page was shown unchecked", () => {
        expect(uncheckedHere({ light: "unverified" })).toBe(true);
        expect(uncheckedHere({ light: "verified" })).toBe(false);
        expect(uncheckedHere({ light: null })).toBe(false);
    });
});
