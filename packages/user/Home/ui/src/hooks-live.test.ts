// THE LIVE HOOKS (hooks-live.ts), with the supervisor's answers given by the test: what each value asks of which
// app's plugin (the questions the dock's page asked before it had hooks, word for word), what it makes of the answer,
// when it asks again (the plugin's event; another account), and what the person's presses come back as.
import { afterEach, describe, expect, it, vi } from "vitest";

import { type PqlResponse, loadPrepared } from "../../../../../external/psio/js/src/pql-prepared";
import type { LiveItem } from "./carry";
import type { Door, HomeHooks, Live, Watch } from "./hooks";
import { BALANCES_READ, FIGURES_AFTER_MS, STORE_PAGE, type Queries, hooksLive } from "./hooks-live";
import { PREPARED } from "./prepared";
import providerQuery from "./queries/profiles/provider.graphql";
import { COULD_NOT_ASK, SESSION_ENDED } from "./roles-core";
import { NO_LONGER_ASKED, asked as firstOf } from "./watch";

type Asked = [app: string, method: string, args: unknown];
/** A live query the hooks opened: of which app, its bytes, the hands that answer and end it, and whether the hooks let go of it. */
type Opened = { app: string; query: Uint8Array; onItem: (item: LiveItem) => void; onEnd: (reason?: string) => void; stopped: boolean };
/** The dock's way to the plugins, as the test answers it: what was asked, what is listened for, the live queries opened, and the hand that tells a plugin's event. */
const door = () => {
    const asked: Asked[] = [];
    const listened: string[] = [];
    const lives: Opened[] = [];
    const heard = new Map<string, ((block: number | undefined, record: unknown) => void)[]>();
    let answer: (...asked: Asked) => unknown = () => null;
    const way: Door = {
        ask: (app, method, args) => {
            asked.push([app, method, args]);
            return new Promise((resolve) => resolve(answer(app, method, args)));
        },
        on: (app, event, handler) => void heard.set(`${app} ${event}`, [...(heard.get(`${app} ${event}`) ?? []), handler]),
        listen: (app) => void listened.push(app),
        live: (app, query, onItem, onEnd) => {
            const one: Opened = { app, query, onItem, onEnd, stopped: false };
            lives.push(one);
            return () => void (one.stopped = true);
        },
    };
    return {
        way,
        asked,
        listened,
        lives,
        heard,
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

/** EVERYTHING WATCHED: how it is opened, and the questions the dock's page put for it before (main.ts, peer.ts, roles-hooks.ts at ab1e3d97a6). */
const WATCHED: [name: string, open: (hooks: HomeHooks) => Watch<unknown>, asks: Asked[]][] = [
    ["fuel", (h) => h.fuel, [["vserver", "fuel", undefined]]],
    ["money", (h) => h.money(1), [["tokens", "token", { id: 1 }], ["tokens", "balances", { page: { first: 50 } }]]],
    ["changedKeys", (h) => h.changedKeys, [["key-roots", "changed_keys", undefined]]],
    ["rolesOf", (h) => h.rolesOf("alice1"), [["roles", "roles_of", { who: "alice1" }]]],
    ["myApps", (h) => h.myApps, [["appstore", "my_apps", undefined]]],
    ["apps", (h) => h.apps("money", "wa"), [["appstore", "apps", { category: "money", search: "wa", page: { first: 24, after: null, last: null, before: null } }]]],
    ["featured", (h) => h.featured, [["appstore", "featured", undefined]]],
    ["app", (h) => h.app("chat"), [["appstore", "app", { account: "chat" }]]],
    ["settingsFile", (h) => h.settingsFile, [["home", "settings_read", undefined]]],
    ["isContact", (h) => h.isContact("bob22"), [["contacts", "contact", { account: "bob22" }]]],
];
/** What is read once, and what the person does: the same. */
const CALLED: [name: string, call: (hooks: HomeHooks) => Promise<unknown>, asks: Asked][] = [
    ["categories", (h) => h.categories(), ["appstore", "categories", undefined]],
    ["claimants", (h) => h.claimants("files.example"), ["hosts", "claimants", { domain: "files.example" }]],
    ["myHosts", (h) => h.myHosts(), ["hosts", "hosts_of", { account: "" }]],
    ["madeMe", (h) => h.madeMe(7), ["invite", "made_me", { id: 7 }]],
    ["addApp", (h) => h.addApp("chat"), ["appstore", "add", { account: "chat" }]],
    ["adoptKey", (h) => h.adoptKey({ ...KEY, was: "3f9a 11c0 7e52 a8d4", answer: true } as typeof KEY), ["key-roots", "adopt_key", KEY]],
    ["dismissKey", (h) => h.dismissKey({ ...KEY, was: "3f9a 11c0 7e52 a8d4", answer: true } as typeof KEY), ["key-roots", "dismiss_key", KEY]],
    ["writeSettings", (h) => h.writeSettings(BYTES), ["home", "settings_write", { bytes: "00ff80" }]],
];

afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
});

describe("what the live hooks ask: the questions the dock's page asked before, of the same app's plugin", () => {
    it.each(WATCHED)("%s, when it is opened", (_name, open, asks) => {
        const { hooks, asked } = made();
        watching(open(hooks));
        expect(asked).toEqual(asks);
    });
    it.each(CALLED)("%s, when it is called", async (_name, call, asks) => {
        const { hooks, asked } = made();
        await call(hooks);
        expect(asked).toEqual([asks]);
    });
    it("the numbers in those questions are the ones the page had: a store page of 24, the first 50 balances, and the fuel asked for again 600 ms after it moved", () => {
        expect([STORE_PAGE, BALANCES_READ, FIGURES_AFTER_MS]).toEqual([24, 50, 600]);
    });
    it("a change of members is listened for at the auth service's own plugin: its channel is kept open, and nothing is asked", () => {
        const { hooks, asked, listened, heard } = made();
        watching(hooks.members("auth-multi"));
        expect([asked, listened, [...heard.keys()]]).toEqual([[], ["auth-multi"], ["auth-multi roles_members_changed"]]);
    });
    it("before the dock has its supervisor nothing can be asked, and that is what the watch says; it is asked once there is one", async () => {
        const hooks = hooksLive();
        const fuel = watching(hooks.fuel);
        await turn();
        expect(fuel.items.map((item) => [item.data, item.error?.reason])).toEqual([[undefined, "no supervisor yet"]]);
        await expect(hooks.madeMe(7)).rejects.toThrow("no supervisor yet");
        expect(await hooks.addApp("chat")).toEqual({ state: "refused", refused: "no supervisor yet" });
        const plugins = door();
        plugins.answers(() => ({ enabled: true, token: 1, balance: "5", capacity: "10" }));
        hooks.connect(plugins.way);
        hooks.began("alice1");
        await turn();
        expect(plugins.asked).toEqual([["vserver", "fuel", undefined]]);
        expect(fuel.items.slice(1)).toEqual([{ pending: false, followed: false }, answered({ enabled: true, token: 1, balance: "5", capacity: "10" })]);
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
    it("the fuel: whether the network bills, the token, and the two amounts as their digits; nothing else of the answer, and nothing made up", async () => {
        expect(await first((h) => h.fuel, { enabled: true, token: 1, balance: "7200000", capacity: "10000000", balance_text: "720.0000", threshold: 20 })).toEqual(answered({ enabled: true, token: 1, balance: "7200000", capacity: "10000000" }));
        // (No answer, or one that does not say it bills: a network that does not.)
        for (const none of [null, {}, { enabled: "yes", token: 1 }]) expect((await first((h) => h.fuel, none)).data?.enabled, JSON.stringify(none)).toBe(false);
        // (A token that is no token's number, an amount that is no text: not known.)
        for (const token of [0, -1, 1.5, "1", null]) expect((await first((h) => h.fuel, { enabled: true, token, balance: 72, capacity: null })).data, String(token)).toEqual({ enabled: true, token: 0, balance: "", capacity: "" });
    });
    it("the balance: the amount as the wallet writes it, with the token's own name; zero with the token's decimals where the account holds none; not known where the list goes on", async () => {
        const token = { id: 1, precision: 4, label: "psi" };
        const wallet = (held: unknown, of: unknown = token) => (_app: string, method: string) => (method === "token" ? of : held);
        const line = (id: number, amount: string, label = "psi") => ({ node: { token: { id, precision: 4, label }, amount } });
        expect(await first((h) => h.money(1), wallet({ edges: [line(2, "9.0000", "other"), line(1, "40.0000")], page_info: { has_next_page: false } }))).toEqual(answered({ amount: "40.0000", label: "psi" }));
        expect((await first((h) => h.money(1), wallet({ edges: [line(2, "9.0000", "other")], page_info: { has_next_page: false } }))).data).toEqual({ amount: "0.0000", label: "psi" });
        expect((await first((h) => h.money(1), wallet({ edges: [] }, { id: 1, precision: 0, label: "psi" }))).data).toEqual({ amount: "0", label: "psi" });
        // (Its line may be past what was read: not known, and not said to be zero.)
        expect((await first((h) => h.money(1), wallet({ edges: [line(2, "9.0000", "other")], page_info: { has_next_page: true } }))).data).toBeNull();
        // (A token with no name, decimals that are none: not said.)
        expect((await first((h) => h.money(1), wallet({ edges: [] }, { id: 1, precision: 4 }))).data).toBeNull();
        expect((await first((h) => h.money(1), wallet({ edges: [] }, { id: 1, precision: 19, label: "psi" }))).data).toBeNull();
        expect((await first((h) => h.money(1), wallet(null, null))).data).toBeNull();
    });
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
    it("the accounts one may act as: the registry's rows of that account; what is no list could not be asked, and is never 'none'", async () => {
        const rows = [{ account: "bakery5", auth_service: "auth-multi", level: "approve", waiting: 2 }, { account: "till9", auth_service: "auth-delg", level: "approve", via: "bakery5" }];
        expect((await first((h) => h.rolesOf("alice1"), rows)).data?.map((role) => [role.account, role.authService, role.waiting])).toEqual([["bakery5", "auth-multi", 2]]);
        expect((await first((h) => h.rolesOf("alice1"), [])).data).toEqual([]);
        const none = await first((h) => h.rolesOf("alice1"), null);
        expect([none.data, none.error?.reason.startsWith(COULD_NOT_ASK)]).toEqual([undefined, true]);
    });
    it("the store: the account's apps and the featured ones as cards, one an account; a page of the list and whether it goes on; one app's card, or that it lists none", async () => {
        const card = (account: string, name: string) => ({ account, name, line: `${name}'s line`, category: "Money", icon: `/listing/${account}/icon?v=b1`, pre_added: true, banner: "not read" });
        const read = (account: string, name: string) => ({ account, name, line: `${name}'s line`, category: "money", icon: `/listing/${account}/icon?v=b1`, preAdded: true });
        for (const open of [(h: HomeHooks) => h.myApps, (h: HomeHooks) => h.featured]) expect(await first(open, [card("tokens", "Wallet"), card("tokens", "Twice"), { name: "no account" }, card("chat", "Chat")])).toEqual(answered([read("tokens", "Wallet"), read("chat", "Chat")]));
        expect((await first((h) => h.myApps, "not a list")).data).toEqual([]);
        const edges = [{ node: card("tokens", "Wallet") }, { node: card("chat", "Chat") }];
        expect(await first((h) => h.apps("", ""), { edges, page_info: { has_next_page: true, end_cursor: "chat" } })).toEqual(answered({ cards: [read("tokens", "Wallet"), read("chat", "Chat")], more: true }));
        expect((await first((h) => h.apps("", ""), { edges, pageInfo: { hasNextPage: false, endCursor: "chat" } })).data?.more).toBe(false);
        expect((await first((h) => h.apps("", ""), null)).data).toEqual({ cards: [], more: false });
        expect(await first((h) => h.app("chat"), { card: card("chat", "Chat"), added: true })).toEqual(answered(read("chat", "Chat")));
        for (const none of [null, { card: null }, { card: { name: "no account" } }]) expect((await first((h) => h.app("chat"), none)).data, JSON.stringify(none)).toBeNull();
    });
    it("the settings file: its bytes, from the text the plugin writes them as (capitals or not); none where it answers none; what is not bytes is a failure", async () => {
        expect(await first((h) => h.settingsFile, "00FF80c3")).toEqual(answered(new Uint8Array([0, 0xff, 0x80, 0xc3])));
        expect((await first((h) => h.settingsFile, "")).data).toEqual(new Uint8Array(0));
        for (const none of [null, undefined, 7]) expect((await first((h) => h.settingsFile, none)).data).toBeNull();
        for (const not of ["0", "zz", "00 ff"]) expect((await first((h) => h.settingsFile, not)).error?.reason, not).toBe("not bytes");
    });
    it("a contact: only where the plugin answers that very account", async () => {
        expect(await first((h) => h.isContact("bob22"), { account: "bob22", nickname: "Bob" })).toEqual(answered(true));
        for (const not of [null, {}, { account: "carol3" }, "bob22"]) expect((await first((h) => h.isContact("bob22"), not)).data, JSON.stringify(not)).toBe(false);
    });
    it("what is read once: the store's own categories, the accounts of a host's registry, and an invitation's yes only where the plugin says `true`", async () => {
        const { hooks, answers } = made();
        answers(() => ["money", "social", "money", "not a category", 7]);
        expect(await hooks.categories()).toEqual(["money", "social"]);
        answers(() => ["files4", "files4", "alice1"]);
        expect([await hooks.claimants("files.example"), await hooks.myHosts()]).toEqual([["files4", "alice1"], ["files4", "alice1"]]);
        answers(() => ["files4", "Not A Name"]);
        expect([await hooks.claimants("files.example"), await hooks.myHosts()]).toEqual([[], []]);
        for (const [said, made_] of [[true, true], [false, false], ["true", false], [1, false], [null, false]] as const) {
            answers(() => said);
            expect(await hooks.madeMe(7), String(said)).toBe(made_);
        }
        answers(() => {
            throw new Error("no answer");
        });
        await expect(hooks.categories()).rejects.toThrow("no answer");
        await expect(hooks.claimants("files.example")).rejects.toThrow("no answer");
        await expect(hooks.madeMe(7)).rejects.toThrow("no answer");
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

describe("when the live hooks ask again by themselves: a plugin's event, and nothing else", () => {
    it("THE FUEL, 600 ms after the resource plugin says the account paid or the wallet's says its balance moved: once for several said together, and not before", async () => {
        vi.useFakeTimers();
        const { hooks, asked, answers, tells } = made();
        let balance = 50;
        answers(() => ({ enabled: true, token: 1, balance: String(balance), capacity: "100" }));
        const fuel = watching(hooks.fuel);
        const money = watching(hooks.money(1));
        await turn();
        const before = asked.length;
        const again: Asked = ["vserver", "fuel", undefined];
        balance = 40;
        tells("vserver", "billed", 12);
        vi.advanceTimersByTime(FIGURES_AFTER_MS - 100);
        tells("tokens", "balance_changed", 12);
        vi.advanceTimersByTime(FIGURES_AFTER_MS - 1);
        await turn();
        expect(asked.slice(before)).toEqual([]);
        vi.advanceTimersByTime(1);
        await turn();
        // (The fuel alone: the balance is asked for by whoever watches it, after the fuel.)
        expect(asked.slice(before)).toEqual([again]);
        expect(fuel.items.map((item) => item.data?.balance)).toEqual(["50", "40"]);
        expect(money.items.map((item) => item.data)).toEqual([null]);
        // EACH OF THE TWO ALONE has it asked for.
        balance = 30;
        tells("vserver", "billed", 13);
        vi.advanceTimersByTime(FIGURES_AFTER_MS);
        await turn();
        expect(asked.slice(before)).toEqual([again, again]);
        balance = 20;
        tells("tokens", "balance_changed", 14);
        vi.advanceTimersByTime(FIGURES_AFTER_MS);
        await turn();
        expect(asked.slice(before)).toEqual([again, again, again]);
        expect(fuel.items.map((item) => item.data?.balance)).toEqual(["50", "40", "30", "20"]);
        // No longer watched: not asked for again, and nothing is handed.
        fuel.stop();
        tells("vserver", "billed", 15);
        vi.advanceTimersByTime(FIGURES_AFTER_MS);
        await turn();
        expect(asked.slice(before)).toEqual([again, again, again]);
        expect(fuel.items.map((item) => item.data?.balance)).toEqual(["50", "40", "30", "20"]);
    });
    it("THE ACCOUNT'S APPS, at once when the store's plugin says they changed; a watch that was stopped is not asked for, and the plugin is listened to once however often it is watched", async () => {
        const { hooks, asked, answers, tells } = made();
        let mine = [{ account: "tokens", name: "Wallet" }];
        answers(() => mine);
        // (Watched, stopped, and watched again: as the dock does each time it reads its list anew.)
        watching(hooks.myApps).stop();
        const apps = watching(hooks.myApps);
        await turn();
        mine = [...mine, { account: "chat", name: "Chat" }];
        tells("appstore", "changed");
        await turn();
        expect(asked).toEqual([["appstore", "my_apps", undefined], ["appstore", "my_apps", undefined], ["appstore", "my_apps", undefined]]);
        expect(apps.items.map((item) => item.data?.map((card) => card.account))).toEqual([["tokens"], ["tokens", "chat"]]);
        // (The list and the featured apps have no event: they are not asked for again.)
        const others = [watching(hooks.apps("", "")), watching(hooks.featured)];
        await turn();
        const before = asked.length;
        tells("appstore", "changed");
        await turn();
        expect(asked.slice(before)).toEqual([["appstore", "my_apps", undefined]]);
        expect(others.map((other) => other.items.length)).toEqual([1, 1]);
    });
    it("A CONTACT, when the plugin says the contacts changed: FIRST that the answer handed before holds no longer, then the answer now", async () => {
        const { hooks, asked, answers, tells } = made();
        let contacts = ["bob22"];
        answers((_app, _method, args) => (contacts.includes((args as { account: string }).account) ? args : null));
        const bob = watching(hooks.isContact("bob22"));
        await turn();
        contacts = [];
        tells("contacts", "contacts_changed");
        // (At once, before anything is answered: whoever keeps the old answer lets go of it now.)
        expect(bob.items).toEqual([answered(true), { pending: false, followed: false }]);
        await turn();
        expect(bob.items[2]).toEqual(answered(false));
        expect(asked).toEqual([["contacts", "contact", { account: "bob22" }], ["contacts", "contact", { account: "bob22" }]]);
    });
    it("a contact's watch that is stopped when it is told so is not asked for again", async () => {
        const { hooks, asked, tells } = made();
        const stop: (() => void)[] = [];
        const items: Live<boolean>[] = [];
        stop.push(hooks.isContact("bob22")((now) => void (items.push(now), now.data === undefined && !now.error && stop[0]())));
        await turn();
        tells("contacts", "contacts_changed");
        await turn();
        expect([asked, items]).toEqual([[["contacts", "contact", { account: "bob22" }]], [answered(false), { pending: false, followed: false }]]);
    });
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
        const stopped = watching(hooks.featured);
        stopped.stop();
        await hooks.categories();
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
        const one = firstOf(hooks.app("chat"));
        hooks.began("bob22");
        late[0]({ card: { account: "chat", name: "the account before's" } });
        await expect(one).rejects.toThrow(NO_LONGER_ASKED);
        expect(asked).toEqual([["appstore", "app", { account: "chat" }]]);
    });
    it("an answer on its way for the account before is not handed on, and nothing is asked while nobody is signed in", async () => {
        const { hooks, asked, answers, tells } = made();
        const late: ((said: unknown) => void)[] = [];
        answers(() => new Promise((said) => late.push(said)));
        const apps = watching(hooks.myApps);
        const once: Asked = ["appstore", "my_apps", undefined];
        const handed = () => apps.items.map((item) => item.data?.map((card) => card.account));
        hooks.began("bob22");
        late[0]([{ account: "tokens", name: "the account before's" }]);
        late[1]([{ account: "chat", name: "Chat" }]);
        await turn();
        expect(handed()).toEqual([undefined, ["chat"]]);
        // Signed out while an answer is on its way: it is nobody's, and nothing is asked for nobody.
        tells("appstore", "changed");
        hooks.began(null);
        late[2]([{ account: "ipfs", name: "the account before's" }]);
        await turn();
        expect([handed(), asked]).toEqual([[undefined, ["chat"], undefined], [once, once, once]]);
        // (Somebody signs in again: asked for them.)
        hooks.began("carol3");
        expect(asked).toEqual([once, once, once, once]);
    });
    it("what a plugin said of the account before does not have the fuel asked for again", async () => {
        vi.useFakeTimers();
        const { hooks, asked, tells } = made();
        watching(hooks.fuel);
        tells("vserver", "billed", 7);
        hooks.began("bob22");
        vi.advanceTimersByTime(FIGURES_AFTER_MS);
        await turn();
        // (Once when it was opened, once for the new account.)
        expect(asked).toEqual([["vserver", "fuel", undefined], ["vserver", "fuel", undefined]]);
    });
    it("the same supervisor given again is not listened to twice; another one is listened to anew", async () => {
        const { hooks, way, asked, tells } = made();
        watching(hooks.myApps);
        hooks.connect(way);
        tells("appstore", "changed");
        expect(asked).toEqual([["appstore", "my_apps", undefined], ["appstore", "my_apps", undefined]]);
        const other = door();
        hooks.connect(other.way);
        other.tells("appstore", "changed");
        expect(other.asked).toEqual([["appstore", "my_apps", undefined]]);
    });
});

describe("what the person does comes back as a receipt, never as a failure thrown", () => {
    const pressed: [string, (hooks: HomeHooks) => Promise<unknown>][] = CALLED.slice(4).map(([name, call]) => [name, call]);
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
        // (Adding an app and writing the settings answer nothing to read: done is done.)
        answers(() => null);
        expect([await hooks.addApp("chat"), await hooks.writeSettings(BYTES)]).toEqual([{ state: "applied" }, { state: "applied" }]);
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
        return { ...made({ provider: { request: (values) => real.request(values), read: (answer) => (read.push(answer), reads(answer)) } }), read };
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
        await vi.dynamicImportSettled();
        await turn();
        expect(plugins.lives.map((one) => [one.app, one.query])).toEqual([["profiles", daves()]]);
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
