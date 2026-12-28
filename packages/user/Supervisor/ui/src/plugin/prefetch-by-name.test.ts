// THE LISTS OF PLUGINS EACH APP NEEDED LAST TIME ARE ONE RECORD, READ BY THE APP'S NAME, and the record comes from
// the storage's text (one key of `localStorage`). EVERY NAME IS A NAME LIKE ANY OTHER THERE, also one that every
// object has a member of (`constructor`, `toString`, `hasOwnProperty`, `__proto__`): an app of that name with no
// list kept has an empty one, a list kept for it is read back, what its page needs next is added after it, and
// another app's list stays as it is. A key `__proto__` in the storage's text is an entry like any other: read back
// under its name, and nothing of it is another app's.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

/** What the one question for the current versions of the wanted files was asked: the files of the list that was read. */
const cache = vi.hoisted(() => ({ asked: [] as { service: string; path: string }[][] }));
vi.mock("./file-cache", () => ({
    currentVersions: async (files: { service: string; path: string }[]) => {
        cache.asked.push(files);
        return undefined;
    },
    fileKey: ({ service, path }: { service: string; path: string }) => `${service}${path}`,
    // No file is kept on the device in these rows.
    keepFile: async () => undefined,
    keepsAny: async () => false,
    keptFile: async () => undefined,
}));
vi.mock("../guest-session", () => ({ guestBearerFor: () => undefined }));

/** The storage's key of the record (prefetch.ts). */
const KEY = "psibase.plugin-graph.v1";
/** Four names every object has a member of, and one that none has. */
const NAMES = ["constructor", "toString", "hasOwnProperty", "__proto__", "shop"] as const;

/** The module as a page that has just started has it: no app yet, nothing noted. */
const page = async () => {
    vi.resetModules();
    return import("./prefetch");
};
/** The entries of the record in the storage's text, in the text's order. */
const kept = () => Object.entries(JSON.parse(window.localStorage.getItem(KEY) ?? "{}") as object);
/** What a page of `app` asks for at its start: the files in its one question for their versions, and the services whose maps. */
const startOf = async (app: string) => {
    cache.asked.length = 0;
    const maps: string[] = [];
    (await page()).fetchLastUsed(app, async (service) => void maps.push(service));
    return { files: [...cache.asked], maps };
};

const BOB = { service: "bob", plugin: "plugin" };
const ALICE = { service: "alice", plugin: "plugin" };
const nothing = { files: [[]], maps: [] };
const bobs = { files: [[{ service: "bob", path: "/plugin.wasm" }]], maps: ["bob"] };
const alices = { files: [[{ service: "alice", path: "/plugin.wasm" }]], maps: ["alice"] };

describe("the lists of plugins an app needed last time, read by the app's name", () => {
    beforeEach(() => {
        window.localStorage.clear();
        vi.useFakeTimers();
    });
    afterEach(() => {
        vi.useRealTimers();
    });

    it.each(NAMES)("an app named %s with no list kept: its start asks for nothing", async (app) => {
        // FAULT CAUGHT: the name finds a member every object has, and that is read as the app's list.
        expect(await startOf(app)).toEqual(nothing);
    });

    it.each(NAMES)("an app named %s, where the storage's text is no record: its start asks for nothing", async (app) => {
        window.localStorage.setItem(KEY, "{");
        // FAULT CAUGHT: the record made where the text cannot be read answers the name with a member of its own.
        expect(await startOf(app)).toEqual(nothing);
    });

    it.each(NAMES)("a plugin a page of the app %s needs is kept under the app's name and asked for at its next start; another app's list stays", async (app) => {
        window.localStorage.setItem(KEY, JSON.stringify({ alice: ["alice:plugin"] }));
        const first = await page();
        first.fetchLastUsed(app, async () => null);
        first.notePlugin(BOB);
        vi.advanceTimersByTime(200);
        // FAULT CAUGHT: the list is not kept under the app's name, or the other app's list is lost with the writing.
        expect(kept()).toEqual([
            ["alice", ["alice:plugin"]],
            [app, ["bob:plugin"]],
        ]);
        // FAULT CAUGHT: the list kept is not the one read at the app's next start.
        expect(await startOf(app)).toEqual(bobs);
        // FAULT CAUGHT: another app is given this app's list.
        expect(await startOf("alice")).toEqual(alices);
    });

    it.each(NAMES)("an app named %s with a list kept: a plugin its page needs is added after it, and both are asked for at its next start; another app's list stays", async (app) => {
        window.localStorage.setItem(KEY, JSON.stringify({ alice: ["alice:plugin"], [app]: ["bob:plugin"] }));
        const next = await page();
        next.fetchLastUsed(app, async () => null);
        next.notePlugin(ALICE);
        // (The timer's writing comes before any answer about the kept plugin's file: nothing leaves the list as not had.)
        vi.advanceTimersByTime(200);
        // FAULT CAUGHT: the list kept before is not read at the writing, and what the page needs replaces it; or
        // what the page needs is put before it; or the other app's list is lost with the writing.
        expect(kept()).toEqual([
            ["alice", ["alice:plugin"]],
            [app, ["bob:plugin", "alice:plugin"]],
        ]);
        // FAULT CAUGHT: only one of the list is asked for at the app's next start.
        expect(await startOf(app)).toEqual({ files: [[...bobs.files[0], ...alices.files[0]]], maps: ["bob", "alice"] });
    });

    it("a key `__proto__` in the storage's text is an entry like any other: read back under its name, and nothing of it is another app's", async () => {
        window.localStorage.setItem(KEY, '{"__proto__":["bob:plugin"],"alice":["alice:plugin"]}');
        // FAULT CAUGHT: the entry of that key is left out of the record.
        expect(await startOf("__proto__")).toEqual(bobs);
        window.localStorage.setItem(KEY, '{"__proto__":{"shop":["bob:plugin"]}}');
        // FAULT CAUGHT: what stands under that key is read as every app's (here: as the list of the app `shop`).
        expect(await startOf("shop")).toEqual(nothing);
        // (A page of the app `shop` needs a plugin: the record is written again.)
        const shop = await page();
        shop.fetchLastUsed("shop", async () => null);
        shop.notePlugin(ALICE);
        vi.advanceTimersByTime(200);
        // FAULT CAUGHT: the entry of that key is lost when the record is written again, or its content is added to another app's list.
        expect(kept()).toEqual([
            ["__proto__", { shop: ["bob:plugin"] }],
            ["shop", ["alice:plugin"]],
        ]);
    });
});
