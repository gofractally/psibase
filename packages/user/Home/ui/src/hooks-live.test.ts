// THE LIVE HOOKS (hooks-live.ts), with the supervisor's answers given by the test: what each value asks of which
// app's plugin (the questions the dock's page asked before it had hooks, word for word; for a value its plugin
// answers live, the one query that is opened), what it makes of the answer, when it asks again (another account),
// what it hands on of a plugin's event, and what the person's presses come back as.
import fs from "fs";
import path from "path";
import { afterEach, describe, expect, it, vi } from "vitest";

import { loadSchema, prepareArtifact } from "../../../../../external/psio/js/src/index";
import { type PqlResponse, loadPrepared } from "../../../../../external/psio/js/src/pql-prepared";
import { accountNumber } from "../../../../shared-ui/lib/account-codec";
import type { LiveItem } from "./carry";
import type { BackgroundActed, BackgroundAsked, BackgroundOver, BackgroundRow, BackgroundSaid, Door, ErasedSaid, HomeHooks, Live, Profile, SignedAsked, SignedElsewhere, SignedLine, SignedMissed, SignedOver, SignedSaid, Watch } from "./hooks";
import { STORE_PAGE, type Queries, hooksLive } from "./hooks-live";
import { ownProfile } from "./own-picture";
import { PREPARED } from "./prepared";
import accountNamesQuery from "./queries/accounts/account-names.graphql";
import authServicesQuery from "./queries/accounts/auth-services.graphql";
import providerQuery from "./queries/profiles/provider.graphql";
import { COULD_NOT_ASK, SESSION_ENDED } from "./roles-core";
import { NO_LONGER_ASKED, asked as firstOf } from "./watch";

type Asked = [app: string, method: string, args: unknown];
/** A live query the hooks opened: of which app, its bytes, the hands that answer and end it, and whether the hooks let go of it. */
type Opened = { app: string; query: Uint8Array; onItem: (item: LiveItem) => void; onEnd: (reason?: string) => void; stopped: boolean };
/** The dock's way to the plugins, as the test answers it: what was asked, what is listened for, the live queries opened, and the hand that tells a plugin's event. */
const door = () => {
    const asked: Asked[] = [];
    /** What was said to be A PRESS OF THE PERSON (`intent`): the same three. */
    const pressed: Asked[] = [];
    const listened: string[] = [];
    const lives: Opened[] = [];
    const heard = new Map<string, ((block: number | undefined, record: unknown) => void)[]>();
    let answer: (...asked: Asked) => unknown = () => null;
    const background = {
        hearers: [] as Parameters<Door["backgroundHeard"]>[0][],
        sent: [] as object[],
        says: { ok: true } as BackgroundSaid,
        lists: [] as { onSaid: Parameters<Door["backgroundList"]>[0]; stopped: boolean }[],
    };
    const signed = {
        hearers: [] as Parameters<Door["signedHeard"]>[0][],
        sent: [] as object[],
        says: { ok: true } as SignedSaid,
        lists: [] as { onSaid: Parameters<Door["signedList"]>[0]; stopped: boolean }[],
        /** Each time the frame was asked what the person was not told of: the way to answer it. */
        missed: [] as ((said: SignedMissed) => void)[],
    };
    const erase = { asked: [] as ((taken: boolean) => void)[], sent: [] as ((said: ErasedSaid) => void)[] };
    const way: Door = {
        ask: (app, method, args) => {
            asked.push([app, method, args]);
            return new Promise((resolve) => resolve(answer(app, method, args)));
        },
        intent: (app, method, args) => {
            pressed.push([app, method, args]);
            return new Promise((resolve) => resolve(answer(app, method, args)));
        },
        on: (app, event, handler) => void heard.set(`${app} ${event}`, [...(heard.get(`${app} ${event}`) ?? []), handler]),
        listen: (app) => void listened.push(app),
        live: (app, query, onItem, onEnd) => {
            const one: Opened = { app, query, onItem, onEnd, stopped: false };
            lives.push(one);
            return () => void (one.stopped = true);
        },
        // BACKGROUND TRANSACTIONS, as the supervisor's frame is asked and heard (carry.ts): who hears, what was sent of an
        // answer or a switch (answered by `background.says`), and each live list that was opened.
        backgroundHeard: (onEvent) => {
            background.hearers.push(onEvent);
            return () => void background.hearers.splice(background.hearers.indexOf(onEvent), 1);
        },
        backgroundAnswer: (of, answer, shown_ms) => {
            background.sent.push({ did: "answer", of, answer, shown_ms });
            return Promise.resolve(background.says);
        },
        backgroundSet: (app, on) => {
            background.sent.push({ did: "set", app, on });
            return Promise.resolve(background.says);
        },
        backgroundList: (onSaid) => {
            const one = { onSaid, stopped: false };
            background.lists.push(one);
            return () => void (one.stopped = true);
        },
        // THE RECORD OF WHAT THIS BROWSER SENT, as the supervisor's frame is asked and heard of who may read it: the same.
        signedHeard: (onEvent) => {
            signed.hearers.push(onEvent);
            return () => void signed.hearers.splice(signed.hearers.indexOf(onEvent), 1);
        },
        signedAnswer: (of, answer, shown_ms) => {
            signed.sent.push({ did: "answer", of, answer, shown_ms });
            return Promise.resolve(signed.says);
        },
        signedSet: (app, allowed, shown_ms) => {
            signed.sent.push({ did: "set", app, allowed, shown_ms });
            return Promise.resolve(signed.says);
        },
        signedList: (onSaid) => {
            const one = { onSaid, stopped: false };
            signed.lists.push(one);
            return () => void (one.stopped = true);
        },
        signedMissed: () => new Promise((said) => void signed.missed.push(said)),
        signedTold: (ids) => {
            signed.sent.push({ did: "told", ids: [...ids] });
            return Promise.resolve(signed.says);
        },
        // ERASING WHAT THIS BROWSER KEPT, as the supervisor's frame is asked for it: each asking of whether it takes the
        // word (the way to say so), and each word sent (the way to answer it).
        eraseTaken: (then) => void erase.asked.push(then),
        eraseKept: () => new Promise((said) => void erase.sent.push(said)),
    };
    return {
        way,
        asked,
        pressed,
        listened,
        lives,
        heard,
        background,
        signed,
        erase,
        answers: (with_: typeof answer) => void (answer = with_),
        tells: (app: string, event: string, block?: number) => (heard.get(`${app} ${event}`) ?? []).forEach((handler) => handler(block, undefined)),
    };
};
/** Live hooks on such a door, for "alice1", their live queries there as soon as they are fetched (`queries`: with a test's own reading of a live query's answers). */
const made = (queries: Queries = PREPARED) => {
    const plugins = door();
    const hooks = hooksLive(() => Promise.resolve(queries));
    hooks.connect(plugins.way);
    hooks.began("alice1");
    return { hooks, ...plugins };
};
/** A watch opened, and everything it is handed. */
const watching = <T>(watch: Watch<T>) => {
    const items: Live<T>[] = [];
    return { items, stop: watch((now) => void items.push(now)) };
};
const turn = async () => {
    for (let i = 0; i < 8; ++i) await Promise.resolve();
};
const answered = <T>(data: T) => ({ pending: false, followed: false, data });
const KEY = { account: "bob22", app: "chat", now: "b071 5c2e 9d10 44fa" };
const BYTES = new Uint8Array([0, 0xff, 0x80]);

/** EVERYTHING WATCHED THAT IS STILL ASKED FOR BY A QUESTION: how it is opened, and the questions the dock's page put for it before (main.ts, peer.ts, roles-hooks.ts at ab1e3d97a6). */
const WATCHED: [name: string, open: (hooks: HomeHooks) => Watch<unknown>, asks: Asked[]][] = [
    ["changedKeys", (h) => h.changedKeys, [["key-roots", "changed_keys", undefined]]],
    ["rolesOf", (h) => h.rolesOf("alice1"), [["roles", "roles_of", { who: "alice1" }]]],
    ["settingsFile", (h) => h.settingsFile, [["home", "settings_read", undefined]]],
];
/** What is read once, and what the person does (`PRESSED`: those, by name): the same. */
const PRESSED = ["adoptKey", "dismissKey", "writeSettings"];
const CALLED: [name: string, call: (hooks: HomeHooks) => Promise<unknown>, asks: Asked][] = [
    ["claimants", (h) => h.claimants("files.example"), ["hosts", "claimants", { domain: "files.example" }]],
    ["myHosts", (h) => h.myHosts(), ["hosts", "hosts_of", { account: "" }]],
    ["adoptKey", (h) => h.adoptKey({ ...KEY, was: "3f9a 11c0 7e52 a8d4", answer: true } as typeof KEY), ["key-roots", "adopt_key", KEY]],
    ["dismissKey", (h) => h.dismissKey({ ...KEY, was: "3f9a 11c0 7e52 a8d4", answer: true } as typeof KEY), ["key-roots", "dismiss_key", KEY]],
    ["writeSettings", (h) => h.writeSettings(BYTES), ["home", "settings_write", { bytes: "00ff80" }]],
];

afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
});

describe("what the live hooks ask: the questions the dock's page asked before, of the same app's plugin", () => {
    it.each(WATCHED)("%s, when it is opened: a question, and not said to be a press", (_name, open, asks) => {
        const { hooks, asked, pressed } = made();
        watching(open(hooks));
        expect(asked).toEqual(asks);
        expect(pressed).toEqual([]);
    });
    // WHICH OF THEM A PRESS OF THE PERSON IS BEHIND (Supervisor DOCK-APPS.md, section 14): only what the person does
    // in the dock's own UI is said so (`Door.intent`); what is read is a question (`Door.ask`), which on the dock's
    // channel to an app's plugin only reads.
    it.each(CALLED.filter(([name]) => !PRESSED.includes(name)))("%s, when it is called: a question, and not said to be a press", async (_name, call, asks) => {
        const { hooks, asked, pressed } = made();
        await call(hooks);
        expect(asked).toEqual([asks]);
        expect(pressed).toEqual([]);
    });
    it.each(CALLED.filter(([name]) => PRESSED.includes(name)))("%s, when the person does it: said to be a press, and no question", async (_name, call, asks) => {
        const { hooks, asked, pressed } = made();
        await call(hooks);
        expect(pressed).toEqual([asks]);
        expect(asked).toEqual([]);
    });
    it("the number in those questions is the one the page had: a store page of 24", () => {
        expect(STORE_PAGE).toBe(24);
    });
    it("a change of members is listened for at the auth service's own plugin: its channel is kept open, and nothing is asked", () => {
        const { hooks, asked, listened, heard } = made();
        watching(hooks.members("auth-multi"));
        expect([asked, listened, [...heard.keys()]]).toEqual([[], ["auth-multi"], ["auth-multi roles_members_changed"]]);
    });
    it("before the dock has its supervisor nothing can be asked, and that is what the watch says; it is asked once there is one", async () => {
        const hooks = hooksLive();
        const keys = watching(hooks.changedKeys);
        await turn();
        expect(keys.items.map((item) => [item.data, item.error?.reason])).toEqual([[undefined, "no supervisor yet"]]);
        await expect(hooks.myHosts()).rejects.toThrow("no supervisor yet");
        expect(await hooks.writeSettings(BYTES)).toEqual({ state: "refused", refused: "no supervisor yet" });
        const plugins = door();
        plugins.answers(() => ({ keys: [], more: true, full: [] }));
        hooks.connect(plugins.way);
        hooks.began("alice1");
        await turn();
        expect(plugins.asked).toEqual([["key-roots", "changed_keys", undefined]]);
        expect(keys.items.slice(1).map((item) => item.data?.more)).toEqual([undefined, true]);
    });
});

describe("the dock's hooks ask no app but the ones it names", () => {
    /** EVERYTHING ANSWERED LIVE BY A PLUGIN'S ONE QUERY, and the one channel kept open for a plugin's events: each used once. */
    const LIVELY: [name: string, use: (hooks: HomeHooks) => unknown][] = [
        ["apps", (h) => watching(h.apps("", ""))],
        ["featured", (h) => watching(h.featured)],
        ["app", (h) => watching(h.app("chat"))],
        ["categories", (h) => void h.categories()],
        ["provider", (h) => watching(h.provider("bob22"))],
        ["profile", (h) => watching(h.profile("alice1"))],
        ["authServices", (h) => watching(h.authServices(["alice1", "bob22"]))],
        ["accountNames", (h) => watching(h.accountNames([accountNumber("abcdefghijklmnopqrstuvwx")]))],
        // (The auth service is the one handed in: the registry's rows name it, the dock does not.)
        ["members", (h) => watching(h.members("auth-multi"))],
    ];
    /** WHAT GOES TO THE SUPERVISOR'S OWN FRAME, and to no app's plugin (carry.ts): each used once. */
    const OF_THE_FRAME: [name: string, use: (hooks: HomeHooks) => unknown][] = [
        ["backgroundAsks", (h) => h.backgroundAsks(() => undefined)],
        ["backgroundActs", (h) => h.backgroundActs(() => undefined)],
        ["backgroundAnswer", (h) => h.backgroundAnswer({ session: 4, ask: 1 }, "allow", 1500)],
        ["backgroundSet", (h) => h.backgroundSet("exchange", false)],
        ["backgroundList", (h) => h.backgroundList(() => undefined)],
        ["signedAsks", (h) => h.signedAsks(() => undefined)],
        ["signedElsewhere", (h) => h.signedElsewhere(() => undefined)],
        ["signedAnswer", (h) => h.signedAnswer({ session: 4, ask: 1 }, "allow", 1500)],
        ["signedSet", (h) => h.signedSet("activity", true, 2100)],
        ["signedList", (h) => h.signedList(() => undefined)],
        ["signedMissed", (h) => void h.signedMissed()],
        ["signedTold", (h) => h.signedTold(["cd".repeat(32)])],
        ["eraseTaken", (h) => h.eraseTaken(() => undefined)],
        ["eraseKept", (h) => void h.eraseKept()],
    ];
    /** What the dock's page tells its hooks (`made` does both): the way to the plugins, and who is signed in. */
    const TOLD = ["connect", "began"];
    it("EVERY HOOK THERE IS has its row in a table of this file: none can ask where no test looks", () => {
        const { hooks } = made();
        expect(Object.keys(hooks).sort()).toEqual([...WATCHED, ...CALLED, ...LIVELY, ...OF_THE_FRAME].map(([name]) => name).concat(TOLD).sort());
    });
    it("WITH EVERY ONE OF THEM USED, the plugins that were asked, pressed, listened to or opened a live query of are the dock's own, the store's, profiles', accounts', the key directory's, the hosts registry's, the role registry's, and the auth service handed in; no other", async () => {
        const { hooks, asked, pressed, listened, lives, heard } = made();
        for (const [, open] of WATCHED) watching(open(hooks));
        for (const [, use] of [...LIVELY, ...OF_THE_FRAME]) void use(hooks);
        for (const [, call] of CALLED) await call(hooks);
        await turn();
        const apps = [...asked, ...pressed].map(([app]) => app).concat(listened, lives.map((one) => one.app), [...heard.keys()].map((key) => key.split(" ")[0]));
        expect([...new Set(apps)].sort()).toEqual(["accounts", "appstore", "auth-multi", "home", "hosts", "key-roots", "profiles", "roles"]);
    });
    it("OF THE ACCOUNTS PLUGIN THE DOCK ONLY READS: with every hook used it is opened live queries of, and it is not asked by a call, not said a press to, and not listened to", async () => {
        const { hooks, asked, pressed, listened, lives, heard } = made();
        for (const [, open] of WATCHED) watching(open(hooks));
        for (const [, use] of [...LIVELY, ...OF_THE_FRAME]) void use(hooks);
        for (const [, call] of CALLED) await call(hooks);
        await turn();
        const ofAccounts = (apps: string[]) => apps.filter((app) => app === "accounts").length;
        expect({
            live: ofAccounts(lives.map((one) => one.app)),
            asked: ofAccounts(asked.map(([app]) => app)),
            pressed: ofAccounts(pressed.map(([app]) => app)),
            listened: ofAccounts(listened.concat([...heard.keys()].map((key) => key.split(" ")[0]))),
        }).toEqual({ live: 2, asked: 0, pressed: 0, listened: 0 });
    });
});

describe("what the live hooks make of a plugin's answer", () => {
    /** The first thing a watch is handed, with the plugin answering `said` to everything. */
    const first = async <T>(open: (hooks: HomeHooks) => Watch<T>, said: unknown | ((...asked: Asked) => unknown)) => {
        const { hooks, answers } = made();
        answers(typeof said === "function" ? (said as (...asked: Asked) => unknown) : () => said);
        const { items } = watching(open(hooks));
        await turn();
        return items[0];
    };
    it("the keys that changed: only what is a key's row (an account, an app or none, two fingerprints), at most 128; `answer` only for an app's key", async () => {
        const good = { account: "bob22", app: "chat", was: "3f9a 11c0 7e52 a8d4", now: "b071 5c2e 9d10 44fa", answer: true };
        const said = {
            keys: [good, { ...good, app: "", answer: true }, { ...good, account: "Not A Name" }, { ...good, app: "NOT" }, { ...good, was: "3f9a11c07e52a8d4" }, { ...good, now: "zzzz 5c2e 9d10 44fa" }, { ...good, answer: "yes", extra: 1 }, null],
            more: true,
            full: ["chat", "NOT AN APP", 7, "mail"],
        };
        expect(await first((h) => h.changedKeys, said)).toEqual(answered({ keys: [good, { ...good, app: "", answer: false }, { ...good, answer: false }], more: true, full: ["chat", "mail"] }));
        const many = await first((h) => h.changedKeys, { keys: Array.from({ length: 130 }, () => good), full: Array.from({ length: 20 }, () => "chat"), more: "yes" });
        expect([many.data?.keys.length, many.data?.full.length, many.data?.more]).toEqual([128, 16, false]);
        expect((await first((h) => h.changedKeys, null)).data).toEqual({ keys: [], more: false, full: [] });
    });
    it("the keys that changed, BY THE TREE'S RULES FOR A NAME: an account of 24 characters (digits first, hyphens between) and an app of 24 are rows; 25 of either, an app that starts with a digit, a name that ends in a hyphen are none", async () => {
        const good = { account: "bob22", app: "chat", was: "3f9a 11c0 7e52 a8d4", now: "b071 5c2e 9d10 44fa", answer: false };
        const [account24, app24] = ["9a-" + "b".repeat(21), "a" + "b".repeat(23)];
        const said = {
            keys: [{ ...good, account: account24 }, { ...good, app: app24 }, { ...good, account: "b".repeat(25) }, { ...good, app: "a".repeat(25) }, { ...good, app: "9chat" }, { ...good, account: "bob-" }, { ...good, app: "chat-" }],
            more: false,
            full: [app24, "a".repeat(25), "9chat", "chat-", "chat"],
        };
        const read = await first((h) => h.changedKeys, said);
        expect([read.data?.keys.map((key) => [key.account, key.app]), read.data?.full]).toEqual([[[account24, "chat"], ["bob22", app24]], [app24, "chat"]]);
    });
    it("the accounts one may act as: the registry's rows of that account; what is no list could not be asked, and is never 'none'", async () => {
        const rows = [{ account: "bakery5", auth_service: "auth-multi", level: "approve", waiting: 2 }, { account: "till9", auth_service: "auth-delg", level: "approve", via: "bakery5" }];
        expect((await first((h) => h.rolesOf("alice1"), rows)).data?.map((role) => [role.account, role.authService, role.waiting])).toEqual([["bakery5", "auth-multi", 2]]);
        expect((await first((h) => h.rolesOf("alice1"), [])).data).toEqual([]);
        const none = await first((h) => h.rolesOf("alice1"), null);
        expect([none.data, none.error?.reason.startsWith(COULD_NOT_ASK)]).toEqual([undefined, true]);
    });
    it("the settings file: its bytes, from the text the plugin writes them as (capitals or not); none where it answers none; what is not bytes is a failure", async () => {
        expect(await first((h) => h.settingsFile, "00FF80c3")).toEqual(answered(new Uint8Array([0, 0xff, 0x80, 0xc3])));
        expect((await first((h) => h.settingsFile, "")).data).toEqual(new Uint8Array(0));
        for (const none of [null, undefined, 7]) expect((await first((h) => h.settingsFile, none)).data).toBeNull();
        for (const not of ["0", "zz", "00 ff"]) expect((await first((h) => h.settingsFile, not)).error?.reason, not).toBe("not bytes");
    });
    it("THE KEYS THAT CHANGED ARE ASKED WITHOUT THE DOCK'S LIVE QUERIES: none is fetched for them, and no live query is opened; the dock's live queries are these eight", async () => {
        let fetched = 0;
        const plugins = door();
        plugins.answers(() => ({ keys: [], more: true, full: [] }));
        const hooks = hooksLive(() => (fetched++, Promise.reject(new Error("not fetched"))));
        hooks.connect(plugins.way);
        hooks.began("alice1");
        const keys = watching(hooks.changedKeys);
        await turn();
        expect([keys.items, fetched, plugins.lives.length, Object.keys(PREPARED).sort()]).toEqual([[answered({ keys: [], more: true, full: [] })], 0, 0, ["accountNames", "app", "apps", "authServices", "categories", "featured", "profile", "provider"]]);
    });
    it("what is read once: the accounts of a host's registry", async () => {
        const { hooks, answers } = made();
        answers(() => ["files4", "files4", "alice1"]);
        expect([await hooks.claimants("files.example"), await hooks.myHosts()]).toEqual([["files4", "alice1"], ["files4", "alice1"]]);
        answers(() => ["files4", "Not A Name"]);
        expect([await hooks.claimants("files.example"), await hooks.myHosts()]).toEqual([[], []]);
        answers(() => {
            throw new Error("no answer");
        });
        await expect(hooks.claimants("files.example")).rejects.toThrow("no answer");
    });
    it("A QUESTION THAT FAILED is said with the plugin's own words and nothing is asked again by itself; `retry` asks again, and the answer is handed to the same watch", async () => {
        vi.useFakeTimers();
        const { hooks, asked, answers } = made();
        answers(() => {
            throw new Error("the vault is locked");
        });
        const keys = watching(hooks.changedKeys);
        await turn();
        expect(keys.items.map((item) => [item.pending, item.followed, item.data, item.error?.reason])).toEqual([[false, false, undefined, "the vault is locked"]]);
        const once: Asked = ["key-roots", "changed_keys", undefined];
        vi.advanceTimersByTime(24 * 3600_000);
        await turn();
        expect(asked).toEqual([once]);
        answers(() => ({ keys: [], more: false, full: ["chat"] }));
        keys.items[0].error?.retry();
        await turn();
        expect(asked).toEqual([once, once]);
        expect(keys.items.slice(1)).toEqual([answered({ keys: [], more: false, full: ["chat"] })]);
        // (Stopped: its `retry` asks nothing more.)
        keys.stop();
        keys.items[0].error?.retry();
        expect(asked).toEqual([once, once]);
    });
});

describe("a plugin's event: handed on to whoever listens, and nothing is asked for it", () => {
    it("A CHANGE OF MEMBERS is handed on with the block the plugin says it is of (read at that block or after), and only to whoever listens to that service", async () => {
        const { hooks, asked, tells } = made();
        const multi = watching(hooks.members("auth-multi"));
        const union = watching(hooks.members("union-vote"));
        expect(multi.items).toEqual([]);
        tells("auth-multi", "roles_members_changed", 41);
        tells("auth-multi", "roles_members_changed");
        expect(multi.items).toEqual([{ pending: false, followed: true, data: { block: 41 } }, { pending: false, followed: true, data: {} }]);
        expect([union.items, asked]).toEqual([[], []]);
        multi.stop();
        tells("auth-multi", "roles_members_changed", 42);
        expect(multi.items.map((item) => item.data)).toEqual([{ block: 41 }, {}]);
    });
});

describe("another account (the dock closed its channels): every watch that is open is opened again", () => {
    it("each is told AT ONCE that what it was handed holds no longer, and asks again for the account now signed in; what is read once and what was stopped is not asked again", async () => {
        const { hooks, asked, listened } = made();
        const open = WATCHED.map(([, opens]) => watching(opens(hooks)));
        watching(hooks.members("auth-multi"));
        const stopped = watching(hooks.rolesOf("carol3"));
        stopped.stop();
        await hooks.myHosts();
        await turn();
        const before = asked.length;
        const first = open.map((watch) => watch.items[0]);
        hooks.began("bob22");
        // (Inside the call: before anything of the new account is answered.)
        expect(open.map((watch) => watch.items)).toEqual(first.map((item) => [item, { pending: false, followed: false }]));
        await turn();
        expect(asked.slice(before)).toEqual(WATCHED.flatMap(([, , asks]) => asks));
        expect(listened).toEqual(["auth-multi", "auth-multi"]);
        // (Then each was handed the new account's answer, here the same as the first; the stopped one nothing.)
        const said = (item: Live<unknown>) => [item.pending, item.followed, item.data, item.error?.reason];
        expect(open.map((watch) => watch.items.slice(2).map(said))).toEqual(first.map((item) => [said(item)]));
        expect(stopped.items).toEqual([]);
    });
    it("A READ OF ONE MOMENT that is on its way when the account changes is over: it fails, and nothing is asked for it of the next account", async () => {
        const { hooks, asked, answers } = made();
        const late: ((said: unknown) => void)[] = [];
        answers(() => new Promise((said) => late.push(said)));
        const one = firstOf(hooks.rolesOf("alice1"));
        hooks.began("bob22");
        late[0]([]);
        await expect(one).rejects.toThrow(NO_LONGER_ASKED);
        expect(asked).toEqual([["roles", "roles_of", { who: "alice1" }]]);
    });
    it("an answer on its way for the account before is not handed on, and nothing is asked while nobody is signed in", async () => {
        const { hooks, asked, answers } = made();
        const late: ((said: unknown) => void)[] = [];
        answers(() => new Promise((said) => late.push(said)));
        const keys = watching(hooks.changedKeys);
        const once: Asked = ["key-roots", "changed_keys", undefined];
        const handed = () => keys.items.map((item) => item.data?.more);
        hooks.began("bob22");
        late[0]({ keys: [], more: true, full: [] });
        late[1]({ keys: [], more: false, full: [] });
        await turn();
        expect(handed()).toEqual([undefined, false]);
        // Signed out while an answer is on its way: it is nobody's, and nothing is asked for nobody.
        hooks.began("dave4");
        hooks.began(null);
        late[2]({ keys: [], more: true, full: [] });
        await turn();
        expect([handed(), asked]).toEqual([[undefined, false, undefined, undefined], [once, once, once]]);
        // (Somebody signs in again: asked for them.)
        hooks.began("carol3");
        expect(asked).toEqual([once, once, once, once]);
    });
    it("the same supervisor given again is not listened to twice; another one is listened to anew", async () => {
        const { hooks, way, tells } = made();
        const multi = watching(hooks.members("auth-multi"));
        hooks.connect(way);
        tells("auth-multi", "roles_members_changed", 41);
        expect(multi.items.map((item) => item.data)).toEqual([{ block: 41 }]);
        const other = door();
        hooks.connect(other.way);
        other.tells("auth-multi", "roles_members_changed", 42);
        expect(multi.items.map((item) => item.data)).toEqual([{ block: 41 }, { block: 42 }]);
    });
});

describe("what the person does comes back as a receipt, never as a failure thrown", () => {
    const pressed: [string, (hooks: HomeHooks) => Promise<unknown>][] = CALLED.filter(([name]) => PRESSED.includes(name)).map(([name, call]) => [name, call]);
    it.each(pressed)("%s: applied where the plugin did it; refused, in the plugin's words, where it did not", async (_name, press) => {
        const { hooks, answers } = made();
        answers(() => true);
        expect(await press(hooks)).toEqual({ state: "applied" });
        answers(() => {
            throw new Error("not enough fuel");
        });
        expect(await press(hooks)).toEqual({ state: "refused", refused: "not enough fuel" });
    });
    it("a changed key that is no longer the one shown (the directory answers `false`): refused, with no words of the directory's", async () => {
        const { hooks, answers } = made();
        for (const said of [false, null, "true"]) {
            answers(() => said);
            expect([await hooks.adoptKey(KEY), await hooks.dismissKey(KEY)], String(said)).toEqual([{ state: "refused" }, { state: "refused" }]);
        }
        // (Writing the settings answers nothing to read: done is done.)
        answers(() => null);
        expect(await hooks.writeSettings(BYTES)).toEqual({ state: "applied" });
    });
});

describe("where an account is reached (its provider): ANSWERED LIVE by the profiles plugin, as that app's own view", () => {
    type Provider = { provider: string | null };
    /** The query as the build prepared it (queries/profiles/provider.graphql against the plugin's published schema). */
    const real = loadPrepared<{ account: string }, Provider>(providerQuery);
    const daves = () => real.request({ account: "dave4" });
    /** Live hooks whose reading of an answer is the test's (`reads`); the request is the prepared query's own. `read`: the bytes the reader was handed. */
    const reading = (reads: (answer: Uint8Array) => PqlResponse<Provider>) => {
        const read: Uint8Array[] = [];
        return { ...made({ ...PREPARED, provider: { request: (values) => real.request(values), read: (answer) => (read.push(answer), reads(answer)) } }), read };
    };
    const names = (provider: string | null) => () => ({ data: { provider } });
    const item = (answer: Uint8Array, marks = { pending: false, followed: true }) => ({ block: 41, ...marks, answer });
    const said = <T>(now: Live<T>) => [now.pending, now.followed, now.data, now.error?.reason];
    const GONE = { pending: false, followed: false };

    it("opened as ONE LIVE QUERY of the profiles plugin: the query the build prepared (`provider` of an `account`), with the account as its value, in the bytes psio makes of it; nothing is asked by a call, and nothing is fetched", async () => {
        const fetched = vi.fn();
        vi.stubGlobal("fetch", fetched);
        const { hooks, asked, lives } = made();
        watching(hooks.provider("dave4"));
        await turn();
        expect([providerQuery.keys, providerQuery.parameters.map((parameter) => parameter.name)]).toEqual([["provider"], ["account"]]);
        expect(lives.map((one) => [one.app, one.query])).toEqual([["profiles", daves()]]);
        // (The account is in the bytes: another account's question is other bytes.)
        expect(lives[0].query).not.toEqual(real.request({ account: "bob22" }));
        expect([asked, fetched.mock.calls]).toEqual([[], []]);
    });
    it("EACH ANSWER'S BYTES GO TO THE QUERY'S OWN READER AS THEY CAME, and what it reads is handed on with the plugin's two marks: the node the profile names, or that it names none", async () => {
        const answers = [new Uint8Array([1, 2, 3]), new Uint8Array([4])];
        let named = "https://other.example";
        const { hooks, lives, read } = reading(() => ({ data: { provider: named } }));
        const dave = watching(hooks.provider("dave4"));
        await turn();
        // (Nothing is handed before the plugin answers.)
        expect(dave.items).toEqual([]);
        lives[0].onItem(item(answers[0], { pending: true, followed: true }));
        named = "";
        lives[0].onItem(item(answers[1], { pending: false, followed: false }));
        expect(dave.items).toEqual([{ pending: true, followed: true, data: "https://other.example" }, { pending: false, followed: false, data: "" }]);
        expect([read.length, read[0] === answers[0], read[1] === answers[1]]).toEqual([2, true, true]);
    });
    it("WHAT CANNOT BE READ IS A FAILURE, never 'it names none': a field that failed (in the plugin's words), an answer without the field, bytes the reader refuses. The query stays open, and the next answer is handed on", async () => {
        let reads: () => PqlResponse<Provider> = () => ({ data: null, errors: [{ message: "Not An Account is not an account" }] });
        const { hooks, lives } = reading(() => reads());
        const dave = watching(hooks.provider("dave4"));
        await turn();
        lives[0].onItem(item(BYTES));
        reads = names(null);
        lives[0].onItem(item(BYTES));
        reads = () => {
            throw new Error("the answer is not one of this query");
        };
        lives[0].onItem(item(BYTES, { pending: false, followed: false }));
        expect(dave.items.map(said)).toEqual([
            [false, true, undefined, "Not An Account is not an account"],
            [false, true, undefined, "it could not be read"],
            [false, false, undefined, "the answer is not one of this query"],
        ]);
        reads = names("https://other.example");
        lives[0].onItem(item(BYTES));
        expect([dave.items.slice(3).map(said), lives.map((one) => one.stopped)]).toEqual([[[false, true, "https://other.example", undefined]], [false]]);
        // ("Try again" on one of the failures: the query that is open is let go, and one is opened in its place.)
        dave.items[0].error?.retry();
        expect(lives.map((one) => one.stopped)).toEqual([true, false]);
    });
    it("with THE READER THE BUILD PREPARED: bytes that are no answer of this query, and the plugin's one byte for 'prepared for other definitions', are failures", async () => {
        const { hooks, lives } = made();
        const dave = watching(hooks.provider("dave4"));
        await turn();
        lives[0].onItem(item(new Uint8Array([9, 9, 9])));
        lives[0].onItem(item(new Uint8Array([2])));
        expect(dave.items.map((now) => [now.data, typeof now.error?.reason, now.error?.reason === ""])).toEqual([[undefined, "string", false], [undefined, "string", false]]);
    });
    it("OVER (the plugin or the supervisor ended it, or it could not be opened): a failure in their words, and NOTHING OPENS IT AGAIN BY ITSELF; `retry` opens it again, for the same watch", async () => {
        vi.useFakeTimers();
        const { hooks, lives } = reading(names("https://other.example"));
        const dave = watching(hooks.provider("dave4"));
        await turn();
        lives[0].onItem(item(BYTES));
        lives[0].onEnd("too many live queries");
        expect(dave.items.slice(1).map(said)).toEqual([[false, false, undefined, "too many live queries"]]);
        vi.advanceTimersByTime(24 * 3600_000);
        await turn();
        expect(lives.map((one) => one.app)).toEqual(["profiles"]);
        dave.items[1].error?.retry();
        expect(lives.map((one) => [one.app, one.query])).toEqual([["profiles", daves()], ["profiles", daves()]]);
        lives[1].onItem(item(BYTES));
        // (Ended with no words.)
        lives[1].onEnd();
        expect(dave.items.slice(2).map(said)).toEqual([[false, true, "https://other.example", undefined], [false, false, undefined, "it ended"]]);
    });
    it("THE HOST BECAME ANOTHER SESSION'S (a role entered or left): what was handed holds no longer, and it is opened again AT ONCE, on the host there is now; one that ends so BEFORE IT EVER ANSWERED is a failure and is not opened again", async () => {
        const { hooks, lives } = reading(names("https://other.example"));
        const dave = watching(hooks.provider("dave4"));
        await turn();
        lives[0].onItem(item(BYTES));
        lives[0].onEnd(SESSION_ENDED);
        expect([dave.items.slice(1), lives.map((one) => [one.app, one.query])]).toEqual([[GONE], [["profiles", daves()], ["profiles", daves()]]]);
        // (The host there is now ends whatever it is asked: not asked in a circle.)
        lives[1].onEnd(SESSION_ENDED);
        expect([dave.items.slice(2).map(said), lives.length]).toEqual([[[false, false, undefined, SESSION_ENDED]], 2]);
        // (Opened again by the person, and answered: the next session's end opens it again.)
        dave.items[2].error?.retry();
        lives[2].onItem(item(BYTES));
        lives[2].onEnd(SESSION_ENDED);
        expect([dave.items.slice(3).map(said), lives.length]).toEqual([[[false, true, "https://other.example", undefined], [false, false, undefined, undefined]], 4]);
    });
    it("ANOTHER ACCOUNT: told at once that what it was handed holds no longer, the query of the account before is let go, and it is opened again for the account now signed in; for nobody it is not opened", async () => {
        const { hooks, lives } = reading(names(""));
        const dave = watching(hooks.provider("dave4"));
        await turn();
        lives[0].onItem(item(BYTES));
        hooks.began("bob22");
        expect([dave.items.slice(1), lives.map((one) => one.stopped)]).toEqual([[GONE], [true, false]]);
        hooks.began(null);
        expect([dave.items.slice(2), lives.map((one) => one.stopped)]).toEqual([[GONE], [true, true]]);
        hooks.began("carol3");
        expect(lives.map((one) => [one.query, one.stopped])).toEqual([[daves(), true], [daves(), true], [daves(), false]]);
        // (What the plugin answers for the account now signed in is handed on.)
        lives[2].onItem(item(BYTES));
        expect(said(dave.items.at(-1)!)).toEqual([false, true, "", undefined]);
    });
    it("STOPPED: the supervisor is told nobody waits, and nothing opens it again (not `retry`, not another account)", async () => {
        const { hooks, lives } = reading(names(""));
        const dave = watching(hooks.provider("dave4"));
        await turn();
        lives[0].onEnd("too many live queries");
        dave.items[0].error?.retry();
        expect(lives.map((one) => one.stopped)).toEqual([false, false]);
        dave.stop();
        expect(lives.map((one) => one.stopped)).toEqual([false, true]);
        dave.items[0].error?.retry();
        hooks.began("bob22");
        expect([lives.length, dave.items.length]).toEqual([2, 1]);
    });
    it("a watch that is stopped when it is told its query ended with the session is not opened again", async () => {
        const { hooks, lives } = reading(names(""));
        const stop: (() => void)[] = [];
        stop.push(hooks.provider("dave4")((now) => void (now.data === undefined && !now.error && stop[0]())));
        await turn();
        lives[0].onItem(item(BYTES));
        lives[0].onEnd(SESSION_ENDED);
        expect(lives.length).toBe(1);
    });
    it("IT IS ANSWERED AGAIN BY ITS PLUGIN, and handed on each time. NOTHING IS ASKED A SECOND TIME: no plugin's event is listened for, nothing is asked by a call, and nothing runs on a clock. A failure is not asked about again on a clock either: its `retry` is the only way", async () => {
        vi.useFakeTimers();
        let named = "https://other.example";
        const { hooks, asked, lives, heard, listened } = reading(() => ({ data: { provider: named } }));
        const dave = watching(hooks.provider("dave4"));
        await turn();
        lives[0].onItem(item(BYTES));
        vi.advanceTimersByTime(24 * 3600_000);
        await turn();
        expect([asked, lives.map((one) => [one.app, one.stopped]), [...heard.keys()], listened, vi.getTimerCount()]).toEqual([[], [["profiles", false]], [], [], 0]);
        named = "https://moved.example";
        lives[0].onItem(item(BYTES));
        expect(dave.items.map((now) => now.data)).toEqual(["https://other.example", "https://moved.example"]);
        lives[0].onEnd("the host stopped");
        vi.advanceTimersByTime(24 * 3600_000);
        await turn();
        expect([lives.length, vi.getTimerCount(), said(dave.items[2])]).toEqual([1, 0, [false, false, undefined, "the host stopped"]]);
        dave.items[2].error?.retry();
        expect(lives.map((one) => one.app)).toEqual(["profiles", "profiles"]);
    });
    it("A READ OF ONE MOMENT of it is its first answer, and the query is let go once it is answered", async () => {
        const { hooks, lives } = reading(names("https://other.example"));
        const one = firstOf(hooks.provider("dave4"));
        await turn();
        lives[0].onItem(item(BYTES));
        expect([await one, lives.map((each) => each.stopped)]).toEqual(["https://other.example", [true]]);
    });
    it("before the dock has its supervisor it cannot be opened, and that is what the watch says; it is opened once there is one", async () => {
        const hooks = hooksLive(() => Promise.resolve(PREPARED));
        const dave = watching(hooks.provider("dave4"));
        await turn();
        expect(dave.items.map(said)).toEqual([[false, false, undefined, "no supervisor yet"]]);
        const plugins = door();
        hooks.connect(plugins.way);
        hooks.began("alice1");
        expect(plugins.lives.map((one) => [one.app, one.query])).toEqual([["profiles", daves()]]);
    });

    /** Live hooks whose queries are fetched when the test says so (`waits`: each fetching, to be given them or to fail). */
    const fetching = () => {
        const waits: { give(queries: Queries): void; fail(why: unknown): void }[] = [];
        const plugins = door();
        const hooks = hooksLive(() => new Promise((give, fail) => waits.push({ give, fail })));
        hooks.connect(plugins.way);
        hooks.began("alice1");
        return { hooks, ...plugins, waits };
    };
    it("THE DOCK'S QUERIES ARE FETCHED WHEN THE FIRST IS OPENED, and with none given they are the ones the build prepared (prepared.ts)", async () => {
        const plugins = door();
        const hooks = hooksLive();
        hooks.connect(plugins.way);
        hooks.began("alice1");
        watching(hooks.provider("dave4"));
        watching(hooks.provider("bob22"));
        await vi.dynamicImportSettled();
        await turn();
        expect(plugins.lives.map((one) => [one.app, one.query])).toEqual([
            ["profiles", daves()],
            ["profiles", real.request({ account: "bob22" })],
        ]);
    });
    it("a watch stopped while they are fetched is not opened, and is told nothing where they could not be fetched", async () => {
        const { hooks, lives, waits } = fetching();
        const dave = watching(hooks.provider("dave4"));
        watching(hooks.provider("carol3"));
        const erin = watching(hooks.provider("erin5"));
        dave.stop();
        erin.stop();
        waits[0].give(PREPARED);
        waits[1].give(PREPARED);
        waits[2].fail(new Error("the part could not be fetched"));
        await turn();
        expect([lives.map((one) => one.query), erin.items]).toEqual([[real.request({ account: "carol3" })], []]);
    });
    it("THEY COULD NOT BE FETCHED: a failure in the words it came with, and nothing is opened; `retry` fetches them again, and pressed twice it opens the query once", async () => {
        const { hooks, lives, waits } = fetching();
        const dave = watching(hooks.provider("dave4"));
        waits[0].fail(new Error("the part could not be fetched"));
        await turn();
        expect([dave.items.map(said), lives]).toEqual([[[false, false, undefined, "the part could not be fetched"]], []]);
        dave.items[0].error?.retry();
        dave.items[0].error?.retry();
        waits.slice(1).forEach((wait) => wait.give(PREPARED));
        await turn();
        expect(lives.map((one) => [one.query, one.stopped])).toEqual([[daves(), false]]);
    });
});

describe("what the signed-in account shows of itself (its profile): ANSWERED LIVE by the profiles plugin, as that app's own view, FOR THE ACCOUNT THAT IS SIGNED IN AND NO OTHER", () => {
    type Shown = { profile: Profile | null };
    const TEXT = "query($account: String!) { profile(account: $account) { displayName picture pictureBlock } }";
    /** That text prepared here, by psio's compiler, against the schema profiles' plugin publishes: what the build's own preparing has to come to. */
    const here = loadPrepared<{ account: string }, Shown>(prepareArtifact(loadSchema(new Uint8Array(fs.readFileSync(path.resolve(__dirname, "../../../Profiles/client-plugin/api/schema.bin")))), TEXT));
    /** Live hooks whose reading of an answer is the test's (`reads`); the request is the prepared query's own. */
    const reading = (reads: () => PqlResponse<Shown>) => made({ ...PREPARED, profile: { request: (values) => PREPARED.profile.request(values), read: () => reads() } });
    const item = (marks = { pending: false, followed: true }) => ({ block: 41, ...marks, answer: BYTES });
    const said = <T>(now: Live<T>) => [now.pending, now.followed, now.data, now.error?.reason];
    const ALICE: Profile = { displayName: "Alice", picture: "/avatar/alice1", pictureBlock: 7 };

    it("opened as ONE LIVE QUERY of the profiles plugin, for the account that is signed in: the query the build prepared (its display name, its picture's path and the block that changed in), with that account as its value; nothing is asked by a call, and nothing is fetched", async () => {
        const fetched = vi.fn();
        vi.stubGlobal("fetch", fetched);
        const { hooks, asked, lives } = made();
        ownProfile(hooks, "alice1")?.(() => undefined);
        await turn();
        expect(lives.map((one) => [one.app, one.query])).toEqual([["profiles", here.request({ account: "alice1" })]]);
        expect([asked, fetched.mock.calls]).toEqual([[], []]);
    });
    it("NOBODY SIGNED IN, or not known yet who is: there is no watch to open, and nothing is asked", async () => {
        const { hooks, asked, lives } = made();
        hooks.began(null);
        const watches = [null, undefined, ""].map((nobody) => ownProfile(hooks, nobody));
        for (const watch of watches) watch?.(() => undefined);
        await turn();
        expect([watches, lives.map((one) => one.app), asked]).toEqual([[undefined, undefined, undefined], [], []]);
    });
    it("EACH ANSWER IS HANDED ON with the plugin's two marks: the name the account shows, its picture's path and block; NULL where the account has made no profile", async () => {
        let reads: () => PqlResponse<Shown> = () => ({ data: { profile: ALICE } });
        const { hooks, lives } = reading(() => reads());
        const alice = watching(hooks.profile("alice1"));
        await turn();
        lives[0].onItem(item({ pending: true, followed: true }));
        reads = () => ({ data: { profile: null } });
        lives[0].onItem(item());
        expect(alice.items.map(said)).toEqual([[true, true, ALICE, undefined], [false, true, null, undefined]]);
    });
    it("WHAT CANNOT BE READ IS A FAILURE, never 'it has made none': the field failed (in the plugin's words), or the answer holds no data at all (in its first words, or in the hooks' own where it has none)", async () => {
        let reads: () => PqlResponse<Shown> = () => ({ data: { profile: null }, errors: [{ message: "not-signed-in", path: ["profile"] }] });
        const { hooks, lives } = reading(() => reads());
        const alice = watching(hooks.profile("alice1"));
        await turn();
        lives[0].onItem(item());
        expect(alice.items.map(said)).toEqual([[false, true, undefined, "not-signed-in"]]);
        reads = () => ({ data: null, errors: [{ message: "the request was refused" }] });
        lives[0].onItem(item());
        reads = () => ({ data: null });
        lives[0].onItem(item());
        expect(alice.items.slice(1).map(said)).toEqual([
            [false, true, undefined, "the request was refused"],
            [false, true, undefined, "it could not be read"],
        ]);
    });
});

describe("whom an account's signing is done by (its auth service): ANSWERED LIVE by the accounts plugin, as that app's own view, and NOT FOLLOWED", () => {
    type Auths = { authServices: (string | null)[] | null };
    /** The query as the build prepared it (queries/accounts/auth-services.graphql against the plugin's published schema). */
    const real = loadPrepared<{ accounts: string[] }, Auths>(authServicesQuery);
    const NAMES = ["alice1", "nosuch1", "bob22"];
    /** The dock's queries with the test's own reading of this one's answers (`reads`); the request is the prepared query's own. */
    const withReading = (reads: (answer: Uint8Array) => PqlResponse<Auths>): Queries => ({ ...PREPARED, authServices: { request: (values) => real.request(values), read: reads } });
    /** One answer of the plugin's, with its marks: as of when the query was opened, and not followed. */
    const item = (answer: Uint8Array) => ({ block: 41, pending: false, followed: false, answer });
    const said = <T>(now: Live<T>) => [now.pending, now.followed, now.data, now.error?.reason];

    it("opened as ONE LIVE QUERY of the accounts plugin for all the names: the query the build prepared (`authServices` of `accounts`), with the names as its value, in the order given; nothing is asked by a call, nothing is said to be a press, nothing is listened for, and nothing is fetched", async () => {
        const fetched = vi.fn();
        vi.stubGlobal("fetch", fetched);
        const { hooks, asked, pressed, listened, heard, lives } = made();
        watching(hooks.authServices(NAMES));
        await turn();
        expect([authServicesQuery.keys, authServicesQuery.parameters.map((parameter) => parameter.name)]).toEqual([["authServices"], ["accounts"]]);
        expect(lives.map((one) => [one.app, one.query])).toEqual([["accounts", real.request({ accounts: NAMES })]]);
        // (The names and their order are in the bytes: the same names turned round are other bytes.)
        expect(lives[0].query).not.toEqual(real.request({ accounts: [...NAMES].reverse() }));
        expect([asked, pressed, listened, [...heard.keys()], fetched.mock.calls]).toEqual([[], [], [], [], []]);
    });
    it("the names are the ones given when it was asked for: a list changed afterwards changes nothing of the query", async () => {
        const { hooks, lives } = made();
        const names = [...NAMES];
        watching(hooks.authServices(names));
        names.push("carol3");
        await turn();
        expect(lives.map((one) => one.query)).toEqual([real.request({ accounts: NAMES })]);
    });
    it("THE LIST AS IT CAME, one entry for each name and NULL ENTRIES KEPT (null: no account has the name), handed on with the plugin's two marks: it is not followed, and is said so", async () => {
        const read: Uint8Array[] = [];
        const { hooks, lives } = made(withReading((answer) => (read.push(answer), { data: { authServices: ["auth-sig", null, "auth-delg"] } })));
        const auths = watching(hooks.authServices(NAMES));
        await turn();
        // (Nothing is handed before the plugin answers.)
        expect(auths.items).toEqual([]);
        lives[0].onItem(item(BYTES));
        expect([auths.items, read.length, read[0] === BYTES]).toEqual([[{ pending: false, followed: false, data: ["auth-sig", null, "auth-delg"] }], 1, true]);
        // (No name was asked about: the list with no entry is an answer too.)
        const none = made(withReading(() => ({ data: { authServices: [] } })));
        const nothing = watching(none.hooks.authServices([]));
        await turn();
        none.lives[0].onItem(item(BYTES));
        expect(nothing.items.map(said)).toEqual([[false, false, [], undefined]]);
    });
    it("WHAT IS NOT SUCH A LIST IS A FAILURE, never a list made to fit: the field failed (in the plugin's words), a list that is shorter or longer than the names, an entry that is neither a name nor null, no data at all. The query stays open", async () => {
        let reads: () => PqlResponse<Auths> = () => ({ data: { authServices: null }, errors: [{ message: "the accounts service could not be asked", path: ["authServices"] }] });
        const { hooks, lives } = made(withReading(() => reads()));
        const auths = watching(hooks.authServices(NAMES));
        await turn();
        lives[0].onItem(item(BYTES));
        for (const list of [["auth-sig", null], ["auth-sig", null, "auth-delg", null], ["auth-sig", 7, "auth-delg"], ["auth-sig", undefined, "auth-delg"]]) {
            reads = () => ({ data: { authServices: list as (string | null)[] } });
            lives[0].onItem(item(BYTES));
        }
        reads = () => ({ data: null });
        lives[0].onItem(item(BYTES));
        expect(auths.items.map(said)).toEqual([
            [false, false, undefined, "the accounts service could not be asked"],
            [false, false, undefined, "it could not be read"],
            [false, false, undefined, "it could not be read"],
            [false, false, undefined, "it could not be read"],
            [false, false, undefined, "it could not be read"],
            [false, false, undefined, "it could not be read"],
        ]);
        expect(lives.map((one) => one.stopped)).toEqual([false]);
    });
    it("ASKED BEFORE THE DOCK HAS ITS SUPERVISOR, WHICH IT HAS BY THE END OF THE SAME TURN (the dock's page asks while it starts): the query is opened on that supervisor once the dock's queries are fetched, and is answered; nothing is said to have failed for want of one", async () => {
        const hooks = hooksLive(() => Promise.resolve(withReading(() => ({ data: { authServices: ["auth-sig"] } }))));
        const auths = watching(hooks.authServices(["alice1"]));
        const one = firstOf(hooks.authServices(["alice1"]));
        // (No turn is taken between the asking and the connecting.)
        const plugins = door();
        hooks.connect(plugins.way);
        hooks.began("alice1");
        await turn();
        const alices = real.request({ accounts: ["alice1"] });
        expect([auths.items, plugins.lives.map((each) => [each.app, each.query, each.stopped])]).toEqual([[], [["accounts", alices, false], ["accounts", alices, false]]]);
        plugins.lives.forEach((each) => each.onItem(item(BYTES)));
        // (The read of one moment is its first answer, and its query is let go once it is answered.)
        expect([await one, auths.items.map(said), plugins.lives.map((each) => each.stopped)]).toEqual([["auth-sig"], [[false, false, ["auth-sig"], undefined]], [false, true]]);
    });
    it("NOTHING ASKS AGAIN BY ITSELF: answered once, it is asked no second time on a clock, and a query that is over is opened again only by its `retry`", async () => {
        vi.useFakeTimers();
        const { hooks, asked, lives } = made(withReading(() => ({ data: { authServices: ["auth-sig", null, "auth-delg"] } })));
        const auths = watching(hooks.authServices(NAMES));
        await turn();
        lives[0].onItem(item(BYTES));
        vi.advanceTimersByTime(24 * 3600_000);
        await turn();
        expect([asked, lives.length, vi.getTimerCount()]).toEqual([[], 1, 0]);
        lives[0].onEnd("the host stopped");
        vi.advanceTimersByTime(24 * 3600_000);
        await turn();
        expect([lives.length, vi.getTimerCount(), said(auths.items[1])]).toEqual([1, 0, [false, false, undefined, "the host stopped"]]);
        auths.items[1].error?.retry();
        expect(lives.map((one) => [one.app, one.query])).toEqual([["accounts", real.request({ accounts: NAMES })], ["accounts", real.request({ accounts: NAMES })]]);
    });
});

describe("what an account given by its number is called: ANSWERED LIVE by the accounts plugin, as that app's own view, and NOT FOLLOWED", () => {
    type Names = { accountNames: (string | null)[] | null };
    /** The query as the build prepared it (queries/accounts/account-names.graphql against the plugin's published schema). */
    const real = loadPrepared<{ accounts: { value: bigint }[] }, Names>(accountNamesQuery);
    /** A name its number does not give back, a name its number does, and another of the first kind. */
    const LONG = "abcdefghijklmnopqrstuvwx";
    const NUMBERS = [accountNumber(LONG), accountNumber("alice1"), accountNumber("zyxwvutsrqponmlkjihgfedc")];
    /** The query's value for these numbers: each as the plugin's schema has an account's number. */
    const valued = (numbers: readonly bigint[]) => ({ accounts: numbers.map((value) => ({ value })) });
    /** The dock's queries with the test's own reading of this one's answers (`reads`); the request is the prepared query's own. */
    const withReading = (reads: (answer: Uint8Array) => PqlResponse<Names>): Queries => ({ ...PREPARED, accountNames: { request: (values) => real.request(values), read: reads } });
    /** One answer of the plugin's, with its marks: as the host said it when the query was opened, of no block, and not followed. */
    const item = (answer: Uint8Array) => ({ block: 0, pending: false, followed: false, answer });
    const said = <T>(now: Live<T>) => [now.pending, now.followed, now.data, now.error?.reason];

    it("opened as ONE LIVE QUERY of the accounts plugin for all the numbers: the query the build prepared (`accountNames` of `accounts`), with the numbers as its value, in the order given; nothing is asked by a call, nothing is said to be a press, nothing is listened for, and nothing is fetched", async () => {
        const fetched = vi.fn();
        vi.stubGlobal("fetch", fetched);
        const { hooks, asked, pressed, listened, heard, lives } = made();
        watching(hooks.accountNames(NUMBERS));
        await turn();
        expect([accountNamesQuery.keys, accountNamesQuery.parameters.map((parameter) => parameter.name)]).toEqual([["accountNames"], ["accounts"]]);
        expect(lives.map((one) => [one.app, one.query])).toEqual([["accounts", real.request(valued(NUMBERS))]]);
        expect([asked, pressed, listened, [...heard.keys()], fetched.mock.calls]).toEqual([[], [], [], [], []]);
    });
    it("WHAT THE DOCK ASKS AND READS IS WHAT THE PLUGIN IS ASKED AND SAYS: for the numbers of the case the plugin's own test kept (its tests/fixtures), the query the hook opens is that request byte for byte, and the build's own reader reads the answer the plugin gave there as the plugin said it, the null entry kept", async () => {
        const kept = (name: string) => new Uint8Array(fs.readFileSync(path.resolve(__dirname, `../../../../system/Accounts/client-plugin/tests/fixtures/${name}.bin`)));
        const { hooks, lives } = made();
        const names = watching(hooks.accountNames(NUMBERS));
        await turn();
        expect(lives.map((one) => one.query)).toEqual([kept("account-names.request")]);
        lives[0].onItem(item(kept("account-names.answer")));
        expect(names.items).toEqual([{ pending: false, followed: false, data: [LONG, "alice1", null] }]);
    });
    it("the numbers are the ones given when it was asked for: a list changed afterwards changes nothing of the query", async () => {
        const { hooks, lives } = made();
        const numbers = [...NUMBERS];
        watching(hooks.accountNames(numbers));
        numbers.push(accountNumber("carol3"));
        await turn();
        expect(lives.map((one) => one.query)).toEqual([real.request(valued(NUMBERS))]);
    });
    it("THE LIST AS IT CAME, one entry for each number and NULL ENTRIES KEPT (null: no name is registered for the number), handed on with the plugin's two marks: it is not followed, and is said so", async () => {
        const read: Uint8Array[] = [];
        const { hooks, lives } = made(withReading((answer) => (read.push(answer), { data: { accountNames: [LONG, "alice1", null] } })));
        const names = watching(hooks.accountNames(NUMBERS));
        await turn();
        lives[0].onItem(item(BYTES));
        expect([names.items, read.length, read[0] === BYTES]).toEqual([[{ pending: false, followed: false, data: [LONG, "alice1", null] }], 1, true]);
        // (No number was asked about: the list with no entry is an answer too.)
        const none = made(withReading(() => ({ data: { accountNames: [] } })));
        const nothing = watching(none.hooks.accountNames([]));
        await turn();
        none.lives[0].onItem(item(BYTES));
        expect(nothing.items.map(said)).toEqual([[false, false, [], undefined]]);
    });
    it("WHAT IS NOT SUCH A LIST IS A FAILURE, never a list made to fit and never 'no name': the field failed (in the plugin's words), a list that is shorter or longer than the numbers, an entry that is neither a name nor null, no data at all", async () => {
        let reads: () => PqlResponse<Names> = () => ({ data: { accountNames: null }, errors: [{ message: "host: the names could not be read: the node did not answer", path: ["accountNames"] }] });
        const { hooks, lives } = made(withReading(() => reads()));
        const names = watching(hooks.accountNames(NUMBERS));
        await turn();
        lives[0].onItem(item(BYTES));
        for (const list of [[LONG, "alice1"], [LONG, "alice1", null, null], [LONG, 7, null], [LONG, undefined, null]]) {
            reads = () => ({ data: { accountNames: list as (string | null)[] } });
            lives[0].onItem(item(BYTES));
        }
        reads = () => ({ data: null });
        lives[0].onItem(item(BYTES));
        expect(names.items.map(said)).toEqual([
            [false, false, undefined, "host: the names could not be read: the node did not answer"],
            [false, false, undefined, "it could not be read"],
            [false, false, undefined, "it could not be read"],
            [false, false, undefined, "it could not be read"],
            [false, false, undefined, "it could not be read"],
            [false, false, undefined, "it could not be read"],
        ]);
    });
});

describe("the store: ANSWERED LIVE by the App Store's plugin, as that app's own view", () => {
    const PUBLISHED = { appstore: "../../../AppStore/client-plugin/api/schema.bin" };
    /** A query text prepared here, by psio's compiler, against the schema `app`'s plugin publishes: what the build's own preparing has to come to. */
    const preparedHere = (app: keyof typeof PUBLISHED, text: string) => loadPrepared<object, unknown>(prepareArtifact(loadSchema(new Uint8Array(fs.readFileSync(path.resolve(__dirname, PUBLISHED[app])))), text));
    const CARD = "account name line icon";
    /**
     * Live hooks whose queries make the build's own requests and whose answers are the test's: `answer` makes one
     * answer of a plugin's (bytes that stand for what it said, with its marks), read back for THOSE bytes alone.
     */
    const store = () => {
        const saidFor = new Map<Uint8Array, PqlResponse<unknown>>();
        const reads = (bytes: Uint8Array) => {
            const response = saidFor.get(bytes);
            if (!response) throw new Error("not the bytes the plugin answered");
            return response as never;
        };
        const answer = (response: PqlResponse<unknown>, marks = { pending: false, followed: true }): LiveItem => {
            const bytes = new Uint8Array([saidFor.size]);
            saidFor.set(bytes, response);
            return { block: 41, ...marks, answer: bytes };
        };
        const queries = Object.fromEntries(Object.entries(PREPARED).map(([name, query]) => [name, { request: (values: never) => query.request(values), read: reads }])) as unknown as Queries;
        return { ...made(queries), answer };
    };
    const card = (account: string, name: string) => ({ account, name, line: `${name}'s line`, icon: `/listing/${account}/icon?v=b1` });
    const read = (account: string, name: string) => ({ ...card(account, name), category: "", preAdded: false });
    const said = <T>(now: Live<T>) => [now.pending, now.followed, now.data, now.error?.reason];
    const failure = (key: string, message: string) => ({ errors: [{ message, path: [key] }] });

    it("EACH IS OPENED AS ONE LIVE QUERY of its app's plugin, in the bytes psio makes of the query against the schema that plugin publishes, with its values; NOTHING IS ASKED BY A CALL, and no plugin event is listened for", async () => {
        const { hooks, asked, lives, heard, listened } = made();
        watching(hooks.featured);
        watching(hooks.apps("money", "wa"));
        watching(hooks.app("chat"));
        void hooks.categories();
        await turn();
        expect(lives.map((one) => [one.app, one.query])).toEqual([
            ["appstore", preparedHere("appstore", `{ featured { ${CARD} } }`).request({})],
            ["appstore", preparedHere("appstore", `query($first: Int!, $category: String!, $search: String!) { apps(first: $first, category: $category, search: $search) { edges { node { ${CARD} } } hasNextPage } }`).request({ first: 24, category: "money", search: "wa" })],
            ["appstore", preparedHere("appstore", `query($account: String!) { app(account: $account) { card { ${CARD} } } }`).request({ account: "chat" })],
            ["appstore", preparedHere("appstore", "{ categories }").request({})],
        ]);
        expect([asked, [...heard.keys()], listened]).toEqual([[], [], []]);
    });
    it("A LIST THAT FAILED IS A FAILURE in the plugin's words, never 'no apps' (an answer with no data at all: in its first reason's words); one that is null with no reason says nothing yet, and nothing is handed, unless a list was handed before: that holds no longer, and is said so", async () => {
        const { hooks, lives, answer } = store();
        const featured = watching(hooks.featured);
        const list = watching(hooks.apps("", ""));
        await turn();
        lives[0].onItem(answer({ data: { featured: null } }));
        lives[1].onItem(answer({ data: { apps: null } }));
        expect([featured.items, list.items]).toEqual([[], []]);
        lives[0].onItem(answer({ data: { featured: null }, ...failure("featured", "no featured") }));
        lives[1].onItem(answer({ data: { apps: null }, ...failure("apps", "no list") }));
        expect([featured.items.map(said), list.items.map(said)]).toEqual([[[false, true, undefined, "no featured"]], [[false, true, undefined, "no list"]]]);
        // (No data at all: a failure in the answer's first words.)
        lives[0].onItem(answer({ data: null, errors: [{ message: "the request was refused" }] }));
        expect(featured.items.slice(1).map(said)).toEqual([[false, true, undefined, "the request was refused"]]);
        // (A list, and then nothing of it again with nothing said to have failed: what was handed holds no longer, and that is said.)
        lives[0].onItem(answer({ data: { featured: [card("forum", "Forum")] } }));
        lives[0].onItem(answer({ data: { featured: null } }, { pending: false, followed: false }));
        expect(featured.items.slice(2).map(said)).toEqual([[false, true, [read("forum", "Forum")], undefined], [false, false, undefined, undefined]]);
    });
    it("THE STORE'S LIST: a page's cards and whether it goes on; THE FEATURED APPS: cards; ONE APP: its card, NULL where the store does not list it, and a FAILURE (never 'not listed') where it could not say", async () => {
        const { hooks, lives, answer } = store();
        const featured = watching(hooks.featured);
        const list = watching(hooks.apps("", ""));
        const one = watching(hooks.app("chat"));
        await turn();
        lives[0].onItem(answer({ data: { featured: [card("forum", "Forum")] } }));
        lives[1].onItem(answer({ data: { apps: { edges: [{ node: card("tokens", "Wallet") }, null, { node: card("chat", "Chat") }], hasNextPage: true } } }));
        lives[1].onItem(answer({ data: { apps: { edges: [], hasNextPage: false } } }));
        lives[2].onItem(answer({ data: { app: { card: card("chat", "Chat") } } }));
        lives[2].onItem(answer({ data: { app: null } }));
        lives[2].onItem(answer({ data: { app: null }, ...failure("app", "the store's service did not answer") }));
        expect(featured.items.map(said)).toEqual([[false, true, [read("forum", "Forum")], undefined]]);
        expect(list.items.map(said)).toEqual([
            [false, true, { cards: [read("tokens", "Wallet"), read("chat", "Chat")], more: true }, undefined],
            [false, true, { cards: [], more: false }, undefined],
        ]);
        expect(one.items.map(said)).toEqual([
            [false, true, read("chat", "Chat"), undefined],
            [false, true, null, undefined],
            [false, true, undefined, "the store's service did not answer"],
        ]);
    });
    it("THE STORE'S CATEGORIES ARE READ ONCE: the first answer is the answer, held to the store's own categories, and the query is let go; one that could not be read fails with the reason, and is let go as well", async () => {
        const { hooks, asked, lives, answer } = store();
        const once = hooks.categories();
        await turn();
        lives[0].onItem(answer({ data: { categories: null } }));
        expect(lives[0].stopped).toBe(false);
        // (Another account signs in before it is read: nothing was said yet, and the answer is the one that follows.)
        hooks.began("carol3");
        lives[1].onItem(answer({ data: { categories: ["money", "social", "money", "not a category", 7] } }));
        expect([await once, lives.map((one) => one.stopped)]).toEqual([["money", "social"], [true, true]]);
        const failed = hooks.categories();
        await turn();
        lives[2].onEnd("appstore has no client plugin");
        await expect(failed).rejects.toThrow("appstore has no client plugin");
        expect([asked, lives.length]).toEqual([[], 3]);
    });
    it("ANOTHER ACCOUNT: the featured apps are told at once that what they were handed holds no longer, the query of the account before is let go, and it is opened for the account now signed in", async () => {
        const { hooks, lives, answer } = store();
        const featured = watching(hooks.featured);
        await turn();
        lives[0].onItem(answer({ data: { featured: [card("tokens", "Wallet")] } }));
        hooks.began("carol3");
        expect(featured.items.at(-1)).toEqual({ pending: false, followed: false });
        expect(lives.map((one) => [one.app, one.stopped])).toEqual([["appstore", true], ["appstore", false]]);
        lives[1].onItem(answer({ data: { featured: [] } }));
        expect(said(featured.items.at(-1)!)).toEqual([false, true, [], undefined]);
    });
});

describe("background transactions: the supervisor's own record, asked and heard through the dock's one frame of it", () => {
    const ASKED: BackgroundAsked = { kind: "dock-background-ask", session: 4, ask: 1, app: "exchange", reason: "Cancel your orders when they expire" };
    const OVER: BackgroundOver = { kind: "dock-background-over", session: 4, ask: 1 };
    const ACTED: BackgroundActed = { kind: "dock-background-acted", session: 4, app: "exchange", at: 1_800_000_000_000, fuel: "", applied: true, words: "cancel order 7 at its time" };
    const ROWS: BackgroundRow[] = [{ app: "exchange", on: true, reason: "Cancel your orders when they expire", at: 9 }];
    /** The live list as a watch of it sees it: each thing handed, as its marks, its rows and the reason it failed with. */
    const listed = (hooks: HomeHooks) => {
        const items: Live<BackgroundRow[]>[] = [];
        const stop = hooks.backgroundList((now) => void items.push(now));
        return { items, stop, said: () => items.map((item) => [item.followed, item.data, item.error?.reason]) };
    };

    it("a question and its end are told to whoever hears the questions, a transaction an app submitted to whoever hears those, and neither to the other; whoever stopped hearing is told nothing", () => {
        const { hooks, background } = made();
        const asks: unknown[] = [];
        const acts: unknown[] = [];
        const stopAsks = hooks.backgroundAsks((event) => void asks.push(event));
        const stopActs = hooks.backgroundActs((event) => void acts.push(event));
        for (const event of [ASKED, ACTED, OVER]) background.hearers[0](event);
        expect([asks, acts]).toEqual([[ASKED, OVER], [ACTED]]);
        stopAsks();
        stopActs();
        for (const event of [ASKED, ACTED, OVER]) background.hearers[0](event);
        expect([asks.length, acts.length]).toEqual([2, 1]);
    });
    it("the person's answer and a switch go to the frame as they were given, and its word comes back as it said it", async () => {
        const { hooks, background } = made();
        expect(await hooks.backgroundAnswer({ session: 4, ask: 1 }, "allow", 1500)).toEqual({ ok: true });
        background.says = { ok: false, why: "not-asked" };
        expect(await hooks.backgroundSet("exchange", false)).toEqual({ ok: false, why: "not-asked" });
        expect(background.sent).toEqual([
            { did: "answer", of: { session: 4, ask: 1 }, answer: "allow", shown_ms: 1500 },
            { did: "set", app: "exchange", on: false },
        ]);
    });
    it("before the dock has its supervisor: an answer and a switch are `no-answer`, and the list is a failure that says so; given one, the list that is watched is opened there", async () => {
        const hooks = hooksLive(() => Promise.resolve(PREPARED));
        hooks.began("alice1");
        expect(await hooks.backgroundAnswer({ session: 4, ask: 1 }, "allow", 1500)).toEqual({ ok: false, why: "no-answer" });
        expect(await hooks.backgroundSet("exchange", true)).toEqual({ ok: false, why: "no-answer" });
        const list = listed(hooks);
        expect(list.said()).toEqual([[false, undefined, "no-answer"]]);
        const plugins = door();
        hooks.connect(plugins.way);
        expect(plugins.background.lists).toHaveLength(1);
        plugins.background.lists[0].onSaid({ ok: true, apps: ROWS });
        expect(list.said().slice(1)).toEqual([[true, ROWS, undefined]]);
    });
    it("ONE LIST, however many watch it: the first watch opens the frame's; a later one is handed what it last said, and the frame is not asked again; each later list is handed to all of them", () => {
        const { hooks, background } = made();
        const first = listed(hooks);
        expect([background.lists.length, first.items]).toEqual([1, []]);
        background.lists[0].onSaid({ ok: true, apps: [] });
        const second = listed(hooks);
        expect(background.lists).toHaveLength(1);
        expect(second.said()).toEqual([[true, [], undefined]]);
        background.lists[0].onSaid({ ok: true, apps: ROWS });
        expect([first.said(), second.said()]).toEqual([
            [
                [true, [], undefined],
                [true, ROWS, undefined],
            ],
            [
                [true, [], undefined],
                [true, ROWS, undefined],
            ],
        ]);
    });
    it("let go of when the LAST watch of it stops, and not before; a watch that stopped is handed nothing more; watched again, it is opened anew and nobody is handed what the list before said", () => {
        const { hooks, background } = made();
        const first = listed(hooks);
        const second = listed(hooks);
        background.lists[0].onSaid({ ok: true, apps: ROWS });
        first.stop();
        expect(background.lists[0].stopped).toBe(false);
        background.lists[0].onSaid({ ok: true, apps: [] });
        expect([first.items.length, second.items.length]).toEqual([1, 2]);
        second.stop();
        expect(background.lists[0].stopped).toBe(true);
    });
    it("watched again after it was let go of: the frame's list is opened once more, and nobody is handed what the list before said", () => {
        const { hooks, background } = made();
        const first = listed(hooks);
        background.lists[0].onSaid({ ok: true, apps: ROWS });
        first.stop();
        const third = listed(hooks);
        const fourth = listed(hooks);
        expect([background.lists.length, third.items, fourth.items]).toEqual([2, [], []]);
    });
    it.each(["not-the-dock", "not-signed-in", "unavailable", "no-answer"] as const)("the list is refused (%s): a failure whose reason is that word, never an empty list; `retry` lets go of that one and opens it again", (why) => {
        const { hooks, background } = made();
        const list = listed(hooks);
        background.lists[0].onSaid({ ok: false, why });
        expect(list.said()).toEqual([[false, undefined, why]]);
        list.items[0].error!.retry!();
        expect([background.lists.length, background.lists[0].stopped, background.lists[1].stopped]).toEqual([2, true, false]);
    });
    it("ANOTHER ACCOUNT: the watch is told at once that the list it was handed holds no longer, the list of the account before is let go of, and one is opened for the account now signed in; for nobody none is opened", () => {
        const { hooks, background } = made();
        const list = listed(hooks);
        background.lists[0].onSaid({ ok: true, apps: ROWS });
        hooks.began("bob22");
        expect(list.items.slice(1)).toEqual([{ pending: false, followed: false }]);
        expect([background.lists.length, background.lists[0].stopped, background.lists[1].stopped]).toEqual([2, true, false]);
        hooks.began(null);
        expect([background.lists.length, background.lists[1].stopped, list.items.length]).toEqual([2, true, 3]);
    });
    it("nobody watches the list: another account opens none", () => {
        const { hooks, background } = made();
        listed(hooks).stop();
        hooks.began("carol3");
        expect(background.lists).toHaveLength(1);
    });
    it("ANOTHER SUPERVISOR: heard from the one there is now and no longer from the one before, and a list that is watched is let go of there and opened here; the same one given again changes nothing", () => {
        const { hooks, way, background } = made();
        const asks: unknown[] = [];
        hooks.backgroundAsks((event) => void asks.push(event));
        const list = listed(hooks);
        hooks.connect(way);
        expect([background.hearers.length, background.lists.length]).toEqual([1, 1]);
        const other = door();
        hooks.connect(other.way);
        expect([background.hearers, background.lists[0].stopped, other.background.hearers.length, other.background.lists.length]).toEqual([[], true, 1, 1]);
        other.background.hearers[0](ASKED);
        other.background.lists[0].onSaid({ ok: true, apps: ROWS });
        expect([asks, list.said()]).toEqual([[ASKED], [[true, ROWS, undefined]]]);
    });
    it("NOTHING HERE RUNS ON A CLOCK: watching the list sets no timer", () => {
        vi.useFakeTimers();
        const { hooks, background } = made();
        listed(hooks);
        const timers = vi.getTimerCount();
        vi.advanceTimersByTime(10 * 60_000);
        expect([timers, background.lists.length]).toEqual([0, 1]);
    });
});

describe("the record of what this browser sent: who may read it is the supervisor's own record, asked and heard through the dock's one frame of it", () => {
    const ASKED: SignedAsked = { kind: "dock-signed-ask", session: 1_800_000_000_000, ask: 1, app: "activity" };
    const OVER: SignedOver = { kind: "dock-signed-over", session: 1_800_000_000_000, ask: 1 };
    const SEEN: SignedElsewhere = { kind: "dock-signed-elsewhere", session: 7, account: "alice1", id: "ab".repeat(32), block: 379, at: 1_800_000_000_500, name: "ab".repeat(12) };
    const LINES: SignedLine[] = [{ app: "activity", allowed: true, at: 9 }];
    /** The live list as a watch of it sees it: each thing handed, as its marks, its lines and the reason it failed with. */
    const listed = (hooks: HomeHooks) => {
        const items: Live<SignedLine[]>[] = [];
        const stop = hooks.signedList((now) => void items.push(now));
        return { items, stop, said: () => items.map((item) => [item.followed, item.data, item.error?.reason]) };
    };

    it("the question and its end are told to whoever hears the questions, a transaction this browser did not send to whoever hears those, and neither to the other; whoever stopped hearing is told nothing", () => {
        const { hooks, signed, background } = made();
        const asks: unknown[] = [];
        const seen: unknown[] = [];
        const others: unknown[] = [];
        const stopAsks = hooks.signedAsks((event) => void asks.push(event));
        const stopSeen = hooks.signedElsewhere((event) => void seen.push(event));
        hooks.backgroundAsks((event) => void others.push(event));
        hooks.backgroundActs((event) => void others.push(event));
        for (const event of [ASKED, SEEN, OVER]) signed.hearers[0](event);
        expect([asks, seen, others, background.hearers.length]).toEqual([[ASKED, OVER], [SEEN], [], 1]);
        stopAsks();
        stopSeen();
        for (const event of [ASKED, SEEN, OVER]) signed.hearers[0](event);
        expect([asks.length, seen.length]).toEqual([2, 1]);
    });
    it("the person's answer and a switch go to the frame as they were given, and its word comes back as it said it", async () => {
        const { hooks, signed } = made();
        const words = [await hooks.signedAnswer({ session: 4, ask: 1 }, "allow", 1500), await hooks.signedAnswer({ session: 4, ask: 2 }, "deny", 300)];
        signed.says = { ok: false, why: "not-asked" };
        words.push(await hooks.signedSet("activity", true, 2100), await hooks.signedSet("activity", false, 0));
        expect(words).toEqual([{ ok: true }, { ok: true }, { ok: false, why: "not-asked" }, { ok: false, why: "not-asked" }]);
        expect(signed.sent).toEqual([
            { did: "answer", of: { session: 4, ask: 1 }, answer: "allow", shown_ms: 1500 },
            { did: "answer", of: { session: 4, ask: 2 }, answer: "deny", shown_ms: 300 },
            { did: "set", app: "activity", allowed: true, shown_ms: 2100 },
            { did: "set", app: "activity", allowed: false, shown_ms: 0 },
        ]);
    });
    it("before the dock has its supervisor: an answer and a switch are `no-answer`, and the list is a failure that says so; given one, the list that is watched is opened there", async () => {
        const hooks = hooksLive(() => Promise.resolve(PREPARED));
        hooks.began("alice1");
        expect(await hooks.signedAnswer({ session: 4, ask: 1 }, "allow", 1500)).toEqual({ ok: false, why: "no-answer" });
        expect(await hooks.signedSet("activity", true, 1500)).toEqual({ ok: false, why: "no-answer" });
        const list = listed(hooks);
        expect(list.said()).toEqual([[false, undefined, "no-answer"]]);
        const plugins = door();
        hooks.connect(plugins.way);
        expect(plugins.signed.lists).toHaveLength(1);
        plugins.signed.lists[0].onSaid({ ok: true, apps: LINES });
        expect(list.said().slice(1)).toEqual([[true, LINES, undefined]]);
    });
    it("ONE LIST, however many watch it (Settings and the notice): the first watch opens the frame's; a later one is handed what it last said, and the frame is not asked again; each later list is handed to all of them", () => {
        const { hooks, signed, background } = made();
        const first = listed(hooks);
        // (It is its own list: the list of the background switches is not opened for it.)
        expect([signed.lists.length, first.items, background.lists]).toEqual([1, [], []]);
        signed.lists[0].onSaid({ ok: true, apps: [] });
        const second = listed(hooks);
        expect(signed.lists).toHaveLength(1);
        expect(second.said()).toEqual([[true, [], undefined]]);
        signed.lists[0].onSaid({ ok: true, apps: LINES });
        expect([first.said(), second.said()]).toEqual([
            [
                [true, [], undefined],
                [true, LINES, undefined],
            ],
            [
                [true, [], undefined],
                [true, LINES, undefined],
            ],
        ]);
    });
    it("let go of when the LAST watch of it stops, and not before; a watch that stopped is handed nothing more", () => {
        const { hooks, signed } = made();
        const first = listed(hooks);
        const second = listed(hooks);
        signed.lists[0].onSaid({ ok: true, apps: LINES });
        first.stop();
        expect(signed.lists[0].stopped).toBe(false);
        signed.lists[0].onSaid({ ok: true, apps: [] });
        expect([first.items.length, second.items.length]).toEqual([1, 2]);
        second.stop();
        expect(signed.lists[0].stopped).toBe(true);
    });
    it("watched again after it was let go of: the frame's list is opened once more, and nobody is handed what the list before said", () => {
        const { hooks, signed } = made();
        const first = listed(hooks);
        signed.lists[0].onSaid({ ok: true, apps: LINES });
        first.stop();
        const third = listed(hooks);
        const fourth = listed(hooks);
        expect([signed.lists.length, third.items, fourth.items]).toEqual([2, [], []]);
    });
    it.each(["not-the-dock", "not-signed-in", "unavailable", "no-answer"] as const)("the list is refused (%s): a failure whose reason is that word, never an empty list; `retry` lets go of that one and opens it again", (why) => {
        const { hooks, signed } = made();
        const list = listed(hooks);
        signed.lists[0].onSaid({ ok: false, why });
        expect(list.said()).toEqual([[false, undefined, why]]);
        list.items[0].error!.retry!();
        expect([signed.lists.length, signed.lists[0].stopped, signed.lists[1].stopped]).toEqual([2, true, false]);
    });
    it("ANOTHER ACCOUNT: the watch is told at once that the list it was handed holds no longer, the list of the account before is let go of, and one is opened for the account now signed in; for nobody none is opened", () => {
        const { hooks, signed } = made();
        const list = listed(hooks);
        signed.lists[0].onSaid({ ok: true, apps: LINES });
        hooks.began("bob22");
        expect(list.items.slice(1)).toEqual([{ pending: false, followed: false }]);
        expect([signed.lists.length, signed.lists[0].stopped, signed.lists[1].stopped]).toEqual([2, true, false]);
        hooks.began(null);
        expect([signed.lists.length, signed.lists[1].stopped, list.items.length]).toEqual([2, true, 3]);
    });
    it("nobody watches the list: another account opens none", () => {
        const { hooks, signed } = made();
        listed(hooks).stop();
        hooks.began("carol3");
        expect(signed.lists).toHaveLength(1);
    });
    it("ANOTHER SUPERVISOR: heard from the one there is now and no longer from the one before, and a list that is watched is let go of there and opened here; the same one given again changes nothing", () => {
        const { hooks, way, signed } = made();
        const asks: unknown[] = [];
        hooks.signedAsks((event) => void asks.push(event));
        const list = listed(hooks);
        hooks.connect(way);
        expect([signed.hearers.length, signed.lists.length]).toEqual([1, 1]);
        const other = door();
        hooks.connect(other.way);
        expect([signed.hearers, signed.lists[0].stopped, other.signed.hearers.length, other.signed.lists.length]).toEqual([[], true, 1, 1]);
        other.signed.hearers[0](ASKED);
        other.signed.lists[0].onSaid({ ok: true, apps: LINES });
        expect([asks, list.said()]).toEqual([[ASKED], [[true, LINES, undefined]]]);
    });
    /** What the frame lists as not told: one row. */
    const MISSED: SignedMissed = { ok: true, missed: [{ id: "cd".repeat(32), block: 380, at: 1_800_000_000_900, name: "cd".repeat(12) }], more: false };
    /** A promise's word, where it has come. */
    const wordOf = <T>(promise: Promise<T>) => {
        const got: T[] = [];
        void promise.then((word) => void got.push(word));
        return got;
    };
    it("what the person was not told of: asked of the supervisor once for each asking, and what it says is the answer, its refusal too", async () => {
        const { hooks, signed } = made();
        const [first, second] = [wordOf(hooks.signedMissed()), wordOf(hooks.signedMissed())];
        const asked = signed.missed.length;
        signed.missed[0](MISSED);
        signed.missed[1]({ ok: false, why: "unavailable" });
        await turn();
        expect([asked, first, second]).toEqual([2, [MISSED], [{ ok: false, why: "unavailable" }]]);
    });
    it("asked before the dock has its supervisor: it is asked when the supervisor is there, and answered then; ONCE: another supervisor after it is not asked", async () => {
        const hooks = hooksLive(() => Promise.resolve(PREPARED));
        hooks.began("alice1");
        const word = wordOf(hooks.signedMissed());
        await turn();
        const [plugins, other] = [door(), door()];
        const before = [...word];
        hooks.connect(plugins.way);
        hooks.connect(other.way);
        plugins.signed.missed[0](MISSED);
        await turn();
        expect([before, plugins.signed.missed.length, other.signed.missed.length, word]).toEqual([[], 1, 0, [MISSED]]);
    });
    it("ANOTHER ACCOUNT by the time the supervisor is there: nothing is asked for the one before", async () => {
        const hooks = hooksLive(() => Promise.resolve(PREPARED));
        hooks.began("alice1");
        const word = wordOf(hooks.signedMissed());
        hooks.began("bob22");
        const plugins = door();
        hooks.connect(plugins.way);
        await turn();
        expect([plugins.signed.missed.length, word]).toEqual([0, []]);
    });
    it("ANOTHER ACCOUNT before the supervisor has answered: what it lists for the one before is answered to nobody", async () => {
        const { hooks, signed } = made();
        const word = wordOf(hooks.signedMissed());
        hooks.began("bob22");
        signed.missed[0](MISSED);
        await turn();
        expect(word).toEqual([]);
    });
    it("what the person has seen is said to the supervisor as it was given, and its word is the answer; before the dock has its supervisor: `no-answer`", async () => {
        const { hooks, signed } = made();
        const ids = ["cd".repeat(32), "ef".repeat(32)];
        const words = [await hooks.signedTold(ids)];
        signed.says = { ok: false, why: "not-signed-in" };
        words.push(await hooks.signedTold([ids[1]]));
        const alone = hooksLive(() => Promise.resolve(PREPARED));
        alone.began("alice1");
        words.push(await alone.signedTold(ids));
        expect(words).toEqual([{ ok: true }, { ok: false, why: "not-signed-in" }, { ok: false, why: "no-answer" }]);
        expect(signed.sent).toEqual([
            { did: "told", ids },
            { did: "told", ids: [ids[1]] },
        ]);
    });
    it("NOTHING HERE RUNS ON A CLOCK: watching the list sets no timer, and it is asked for once", () => {
        vi.useFakeTimers();
        const { hooks, signed } = made();
        listed(hooks);
        const timers = vi.getTimerCount();
        vi.advanceTimersByTime(10 * 60_000);
        expect([timers, signed.lists.length]).toEqual([0, 1]);
    });
});

describe("erasing what this browser kept: the supervisor's frame does it, asked through the dock's one frame of it", () => {
    /** Whoever asks whether the word is taken, and everything they are told. */
    const asking = (hooks: HomeHooks) => {
        const said: boolean[] = [];
        return { said, stop: hooks.eraseTaken((now) => void said.push(now)) };
    };
    it("BEFORE THE DOCK HAS ITS SUPERVISOR: nothing is said of whether the word is taken, and an erasing is answered `not-taken`", async () => {
        const hooks = hooksLive(() => Promise.resolve(PREPARED));
        const { said } = asking(hooks);
        expect([said, await hooks.eraseKept()]).toEqual([[], { ok: false, why: "not-taken" }]);
    });
    it.each([true, false])("THE DOOR IS ASKED ONCE, when the dock has its supervisor; what its frame says (%s) is told to whoever asked before, and at once to whoever asks after", (taken) => {
        const hooks = hooksLive(() => Promise.resolve(PREPARED));
        const early = asking(hooks);
        const plugins = door();
        hooks.connect(plugins.way);
        const before = [...early.said];
        plugins.erase.asked[0](taken);
        const late = asking(hooks);
        expect([plugins.erase.asked.length, before, early.said, late.said]).toEqual([1, [], [taken], [taken]]);
    });
    it("whoever asks after the dock has its supervisor and before its frame has said is told nothing until it says", () => {
        const { hooks, erase } = made();
        const { said } = asking(hooks);
        const before = [...said];
        erase.asked[0](true);
        expect([before, said]).toEqual([[], [true]]);
    });
    it("whoever stopped asking is told nothing", () => {
        const { hooks, erase } = made();
        const { said, stop } = asking(hooks);
        stop();
        erase.asked[0](true);
        expect(said).toEqual([]);
    });
    it("ANOTHER SUPERVISOR'S FRAME: what the one before said holds no longer (whoever asks is told nothing until the new one says), and a late word of the one before is told to nobody", () => {
        const { hooks, erase } = made();
        erase.asked[0](true);
        const next = door();
        hooks.connect(next.way);
        const { said } = asking(hooks);
        erase.asked[0](false);
        const before = [...said];
        next.erase.asked[0](true);
        expect([before, said]).toEqual([[], [true]]);
    });
    it("THE WORD IS THE DOOR'S OWN: sent once, nothing is answered before its frame answers, and then what it answered", async () => {
        const { hooks, erase } = made();
        const said: ErasedSaid[] = [];
        void hooks.eraseKept().then((word) => void said.push(word));
        await turn();
        const before = [...said];
        erase.sent[0]({ ok: false, why: "not-erased" });
        await turn();
        expect([erase.sent.length, before, said]).toEqual([1, [], [{ ok: false, why: "not-erased" }]]);
    });
    it("NOTHING HERE RUNS ON A CLOCK: asking and sending set no timer", () => {
        vi.useFakeTimers();
        const { hooks } = made();
        asking(hooks);
        void hooks.eraseKept();
        expect(vi.getTimerCount()).toBe(0);
    });
});
