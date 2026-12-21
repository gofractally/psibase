// THE APPS' BADGES THROUGH THE LIVE HOOKS (hooks-live.ts), under the keeper (badges.ts), with the Carrier played: that
// the hooks ask and hear through the dock's one door, the dock's OWN plugin for the chain's time and each app's for its
// badge; that while the time is not known no app is asked and nothing is shown; and that an event's record reaches
// whoever follows.
//
// The door is the dock's way to the plugins as the test answers it (carry.ts `ask`, `on`). What the supervisor says of
// the host behind a channel is said to the hooks as the page says it (`hostRuns`, `hostState`). The node's head, where
// it is read by a request, is the test's own answer (the hooks' second part: in a page, `/common/tapos/head`).
//
// EVERY TEST IS PLAYED TWICE: signed in under a name whose number reads back as the name, and under one whose number
// is a hash (Tokens e2e/names.mjs).
import { afterEach, describe, expect, it, vi } from "vitest";

import { hashedName, readableName } from "../../../Tokens/ui/e2e/names.mjs";
import { badges, keptMarks } from "./badges";
import { DOCK } from "./carry";
import type { Door } from "./hooks";
import { hooksLive } from "./hooks-live";

const T = 1_800_000_000;
const APPS = ["wallet1", "talk3"];
const SAYS = (): Record<string, unknown> => ({
    wallet1: { count: 3, notices: [{ id: 41, title: "title 41", text: "text 41", path: "/at/41", at: T - 20 }] },
    talk3: { count: 12, notices: [] },
});

/** THE CARRIER, PLAYED: each question waits until the test answers it; `tells` is a plugin's event, with the block the host says it is of and its record. */
const carrier = () => {
    const asked: string[] = [];
    const waiting: { app: string; answer(value: unknown): void }[] = [];
    const heard = new Map<string, ((block: number | undefined, record: unknown) => void)[]>();
    const nothing = () => () => undefined;
    const no = () => Promise.resolve({ ok: false, why: "no-answer" });
    const way = {
        ask: (app: string, method: string) =>
            new Promise((answer) => {
                asked.push(`${app} ${method}`);
                waiting.push({ app, answer });
            }),
        on: (app: string, event: string, handler: (block: number | undefined, record: unknown) => void) => void heard.set(`${app} ${event}`, [...(heard.get(`${app} ${event}`) ?? []), handler]),
        listen: () => undefined,
        live: nothing,
        backgroundHeard: nothing,
        backgroundAnswer: no,
        backgroundList: nothing,
        backgroundSet: no,
        signedHeard: nothing,
        signedAnswer: no,
        signedList: nothing,
        signedSet: no,
        signedMissed: () => new Promise(() => undefined),
        signedTold: no,
    } as unknown as Door;
    return {
        way,
        asked,
        /** Each question that waits is answered: the time by the dock's own plugin, its badge by an app's. */
        answerAll(time: unknown) {
            for (const one of waiting.splice(0)) one.answer(one.app === DOCK ? time : structuredClone(SAYS()[one.app]));
        },
        tells: (app: string, event: string, record: unknown) => (heard.get(`${app} ${event}`) ?? []).forEach((handler) => handler(7, record)),
    };
};
const settled = async () => {
    for (let n = 0; n < 8; n++) await Promise.resolve();
};
const storeOf = () => {
    const texts = new Map<string, string>();
    return { getItem: (key: string) => texts.get(key) ?? null, setItem: (key: string, value: string) => void texts.set(key, value) };
};

for (const [kind, draw] of [
    ["readable", readableName],
    ["hashed", hashedName],
] as const) {
    describe(`the apps' badges through the live hooks, signed in under a ${kind} name`, () => {
        const ME = draw("hlb");
        /** Home's page: its hooks on the played Carrier, `ME` signed in, the keeper following the apps; the dock's own host live, each app's host running as `ME`. */
        const page = () => {
            const played = carrier();
            /** Each request of the node's head: answered by the test with the head's time, in seconds. */
            const heads: ((seconds: number) => void)[] = [];
            const hooks = hooksLive(
                () => new Promise(() => undefined),
                () => new Promise<number>((answer) => void heads.push(answer)),
            );
            hooks.connect(played.way);
            hooks.began(ME);
            const keeper = badges({ channel: hooks.badgeChannel, chainTime: hooks.chainTime, moment: hooks.moment, kept: keptMarks(storeOf(), "net.example"), origin: (app) => `https://${app}.net.example` });
            keeper.follow(ME, APPS);
            hooks.hostRuns(DOCK, ME, false, true);
            for (const app of APPS) hooks.hostRuns(app, ME, false, true);
            return { ...played, hooks, keeper, heads };
        };
        const shown = (keeper: ReturnType<typeof badges>) => [keeper.counts(), keeper.unseen(), keeper.rows().map((row) => `${row.app} ${row.id}`)];

        it("THE CHAIN'S TIME NOT KNOWN: the dock's own plugin is asked for it through the door, no app is asked for its badge, and there is no count, no number by the bell and no alert", async () => {
            const { asked, keeper, answerAll } = page();
            expect(asked).toEqual([`${DOCK} chain_time`]);
            answerAll(null);
            await settled();
            expect(asked).toEqual([`${DOCK} chain_time`]);
            expect(shown(keeper)).toEqual([{}, 0, []]);
            expect(keeper.known()).toBe(false);
        });
        it("KNOWN: each app the person added is asked for its badge through the door, once, and its count, the number by the bell and its alerts are shown", async () => {
            const { asked, keeper, answerAll } = page();
            answerAll(T);
            await settled();
            expect(asked.slice(1).sort()).toEqual(["talk3 badge", "wallet1 badge"]);
            answerAll(T);
            await settled();
            expect(shown(keeper)).toEqual([{ wallet1: 3, talk3: 12 }, 1, ["wallet1 41"]]);
            expect(keeper.known()).toBe(true);
        });
        it("a plugin's event reaches whoever follows it WITH ITS RECORD: the time by the dock's own, a badge by its app's", async () => {
            const { asked, keeper, answerAll, tells } = page();
            answerAll(null);
            await settled();
            tells(DOCK, "chain_time_changed", { time: T });
            answerAll(null);
            await settled();
            expect(keeper.known()).toBe(true);
            tells("talk3", "badge_changed", { badge: { count: 13, notices: [] } });
            expect(keeper.counts()).toEqual({ wallet1: 3, talk3: 13 });
            expect(asked.length).toBe(3);
        });
        it("A NODE AT ITS LIMIT: the dock's own host says it is not live, said to the hooks as the supervisor says it; the head is read by one request for the page's start, and only then is each app asked, through the door; what is shown is not live", async () => {
            const { asked, hooks, keeper, answerAll, heads } = page();
            hooks.hostState(DOCK, "live", 1);
            answerAll(null);
            await settled();
            expect(heads.length).toBe(0);
            hooks.hostState(DOCK, "not live", 1);
            expect(heads.length).toBe(1);
            expect(asked).toEqual([`${DOCK} chain_time`]);
            heads[0](T);
            await settled();
            expect(asked.slice(1).sort()).toEqual(["talk3 badge", "wallet1 badge"]);
            answerAll(null);
            await settled();
            expect(shown(keeper)).toEqual([{ wallet1: 3, talk3: 12 }, 1, ["wallet1 41"]]);
            expect(keeper.notLive()).toBe(true);
            // (An app brought forward: one more request, then each app once more.)
            keeper.moment();
            expect(heads.length).toBe(2);
            heads[1](T + 60);
            await settled();
            expect(asked.slice(1).sort()).toEqual(["talk3 badge", "talk3 badge", "wallet1 badge", "wallet1 badge"]);
        });
        it("another app's host says it is not live: the chain's time is followed as before", async () => {
            const { hooks, keeper, answerAll, heads } = page();
            hooks.hostState(DOCK, "live", 1);
            answerAll(T);
            await settled();
            answerAll(T);
            await settled();
            hooks.hostState("talk3", "live", 1);
            hooks.hostState("talk3", "not live", 1);
            keeper.moment();
            await settled();
            expect(keeper.notLive()).toBe(false);
            expect(heads.length).toBe(0);
        });

        /** Home's page with NOTHING handed in for the node's head: the hooks' own request, which the test answers as the node (`says`: what its `/common/tapos/head` answers; none: it answers 503). The dock's own host was connected, its plugin was told no block, and a moment waits. */
        const atNode = async (says?: unknown) => {
            const requests: unknown[][] = [];
            vi.stubGlobal("fetch", (...how: unknown[]) => {
                requests.push(how);
                return Promise.resolve(says === undefined ? { ok: false, status: 503, json: () => Promise.reject(new Error("no body")) } : { ok: true, status: 200, json: () => Promise.resolve(says) });
            });
            const played = carrier();
            const hooks = hooksLive(() => new Promise(() => undefined));
            hooks.connect(played.way);
            hooks.began(ME);
            const told: unknown[] = [];
            hooks.chainTime((item) => void told.push(item));
            hooks.hostRuns(DOCK, ME, false, true);
            hooks.hostState(DOCK, "live", 1);
            played.answerAll(null);
            await settled();
            const read = hooks.moment();
            return { hooks, requests, told, read };
        };
        afterEach(() => vi.unstubAllGlobals());
        it("WITH NOTHING HANDED IN FOR IT, THE HEAD IS READ BY ONE ORDINARY REQUEST OF THE NODE: `/common/tapos/head` at Home's own origin, never answered from a cache; its time is the head block's own, in whole seconds as the tree's one reader says them", async () => {
            // (The head as a node says it: a time with a part of a second, which is rounded down; and a block's number, which is no time.)
            const { hooks, requests, told, read } = await atNode({ refBlockIndex: 7, refBlockSuffix: 3141592653, blockNum: 135, time: "2027-01-15T08:00:00.500Z" });
            // (While the host is connected nothing is requested.)
            expect(requests).toEqual([]);
            hooks.hostState(DOCK, "not live", 1);
            expect(requests).toEqual([["/common/tapos/head", { cache: "no-store" }]]);
            expect(await read).toBe(true);
            expect(told).toEqual([{ pending: false, followed: false, data: T }]);
            expect(requests.length).toBe(1);
        });
        it("a node that does not say its head: nothing is known by the request, the moment is answered no, and nothing is requested again for it", async () => {
            const { hooks, requests, told, read } = await atNode();
            hooks.hostState(DOCK, "not live", 1);
            expect(await read).toBe(false);
            await settled();
            expect(told).toEqual([]);
            expect(requests.length).toBe(1);
        });
        it("a head whose time is no time: nothing is known by it", async () => {
            const { hooks, requests, told, read } = await atNode({ refBlockIndex: 7, refBlockSuffix: 3141592653, blockNum: 135, time: "1800000000" });
            hooks.hostState(DOCK, "not live", 1);
            expect(await read).toBe(false);
            expect(told).toEqual([]);
            expect(requests.length).toBe(1);
        });
    });
}
