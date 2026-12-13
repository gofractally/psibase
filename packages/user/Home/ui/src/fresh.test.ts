import { describe, expect, it } from "vitest";

import { type Fetch, type Fresh, FRESH_KEY, LIST_STAMP_ASKED, STAMP_PATH, askListStamp, askSettingsHandle, keepFresh, keptFresh, listHolds, listStampAsked, settingsHold, settingsQuery, withList, withSeen, withSettings, withoutSettings } from "./fresh";

const reply = (body: unknown, block: string | null = "500", ok = true) => ({ ok, headers: { get: (name: string) => (name === "Psibase-Block" ? block : null) }, json: async () => body });

describe("whether the device's copy of the list is still the account's", () => {
    const kept: Fresh = { list: 400, seen: 450 };
    it("holds when the account's last change is not later than the block the copy was read at", () => {
        expect(listHolds(kept, { value: 400, block: 500 })).toBe(true);
        expect(listHolds(kept, { value: 12, block: 450 })).toBe(true);
    });
    it("does not hold for a change after that block: an app added or removed on another device", () => {
        expect(listHolds(kept, { value: 401, block: 500 })).toBe(false);
    });
    it("does not hold for a stamp of 0 (never, or not known), nor for no answer, nor with nothing remembered", () => {
        expect(listHolds(kept, { value: 0, block: 500 })).toBe(false);
        expect(listHolds(kept, undefined)).toBe(false);
        expect(listHolds({ seen: 450 }, { value: 12, block: 500 })).toBe(false);
        expect(listHolds({}, { value: 12, block: 500 })).toBe(false);
    });
    it("a node that is behind what this device has seen is not believed", () => {
        expect(listHolds(kept, { value: 12, block: 449 })).toBe(false);
        // (Nor one that answers from before the copy was read, on a device that remembers no later block.)
        expect(listHolds({ list: 400 }, { value: 12, block: 399 })).toBe(false);
    });
    it("a stamp that is not a whole number of a block is not believed", () => {
        expect(listHolds(kept, { value: 1.5, block: 500 })).toBe(false);
        expect(listHolds(kept, { value: -3, block: 500 })).toBe(false);
        expect(listHolds(kept, { value: Number.NaN, block: 500 })).toBe(false);
    });
});

describe("whether the device's copy of the settings is still the account's file", () => {
    const kept: Fresh = { settings: { handle: "bafkA", block: 400 }, seen: 450 };
    it("holds for the same file", () => {
        expect(settingsHold(kept, { value: "bafkA", block: 500 })).toBe(true);
    });
    it("does not hold for another file: a grant given or withdrawn on another device", () => {
        expect(settingsHold(kept, { value: "bafkB", block: 500 })).toBe(false);
    });
    it("an account with no file: holds while there is still none, not once there is one, and the other way round", () => {
        const none: Fresh = { settings: { handle: "", block: 400 } };
        expect(settingsHold(none, { value: "", block: 500 })).toBe(true);
        expect(settingsHold(none, { value: "bafkA", block: 500 })).toBe(false);
        expect(settingsHold(kept, { value: "", block: 500 })).toBe(false);
    });
    it("does not hold with no answer, with nothing remembered, or from a node that is behind", () => {
        expect(settingsHold(kept, undefined)).toBe(false);
        expect(settingsHold({ seen: 450 }, { value: "bafkA", block: 500 })).toBe(false);
        expect(settingsHold(kept, { value: "bafkA", block: 449 })).toBe(false);
        expect(settingsHold({ settings: { handle: "bafkA", block: 400 } }, { value: "bafkA", block: 399 })).toBe(false);
    });
});

describe("what is remembered", () => {
    it("the latest block seen stays the latest", () => {
        expect(withSeen({}, 7)).toEqual({ seen: 7 });
        expect(withSeen({ seen: 9 }, 7)).toEqual({ seen: 9 });
        expect(withSeen({ seen: 9 }, undefined)).toEqual({ seen: 9 });
        expect(withSeen({ seen: 9 }, 12)).toEqual({ seen: 12 });
    });
    it("the list is remembered with the block the page had seen WHEN IT ASKED, and not at all where it had seen none", () => {
        expect(withList({ seen: 9 }, 8)).toEqual({ seen: 9, list: 8 });
        expect(withList({ seen: 9, list: 8 }, undefined)).toEqual({ seen: 9 });
        expect(withList({ list: 8 }, 0)).toEqual({});
    });
    it("the settings are remembered only when the file was the same before and after the reading, with the earlier block", () => {
        expect(withSettings({}, { value: "bafkA", block: 10 }, { value: "bafkA", block: 14 })).toEqual({ settings: { handle: "bafkA", block: 10 } });
        expect(withSettings({}, { value: "", block: 10 }, { value: "", block: 14 })).toEqual({ settings: { handle: "", block: 10 } });
        // (Written on another device while this one read: what was read is not known to be either file.)
        expect(withSettings({ settings: { handle: "bafkA", block: 3 } }, { value: "bafkA", block: 10 }, { value: "bafkB", block: 14 })).toEqual({});
        expect(withSettings({ settings: { handle: "bafkA", block: 3 } }, undefined, { value: "bafkA", block: 14 })).toEqual({});
        expect(withSettings({ settings: { handle: "bafkA", block: 3 } }, { value: "bafkA", block: 10 }, undefined)).toEqual({});
    });
    it("a change made on this device forgets the settings' file", () => {
        expect(withoutSettings({ list: 4, settings: { handle: "bafkA", block: 3 } })).toEqual({ list: 4 });
    });
    it("is kept by account, and only what is well formed is read back", () => {
        let text: string | null = null;
        text = keepFresh(text, "alice", { list: 4, settings: { handle: "bafkA", block: 3 }, seen: 9 });
        text = keepFresh(text, "bob", { seen: 2 });
        expect(keptFresh(text, "alice")).toEqual({ list: 4, settings: { handle: "bafkA", block: 3 }, seen: 9 });
        expect(keptFresh(text, "bob")).toEqual({ seen: 2 });
        expect(keptFresh(text, "carol")).toEqual({});
        expect(keptFresh("not json", "alice")).toEqual({});
        expect(keptFresh(JSON.stringify({ alice: { list: "4", settings: { handle: 7, block: 3 }, seen: -1 } }), "alice")).toEqual({});
        expect(keptFresh(JSON.stringify({ alice: { settings: { handle: "x".repeat(200), block: 3 } } }), "alice")).toEqual({});
        expect(FRESH_KEY).toBe("home.fresh.v1");
    });
    it("keeps at most twelve accounts", () => {
        let text: string | null = null;
        for (let i = 0; i < 14; i++) text = keepFresh(text, `acct${i}`, { seen: i + 1 });
        expect(Object.keys(JSON.parse(text!))).toHaveLength(12);
        expect(keptFresh(text, "acct0")).toEqual({});
        expect(keptFresh(text, "acct13")).toEqual({ seen: 14 });
    });
});

describe("the two questions", () => {
    it("the settings file's handle: the Files app's own query, with no credential, and the answer's block", async () => {
        const sent: { url: string; init: Parameters<Fetch>[1] }[] = [];
        const fetch: Fetch = async (url, init) => (sent.push({ url, init }), reply({ data: { resolve: { handle: "bafkA" } } }, "777"));
        expect(await askSettingsHandle(fetch, "/proxy/ipfs", "alice", "/apps/home/preferences")).toEqual({ value: "bafkA", block: 777 });
        expect(sent).toEqual([{ url: "/proxy/ipfs/graphql", init: { method: "POST", headers: { "Content-Type": "application/graphql" }, body: '{ resolve(account: "alice", folder: "", path: "/apps/home/preferences") { handle } }', credentials: "omit", cache: "no-store" } }]);
        expect(settingsQuery("alice", "/a")).toBe('{ resolve(account: "alice", folder: "", path: "/a") { handle } }');
    });
    it("no file is an answer; an error, a refusal, a missing block or a malformed answer is not", async () => {
        const ask = (body: unknown, block: string | null = "5", ok = true) => askSettingsHandle(async () => reply(body, block, ok), "/proxy/ipfs", "alice", "/p");
        expect(await ask({ data: { resolve: null } })).toEqual({ value: "", block: 5 });
        expect(await ask({ data: { resolve: { handle: "bafkA" } } }, null)).toBeUndefined();
        expect(await ask({ data: { resolve: { handle: "bafkA" } } }, "5", false)).toBeUndefined();
        expect(await ask({ data: null, errors: [{ message: "x" }] })).toBeUndefined();
        expect(await ask({ data: {} })).toBeUndefined();
        expect(await ask({ data: { resolve: { handle: 7 } } })).toBeUndefined();
        expect(await ask({ data: { resolve: { handle: "" } } })).toBeUndefined();
        expect(await ask({ data: { resolve: { handle: "bafkA" } } }, "five")).toBeUndefined();
        expect(await askSettingsHandle(async () => Promise.reject(new Error("offline")), "/proxy/ipfs", "alice", "/p")).toBeUndefined();
    });
    it("the list's stamp: one request to the store with no credential; while the store has no such query, nothing is had", async () => {
        const sent: string[] = [];
        const fetch: Fetch = async (url, init) => (sent.push(`${init.method} ${url} ${init.credentials}`), reply({ data: { myAppsStamp: 321 } }, "900"));
        expect(await askListStamp(fetch, "/proxy/appstore", "alice")).toEqual({ value: 321, block: 900 });
        expect(sent).toEqual([`GET /proxy/appstore${STAMP_PATH}?account=alice omit`]);
        const ask = (body: unknown, block: string | null = "5", ok = true) => askListStamp(async () => reply(body, block, ok), "/proxy/appstore", "alice");
        expect(await ask({ data: { myAppsStamp: 0 } })).toEqual({ value: 0, block: 5 });
        // (Not found, today.)
        expect(await ask({ error: "not found" }, "5", false)).toBeUndefined();
        expect(await ask({ data: { myAppsStamp: "321" } })).toBeUndefined();
        expect(await ask({ data: { myAppsStamp: -1 } })).toBeUndefined();
        expect(await ask({ data: { myAppsStamp: 321 } }, null)).toBeUndefined();
        expect(await askListStamp(async () => Promise.reject(new Error("offline")), "/proxy/appstore", "alice")).toBeUndefined();
    });
    it("is not asked at all until the store has the query, but for a page that answers it itself (the walk)", () => {
        expect(LIST_STAMP_ASKED).toBe(false);
        expect(listStampAsked({})).toBe(false);
        expect(listStampAsked({ __homeAsksListStamp: "yes" })).toBe(false);
        expect(listStampAsked({ __homeAsksListStamp: true })).toBe(true);
    });
});
