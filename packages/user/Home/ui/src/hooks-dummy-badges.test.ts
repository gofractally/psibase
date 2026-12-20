// THE DUMMY HOOKS' APPS AND CHAIN (hooks-dummy.ts, hooks.ts `BadgeHooks`): each app's client plugin as its own view
// meets it, and the chain's time, from the sample. What the sample says is held to the form by the pages' own reader.
import { describe, expect, it } from "vitest";

import { readBadge } from "../../../CommonApi/common/packages/common-lib/src/badge";
import type { Live } from "./hooks";
import { SAMPLE_TIME, hooksDummy } from "./hooks-dummy";

const settled = async () => {
    for (let n = 0; n < 4; n++) await Promise.resolve();
};

describe("the chain's time", () => {
    it("is handed inside the call that opens it, from the sample: a number of the sample's own", () => {
        const { hooks } = hooksDummy();
        const items: Live<number>[] = [];
        hooks.chainTime((now) => void items.push(now));
        expect(items).toEqual([{ pending: false, followed: true, data: SAMPLE_TIME }]);
        expect(SAMPLE_TIME).toBe(1_800_000_000);
    });
    it("is handed again when a later block is said, and no more once it is stopped", () => {
        const dummy = hooksDummy();
        const times: (number | undefined)[] = [];
        const stop = dummy.hooks.chainTime((now) => void times.push(now.data));
        dummy.data.chainTime = SAMPLE_TIME + 600;
        dummy.said("chainTime");
        stop();
        dummy.data.chainTime = SAMPLE_TIME + 1200;
        dummy.said("chainTime");
        expect(times).toEqual([SAMPLE_TIME, SAMPLE_TIME + 600]);
    });
});

describe("a node that tells the page of no block, played (`headLost`)", () => {
    /** A page that watches the chain's time: every item it is handed, as "<time> followed" or "<time> as of a moment". */
    const watching = (dummy: ReturnType<typeof hooksDummy>) => {
        const items: string[] = [];
        dummy.hooks.chainTime((now) => void items.push(`${now.data} ${now.followed ? "followed" : "as of a moment"}`));
        return items;
    };
    it("the time is handed as it was last told, not followed; a block reaches nobody by itself", () => {
        const dummy = hooksDummy();
        const items = watching(dummy);
        dummy.headLost(true);
        dummy.data.chainTime = SAMPLE_TIME + 600;
        dummy.said("chainTime");
        expect(items).toEqual([`${SAMPLE_TIME} followed`, `${SAMPLE_TIME} as of a moment`, `${SAMPLE_TIME} as of a moment`]);
    });
    it("FOLLOWED: a moment reads nothing and answers no", async () => {
        const dummy = hooksDummy();
        expect(await dummy.hooks.moment()).toBe(false);
        expect(dummy.headRead).toEqual([]);
    });
    it("A MOMENT reads the node's head by one request, noted with who is signed in: the time is handed as it is now, not followed, and the moment is answered yes", async () => {
        const dummy = hooksDummy();
        const items = watching(dummy);
        dummy.headLost(true);
        dummy.data.chainTime = SAMPLE_TIME + 600;
        expect(await dummy.hooks.moment()).toBe(true);
        expect(dummy.headRead).toEqual(["alice1"]);
        expect(items.at(-1)).toBe(`${SAMPLE_TIME + 600} as of a moment`);
    });
    it("each moment that follows one that was answered makes a request of its own, noted as whoever is signed in then", async () => {
        const dummy = hooksDummy();
        dummy.headLost(true);
        await dummy.hooks.moment();
        dummy.hooks.began("bob22");
        expect(await dummy.hooks.moment()).toBe(true);
        expect(dummy.headRead).toEqual(["alice1", "bob22"]);
    });
    it("the node tells the page of blocks again while the request is under way: the moment is answered no (nobody is to be asked again for it)", async () => {
        const dummy = hooksDummy();
        dummy.headLost(true);
        const read = dummy.hooks.moment();
        dummy.headLost(false);
        expect(await read).toBe(false);
    });
    it("a moment while a request is under way waits for that one: no second request", async () => {
        const dummy = hooksDummy();
        dummy.headLost(true);
        dummy.put("headTime", "waiting");
        void dummy.hooks.moment();
        void dummy.hooks.moment();
        await settled();
        expect(dummy.headRead.length).toBe(1);
    });
    it("a request that fails: nothing is handed, the moment is answered no, and the next moment asks again", async () => {
        const dummy = hooksDummy();
        const items = watching(dummy);
        dummy.headLost(true);
        dummy.data.chainTime = SAMPLE_TIME + 600;
        dummy.put("headTime", { error: "the node did not answer" });
        expect(await dummy.hooks.moment()).toBe(false);
        expect(items.at(-1)).toBe(`${SAMPLE_TIME} as of a moment`);
        dummy.put("headTime", "answered");
        expect(await dummy.hooks.moment()).toBe(true);
        expect(dummy.headRead.length).toBe(2);
    });
    it("a page that starts at such a node was told no time: none is handed until a moment has read one", async () => {
        const dummy = hooksDummy();
        dummy.headLost(true, false);
        const times: (number | undefined)[] = [];
        dummy.hooks.chainTime((now) => void times.push(now.data));
        expect(times).toEqual([undefined]);
        await dummy.hooks.moment();
        expect(times).toEqual([undefined, SAMPLE_TIME]);
    });
    it("a plugin's other value reaches nobody by itself: it is what the plugin answers when it is asked", async () => {
        const dummy = hooksDummy();
        const heard: unknown[] = [];
        dummy.hooks.badgeChannel("ipfs").on("badge_changed", (args) => void heard.push(args));
        dummy.headLost(true);
        dummy.badgeSay("ipfs", { count: 4, notices: [] });
        expect(heard).toEqual([]);
        expect(await dummy.hooks.badgeChannel("ipfs").call("badge")).toEqual({ count: 4, notices: [] });
    });
    it("THE NODE TELLS THE PAGE OF BLOCKS AGAIN: the time is handed as it is now, followed; each plugin says the value it holds where no event of it came, once; and a moment reads nothing", async () => {
        const dummy = hooksDummy();
        const items = watching(dummy);
        const heard: unknown[] = [];
        const others: unknown[] = [];
        dummy.hooks.badgeChannel("ipfs").on("badge_changed", (args) => void heard.push(args));
        dummy.hooks.badgeChannel("chat").on("badge_changed", (args) => void others.push(args));
        dummy.headLost(true);
        dummy.badgeSay("ipfs", { count: 4, notices: [] });
        dummy.data.chainTime = SAMPLE_TIME + 600;
        dummy.headLost(false);
        expect(items.at(-1)).toBe(`${SAMPLE_TIME + 600} followed`);
        expect([heard, others]).toEqual([[{ badge: { count: 4, notices: [] } }], []]);
        // (What is said is a copy: the plugin's own value is not what the page holds.)
        (heard[0] as { badge: { count: number } }).badge.count = 99;
        expect(await dummy.hooks.badgeChannel("ipfs").call("badge")).toEqual({ count: 4, notices: [] });
        dummy.headLost(true);
        dummy.headLost(false);
        expect(heard.length).toBe(1);
        expect(await dummy.hooks.moment()).toBe(false);
        expect(dummy.headRead).toEqual([]);
    });
    it("`reset`: the node tells the page of blocks, as at the start, and no request is noted", async () => {
        const dummy = hooksDummy();
        dummy.headLost(true);
        await dummy.hooks.moment();
        dummy.reset();
        const items = watching(dummy);
        expect(items).toEqual([`${SAMPLE_TIME} followed`]);
        expect(dummy.headRead).toEqual([]);
        expect(await dummy.hooks.moment()).toBe(false);
    });
});

describe("an app's client plugin, as its own view meets it", () => {
    it("answers `badge` with what the sample says the app's badge is: a copy of its own", async () => {
        const dummy = hooksDummy();
        const said = (await dummy.hooks.badgeChannel("tokens").call("badge")) as { count: number; notices: { id: number }[] };
        expect(said).toEqual(dummy.data.badges.tokens);
        said.count = 77;
        said.notices.length = 0;
        expect(await dummy.hooks.badgeChannel("tokens").call("badge")).toEqual({ count: 3, notices: [expect.objectContaining({ id: 41 }), expect.objectContaining({ id: 38 })] });
    });
    it("an app the sample says nothing for has no such method: the ask fails", async () => {
        const { hooks } = hooksDummy();
        await expect(hooks.badgeChannel("contacts").call("badge")).rejects.toThrow();
    });
    it("each ask is noted: of which app, as whom", async () => {
        const dummy = hooksDummy();
        void dummy.hooks.badgeChannel("chat").call("badge");
        dummy.hooks.began("bob22");
        void dummy.hooks.badgeChannel("contacts").call("badge").catch(() => undefined);
        await settled();
        expect(dummy.badgeAsked).toEqual([
            { app: "chat", as: "alice1" },
            { app: "contacts", as: "bob22" },
        ]);
    });
    it("`badgeSay` is the plugin saying another value: whoever follows THAT app is told the whole new value, a copy of its own, and it is what the plugin answers from then on", async () => {
        const dummy = hooksDummy();
        const heard: unknown[] = [];
        const others: unknown[] = [];
        const off = dummy.hooks.badgeChannel("ipfs").on("badge_changed", (args) => void heard.push(args));
        dummy.hooks.badgeChannel("chat").on("badge_changed", (args) => void others.push(args));
        const value = { count: 4, notices: [{ id: 1, title: "a", text: "b", path: "/c", at: SAMPLE_TIME }] };
        dummy.badgeSay("ipfs", value);
        expect(heard).toEqual([{ badge: value }]);
        expect((heard[0] as { badge: unknown }).badge).not.toBe(value);
        expect(others).toEqual([]);
        expect(await dummy.hooks.badgeChannel("ipfs").call("badge")).toEqual(value);
        off();
        dummy.badgeSay("ipfs", { count: 5, notices: [] });
        expect(heard.length).toBe(1);
    });
    it("runs as who is signed in; another account: its session is over, and whoever asked to be is told, until it stops", () => {
        const dummy = hooksDummy();
        const channel = dummy.hooks.badgeChannel("tokens");
        let over = 0;
        const off = channel.onSession(() => over++);
        expect(channel.state()).toEqual({ user: "alice1" });
        dummy.hooks.began("bob22");
        expect([channel.state(), over]).toEqual([{ user: "bob22" }, 1]);
        off();
        dummy.hooks.began("carol3");
        expect(over).toBe(1);
    });
    it("`reset`: the sample's badges again, nothing asked, and every session is over (the plugins say them anew)", async () => {
        const dummy = hooksDummy();
        const channel = dummy.hooks.badgeChannel("ipfs");
        let over = 0;
        channel.onSession(() => over++);
        dummy.badgeSay("ipfs", { count: 9, notices: [] });
        void channel.call("badge");
        dummy.data.chainTime += 600;
        dummy.reset();
        expect([over, dummy.badgeAsked, dummy.data.chainTime]).toEqual([1, [], SAMPLE_TIME]);
        expect(await channel.call("badge")).toEqual({ count: 0, notices: [] });
    });
});

describe("the sample's badges: every state a home screen must draw", () => {
    const read = (app: string, notAfter = SAMPLE_TIME) => readBadge(hooksDummy().data.badges[app], { notAfter });
    const good = (app: string) => {
        const got = read(app);
        if (!got.ok) throw new Error(`${app}: refused (${got.why})`);
        return got;
    };
    it("counts with notices; one count past what an icon writes; one app with nothing waiting; one with a count and nothing to tell", () => {
        expect([good("tokens").badge.count, good("tokens").badge.notices.length, good("mail").badge.count, good("ipfs").badge, good("vserver").badge]).toEqual([3, 2, 1203, { count: 0, notices: [] }, { count: 2, notices: [] }]);
    });
    it("one id past what a page's number holds, said as digits in text and read exactly", () => {
        expect(good("chat").badge.notices.map((notice) => notice.id)).toEqual([9007199254740993n]);
    });
    it("one app whose value is refused: its path would take a press out of the app", () => {
        expect(read("forum")).toEqual({ ok: false, why: "path" });
    });
    it("one app with a notice held back, its count standing, until the chain's time has reached it", () => {
        expect([good("exchange").badge, good("exchange").held]).toEqual([{ count: 1, notices: [] }, 1]);
        const later = read("exchange", SAMPLE_TIME + 600);
        expect(later.ok && [later.badge.notices.map((notice) => notice.title), later.held]).toEqual([["Order filled"], 0]);
    });
    it("the person's own apps at the start: some say a badge, and some have no such method", () => {
        const { data } = hooksDummy();
        expect(data.mine.filter((app) => app in data.badges)).toEqual(["tokens", "chat", "ipfs", "vserver"]);
        expect(data.mine.filter((app) => !(app in data.badges))).toEqual(["contacts", "profiles"]);
    });
});
