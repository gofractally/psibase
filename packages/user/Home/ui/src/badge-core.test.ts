// THE APPS' BADGES, the part with no page and no plugin (badge-core.ts): how a count is written, a folder's sum, how
// long ago a notice is by the chain's time, which notices were not seen, and what a device keeps.
import { describe, expect, it } from "vitest";

import { COUNT_MOST, MARKS_MOST, type Marks, SWITCHES_MOST, agoOf, badgeTurned, countOn, countText, followedOf, followsBadge, marksOf, switchesOf, unseenOf, withMarks } from "./badge-core";

describe("a count as an icon carries it", () => {
    it("none, and anything that is no whole number above none, is nothing drawn", () => {
        expect([0, -1, -3, 1.5, Number.NaN, Number.POSITIVE_INFINITY, 2 ** 60].map(countText)).toEqual(["", "", "", "", "", "", ""]);
    });
    it("up to 999 the number as it is", () => {
        expect([1, 9, 12, 100, 998, 999].map(countText)).toEqual(["1", "9", "12", "100", "998", "999"]);
    });
    it("beyond 999 it is written 999+, whatever it is", () => {
        expect(COUNT_MOST).toBe(999);
        expect([1000, 1203, 0xffff_ffff].map(countText)).toEqual(["999+", "999+", "999+"]);
    });
});

describe("the count on an item of the home screen", () => {
    const counts = { wallet1: 3, letters2: 1203, talk3: 0, odd4: -2, half5: 1.5 };
    it("an app's is its own; an app that says none has none", () => {
        expect([countOn("wallet1", counts), countOn("letters2", counts), countOn("talk3", counts), countOn("nobody6", counts)]).toEqual([3, 1203, 0, 0]);
    });
    it("what is no whole number above none counts as none", () => {
        expect([countOn("odd4", counts), countOn("half5", counts), countOn("constructor", counts), countOn("toString", {})]).toEqual([0, 0, 0, 0]);
    });
    it("A FOLDER'S IS THE SUM of its apps', the ones that say none adding nothing", () => {
        expect(countOn({ apps: ["wallet1", "letters2", "talk3", "nobody6", "odd4"] }, counts)).toBe(1206);
        expect(countOn({ apps: ["talk3", "nobody6"] }, counts)).toBe(0);
        expect(countOn({ apps: [] }, counts)).toBe(0);
    });
});

describe("how long ago, by the chain's time", () => {
    const NOW = 1_800_000_000;
    const ago = (seconds: number) => agoOf(NOW - seconds, NOW);
    it("under a minute: now", () => {
        expect([0, 1, 59].map(ago)).toEqual(["now", "now", "now"]);
    });
    it("whole minutes under an hour", () => {
        expect([60, 119, 120, 3599].map(ago)).toEqual(["1m", "1m", "2m", "59m"]);
    });
    it("whole hours under a day", () => {
        expect([3600, 7199, 7200, 86399].map(ago)).toEqual(["1h", "1h", "2h", "23h"]);
    });
    it("whole days from then on", () => {
        expect([86400, 3 * 86400 + 7200, 400 * 86400].map(ago)).toEqual(["1d", "3d", "400d"]);
    });
    it("a time that is not behind the chain's is now, never a number below none", () => {
        expect([agoOf(NOW + 600, NOW), agoOf(NOW, Number.NaN)]).toEqual(["now", "now"]);
    });
});

describe("which notices were not seen", () => {
    const notices = [{ id: 41n }, { id: 38n }, { id: 7n }];
    it("with no mark, all of them", () => {
        expect(unseenOf(notices, undefined)).toBe(3);
    });
    it("with a mark, those above it", () => {
        expect([unseenOf(notices, 7n), unseenOf(notices, 38n), unseenOf(notices, 40n), unseenOf(notices, 41n), unseenOf(notices, 0n)]).toEqual([2, 1, 1, 0, 3]);
    });
    it("an id is held exactly where a page's number would not hold it", () => {
        expect(unseenOf([{ id: 9007199254740993n }, { id: 9007199254740992n }], 9007199254740992n)).toBe(1);
    });
});

describe("what a device keeps: the marks, for one account on one chain", () => {
    const isApp = (name: string) => /^[a-z][a-z0-9-]*$/.test(name);
    const mine = new Map<string, Marks>([
        ["wallet1", { shown: 41n, seen: 38n }],
        ["talk3", { shown: 18446744073709551615n, seen: 9007199254740993n }],
        ["files7", { shown: -1n }],
        ["post8", { seen: 0n }],
    ]);
    it("what was kept is read back exactly, each mark a whole number of 64 bits", () => {
        const text = withMarks(null, "chain-a", "655189426984452096", mine);
        expect(marksOf(text, "chain-a", "655189426984452096", isApp)).toEqual(mine);
    });
    it("the text is a record by chain, by the account's number, by app, each mark in digits", () => {
        expect(JSON.parse(withMarks(null, "chain-a", "17", new Map([["wallet1", { shown: 41n, seen: 38n }]])))).toEqual({ "chain-a": { "17": { wallet1: { shown: "41", seen: "38" } } } });
    });
    it("ANOTHER ACCOUNT, AND ANOTHER CHAIN, HAS ITS OWN: nothing of one is read for another", () => {
        const text = withMarks(null, "chain-a", "17", mine);
        expect([marksOf(text, "chain-a", "18", isApp).size, marksOf(text, "chain-b", "17", isApp).size, marksOf(text, "chain-a", "17", isApp).size]).toEqual([0, 0, 4]);
    });
    it("keeping one account's leaves every other account's and chain's as it was", () => {
        let text = withMarks(null, "chain-a", "17", new Map([["wallet1", { seen: 5n }]]));
        text = withMarks(text, "chain-a", "18", new Map([["talk3", { seen: 6n }]]));
        text = withMarks(text, "chain-b", "17", new Map([["files7", { seen: 7n }]]));
        text = withMarks(text, "chain-a", "17", new Map([["wallet1", { seen: 9n }]]));
        expect(JSON.parse(text)).toEqual({ "chain-a": { "17": { wallet1: { seen: "9" } }, "18": { talk3: { seen: "6" } } }, "chain-b": { "17": { files7: { seen: "7" } } } });
    });
    it("an account's marks are these and no others: an app that is not among them is kept no longer, and with none left nothing is", () => {
        const text = withMarks(null, "chain-a", "17", mine);
        expect(JSON.parse(withMarks(text, "chain-a", "17", new Map([["post8", { seen: 2n }]])))).toEqual({ "chain-a": { "17": { post8: { seen: "2" } } } });
        expect(JSON.parse(withMarks(text, "chain-a", "17", new Map()))).toEqual({});
    });
    it("what is not in the form is left out, and the app then counts as never read", () => {
        const kept = {
            "chain-a": {
                "17": {
                    wallet1: { shown: "41", seen: "38" },
                    // (A number where digits in text belong, text that is no number, a number past 64 bits, one below what a mark can be.)
                    talk3: { shown: 41, seen: "soon" },
                    files7: { shown: "18446744073709551616", seen: "-2" },
                    // (A seen mark below every id says nothing: nobody has seen a notice that never was.)
                    post8: { shown: "7", seen: "-1" },
                    "NOT AN APP": { shown: "1", seen: "1" },
                    list9: ["1", "1"],
                    zero0: { shown: "007", seen: "0" },
                },
            },
        };
        expect(marksOf(JSON.stringify(kept), "chain-a", "17", isApp)).toEqual(
            new Map<string, Marks>([
                ["wallet1", { shown: 41n, seen: 38n }],
                ["post8", { shown: 7n }],
                ["zero0", { seen: 0n }],
            ]),
        );
    });
    it("a text that is no record at all keeps nothing, and is written over", () => {
        for (const text of [null, "", "not json", "[1,2]", "7", '"text"', '{"chain-a":[]}', '{"chain-a":{"17":"x"}}']) expect(marksOf(text, "chain-a", "17", isApp).size).toBe(0);
        expect(JSON.parse(withMarks("not json", "chain-a", "17", new Map([["wallet1", { seen: 5n }]])))).toEqual({ "chain-a": { "17": { wallet1: { seen: "5" } } } });
    });
    it("no more apps than the most are read or kept for one account", () => {
        expect(MARKS_MOST).toBe(512);
        const many = new Map<string, Marks>(Array.from({ length: MARKS_MOST + 5 }, (_, n) => [`app${n}`, { seen: BigInt(n) }]));
        const text = withMarks(null, "chain-a", "17", many);
        expect(Object.keys(JSON.parse(text)["chain-a"]["17"]).length).toBe(MARKS_MOST);
        const over = JSON.stringify({ "chain-a": { "17": Object.fromEntries([...many].map(([app, { seen }]) => [app, { seen: String(seen) }])) } });
        expect(marksOf(over, "chain-a", "17", isApp).size).toBe(MARKS_MOST);
    });
});

describe("the switch of each app", () => {
    const isApp = (name: string) => /^[a-z][a-z0-9-]*$/.test(name);
    it("an app that is not named is followed: every app is on from the start", () => {
        expect(followsBadge(undefined, "wallet1")).toBe(true);
        expect(followsBadge({}, "wallet1")).toBe(true);
        expect(followsBadge({ chat2: false }, "wallet1")).toBe(true);
        // (A name every object has is an app's name like any other.)
        expect(followsBadge({}, "constructor")).toBe(true);
    });
    it("an app that was switched off is not followed, and only that app", () => {
        expect(followsBadge({ chat2: false }, "chat2")).toBe(false);
        expect(followedOf(["wallet1", "chat2", "mail3"], { chat2: false })).toEqual(["wallet1", "mail3"]);
        expect(followedOf(["mail3", "wallet1"], undefined)).toEqual(["mail3", "wallet1"]);
    });
    it("turned off, an app has its one entry; turned on again it has none; every other app's is as it was", () => {
        const off = badgeTurned({ chat2: false }, "wallet1", false);
        expect(off).toEqual({ chat2: false, wallet1: false });
        expect(badgeTurned(off, "chat2", true)).toEqual({ wallet1: false });
        expect(badgeTurned(undefined, "wallet1", true)).toEqual({});
        expect(badgeTurned(undefined, "wallet1", false)).toEqual({ wallet1: false });
        // (Turned off twice is off once; and what was handed in is not changed.)
        expect(badgeTurned(off, "wallet1", false)).toEqual({ chat2: false, wallet1: false });
        expect(off).toEqual({ chat2: false, wallet1: false });
    });
    it("taken from where they are kept: the apps switched off and nothing else", () => {
        expect(switchesOf({ chat2: false, wallet1: true, mail3: "no", "Not An App": false, files4: false }, isApp)).toEqual({ chat2: false, files4: false });
        for (const kept of [undefined, null, "chat2", 7, ["chat2"], true]) expect(switchesOf(kept, isApp)).toEqual({});
    });
    it("no more apps are taken than the most", () => {
        const many = Object.fromEntries(Array.from({ length: SWITCHES_MOST + 40 }, (_, n) => [`app${n}`, false]));
        const taken = Object.keys(switchesOf(many, isApp));
        expect(taken.length).toBe(SWITCHES_MOST);
        expect(taken[0]).toBe("app0");
    });
});
