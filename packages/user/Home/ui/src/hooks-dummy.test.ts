// THE DUMMY HOOKS (hooks-dummy.ts): every value has an answer, each can be put in each state a view must draw, and
// what the person does changes what is watched.
import { describe, expect, it } from "vitest";

import type { BackgroundActed, BackgroundAsked, BackgroundHooks, BackgroundOver, HomeHooks, Live, Watch } from "./hooks";
import { type ReadOnce, type Shown, type Watched, hooksDummy } from "./hooks-dummy";

const watching = <T>(watch: Watch<T>) => {
    const items: Live<T>[] = [];
    return { items, stop: watch((now) => void items.push(now)) };
};
/** Everything watched, by its name. */
const WATCHED: [Watched, (hooks: HomeHooks & BackgroundHooks) => Watch<unknown>][] = [
    ["fuel", (h) => h.fuel],
    ["money", (h) => h.money(1)],
    ["changedKeys", (h) => h.changedKeys],
    ["rolesOf", (h) => h.rolesOf("alice1")],
    ["myApps", (h) => h.myApps],
    ["apps", (h) => h.apps("", "")],
    ["featured", (h) => h.featured],
    ["app", (h) => h.app("chat")],
    ["settingsFile", (h) => h.settingsFile],
    ["isContact", (h) => h.isContact("bob22")],
    ["provider", (h) => h.provider("dave4")],
    ["backgroundList", (h) => h.backgroundList],
];
const ONCE: [ReadOnce, (hooks: HomeHooks) => Promise<unknown>][] = [
    ["categories", (h) => h.categories()],
    ["claimants", (h) => h.claimants("files.example")],
    ["myHosts", (h) => h.myHosts()],
    ["madeMe", (h) => h.madeMe(7)],
];

describe("the dummy's sample: one person's dock", () => {
    it("every value is answered inside the call that opens it, as followed and confirmed, from the sample", () => {
        const { hooks, data } = hooksDummy();
        const got = (watch: Watch<unknown>) => watching(watch).items;
        expect(got(hooks.fuel)).toEqual([{ pending: false, followed: true, data: data.fuel }]);
        expect(got(hooks.money(1))).toEqual([{ pending: false, followed: true, data: { amount: "40.0000", label: "psi" } }]);
        expect(got(hooks.money(2))[0].data).toBeNull();
        expect(got(hooks.changedKeys)[0].data).toEqual(data.changedKeys);
        expect(got(hooks.rolesOf("alice1"))[0].data).toEqual(data.roles.alice1);
        expect(got(hooks.rolesOf("bakery5"))[0].data).toEqual([]);
        expect((got(hooks.myApps)[0].data as { account: string }[]).map((card) => card.account)).toEqual(data.mine);
        expect((got(hooks.featured)[0].data as { name: string }[]).map((card) => card.name)).toEqual(["Forum", "Exchange"]);
        expect(got(hooks.app("chat"))[0].data).toMatchObject({ account: "chat", name: "Chat" });
        expect(got(hooks.app("nosuch1"))[0].data).toBeNull();
        expect(got(hooks.settingsFile)[0].data).toBeNull();
        expect([got(hooks.isContact("bob22"))[0].data, got(hooks.isContact("erin5"))[0].data]).toEqual([true, false]);
        expect([got(hooks.provider("dave4"))[0].data, got(hooks.provider("bob22"))[0].data]).toEqual(["https://other.example", ""]);
    });
    it("the store's list is the listing by category and by the start of a name, whatever the capitals", () => {
        const { hooks } = hooksDummy();
        const names = (category: string, search: string) => (watching(hooks.apps(category, search)).items[0].data?.cards ?? []).map((card) => card.name);
        expect(names("money", "")).toEqual(["Wallet", "Exchange", "Mining"]);
        expect(names("", "m")).toEqual(["Mail", "Mining"]);
        expect(names("social", "CH")).toEqual(["Chat"]);
        expect(names("games", "")).toEqual([]);
        expect(watching(hooks.apps("", "")).items[0].data?.more).toBe(false);
    });
    it("what is read once is answered from the sample too", async () => {
        const { hooks, data } = hooksDummy();
        expect(await hooks.categories()).toEqual(data.categories);
        expect([await hooks.claimants("files.example"), await hooks.claimants("other.example"), await hooks.myHosts()]).toEqual([["files4"], [], ["files4"]]);
        expect([await hooks.madeMe(7), await hooks.madeMe(8)]).toEqual([true, false]);
    });
    it("its people have names as free accounts have them: four characters or more, with a digit", () => {
        const { data } = hooksDummy();
        const people = [data.account, ...data.contacts, ...Object.keys(data.providers), ...Object.keys(data.roles), ...data.changedKeys.keys.map((key) => key.account), ...Object.values(data.roles).flatMap((rows) => rows.map((row) => row.account)), ...data.myHosts];
        expect(people.filter((name) => !/^(?=.*\d)[a-z][a-z0-9-]{3,17}$/.test(name))).toEqual([]);
    });
});

describe("each value in each state a view must draw (put)", () => {
    const STATES: [Shown, (data: unknown) => unknown[]][] = [
        ["answered", (data) => [{ pending: false, followed: true, data }]],
        ["pending", (data) => [{ pending: true, followed: true, data }]],
        ["not-followed", (data) => [{ pending: false, followed: false, data }]],
        ["waiting", () => []],
    ];
    it.each(WATCHED)("%s: answered, with something unconfirmed, not followed, not answered yet, and failed with its reason", (name, open) => {
        const dummy = hooksDummy();
        const data = watching(open(dummy.hooks)).items[0].data;
        const held = watching(open(dummy.hooks));
        for (const [state, handed] of STATES) {
            const before = held.items.length;
            dummy.put(name, state);
            // (Whoever watches is handed it so now, and whoever opens it later is too.)
            expect(held.items.slice(before), String(state)).toEqual(handed(data));
            expect(watching(open(dummy.hooks)).items, String(state)).toEqual(handed(data));
        }
        dummy.put(name, { error: "The vault is locked." });
        const failed = held.items[held.items.length - 1];
        expect([failed.pending, failed.followed, failed.data, failed.error?.reason]).toEqual([false, false, undefined, "The vault is locked."]);
        // "Try again": noted, and the watch is handed what the value is by then.
        dummy.put(name, "answered");
        const before = held.items.length;
        failed.error?.retry();
        expect(dummy.retried).toEqual([name]);
        expect(held.items.slice(before)).toEqual([{ pending: false, followed: true, data }]);
    });
    it("a value put in a state says nothing to who watches another, or to a watch that was stopped", () => {
        const dummy = hooksDummy();
        const fuel = watching(dummy.hooks.fuel);
        const apps = watching(dummy.hooks.myApps);
        apps.stop();
        dummy.put("myApps", "pending");
        expect([fuel.items.length, apps.items.length]).toEqual([1, 1]);
    });
    it.each(ONCE)("%s, read once: failed with its reason; not answered yet", async (name, read) => {
        const dummy = hooksDummy();
        dummy.put(name, { error: "It could not be read." });
        await expect(read(dummy.hooks)).rejects.toThrow("It could not be read.");
        dummy.put(name, "waiting");
        expect(await Promise.race([read(dummy.hooks), Promise.resolve("nothing yet")])).toBe("nothing yet");
    });
});

describe("what the person does changes the sample, and whoever watches is handed it", () => {
    it("an app added is among the account's apps; a changed key settled is gone from the list; the settings written are the file's bytes", async () => {
        const dummy = hooksDummy();
        const apps = watching(dummy.hooks.myApps);
        const keys = watching(dummy.hooks.changedKeys);
        const file = watching(dummy.hooks.settingsFile);
        expect(await dummy.hooks.addApp("forum")).toEqual({ state: "applied" });
        expect(apps.items[1].data?.map((card) => card.name)).toEqual(["Wallet", "Chat", "Files", "Contacts", "Profile", "Resources", "Forum"]);
        // (Added twice, or an app the store does not list: the list is what it was.)
        await dummy.hooks.addApp("forum");
        await dummy.hooks.addApp("nosuch1");
        expect(dummy.data.mine).toEqual(["tokens", "chat", "ipfs", "contacts", "profiles", "vserver", "forum"]);
        expect(apps.items[apps.items.length - 1].data?.map((card) => card.account)).toEqual(dummy.data.mine);
        // (Removed: it has left the account's apps, and whoever watches them is handed the rest. One that is not among them: as it was.)
        expect(await dummy.hooks.removeApp("chat")).toEqual({ state: "applied" });
        expect(apps.items[apps.items.length - 1].data?.map((card) => card.account)).toEqual(["tokens", "ipfs", "contacts", "profiles", "vserver", "forum"]);
        await dummy.hooks.removeApp("nosuch1");
        expect(dummy.data.mine).toEqual(["tokens", "ipfs", "contacts", "profiles", "vserver", "forum"]);
        const key = dummy.data.changedKeys.keys[0];
        expect(await dummy.hooks.dismissKey({ ...key, now: "0000 0000 0000 0000" })).toEqual({ state: "applied" });
        expect(keys.items[keys.items.length - 1].data?.keys).toEqual([key]);
        expect(await dummy.hooks.adoptKey(key)).toEqual({ state: "applied" });
        expect(keys.items[keys.items.length - 1].data?.keys).toEqual([]);
        const bytes = new Uint8Array([0, 0xff, 0x80]);
        expect(await dummy.hooks.writeSettings(bytes)).toEqual({ state: "applied" });
        expect(file.items[1].data).toBe(bytes);
        expect(dummy.done.map((one) => one.did)).toEqual(["addApp", "addApp", "addApp", "removeApp", "removeApp", "dismissKey", "adoptKey", "writeSettings"]);
        expect(dummy.done[0].with).toBe("forum");
    });
    it("a press that is answered otherwise changes nothing: refused with its reason, or one the person must still be asked about", async () => {
        const dummy = hooksDummy();
        const apps = watching(dummy.hooks.myApps);
        dummy.answer("addApp", { state: "refused", refused: "Not enough fuel." });
        expect(await dummy.hooks.addApp("forum")).toEqual({ state: "refused", refused: "Not enough fuel." });
        dummy.answer("addApp", { state: "needs-user" });
        expect(await dummy.hooks.addApp("forum")).toEqual({ state: "needs-user" });
        dummy.answer("removeApp", { state: "refused", refused: "Not enough fuel." });
        expect(await dummy.hooks.removeApp("chat")).toEqual({ state: "refused", refused: "Not enough fuel." });
        expect([apps.items.length, dummy.data.mine.includes("forum"), dummy.data.mine.includes("chat"), dummy.done.length]).toEqual([1, false, true, 3]);
    });
    it("another account, a change of members, and the start again", () => {
        const dummy = hooksDummy();
        const open = WATCHED.map(([, opens]) => watching(opens(dummy.hooks)));
        dummy.hooks.began("bob22");
        expect([dummy.data.account, open.map((watch) => watch.items.length)]).toEqual(["bob22", WATCHED.map(() => 2)]);
        const members = watching(dummy.hooks.members("auth-multi"));
        const others = watching(dummy.hooks.members("union-vote"));
        dummy.membersChanged("auth-multi", 41);
        dummy.membersChanged("auth-multi");
        expect([members.items, others.items]).toEqual([[{ pending: false, followed: true, data: { block: 41 } }, { pending: false, followed: true, data: {} }], []]);
        // (No longer listened for: nothing more is handed.)
        members.stop();
        dummy.membersChanged("auth-multi", 42);
        expect(members.items.map((item) => item.data)).toEqual([{ block: 41 }, {}]);
        // As at the start: the sample, every value answered, nothing done; whoever watches is handed it.
        dummy.data.fuel.balance = "1";
        dummy.put("fuel", { error: "It could not be read." });
        open[0].items[open[0].items.length - 1].error?.retry();
        dummy.put("fuel", "pending");
        void dummy.hooks.addApp("forum");
        expect([dummy.done.length, dummy.retried]).toEqual([1, ["fuel"]]);
        dummy.reset();
        expect(open[0].items[open[0].items.length - 1]).toEqual({ pending: false, followed: true, data: { enabled: true, token: 1, balance: "7200000", capacity: "10000000" } });
        expect([dummy.data.account, dummy.data.mine.includes("forum"), dummy.done, dummy.retried]).toEqual(["alice1", false, [], []]);
    });
});

// ACTING IN THE BACKGROUND, as the supervisor answers Home (Supervisor BACKGROUND-SEND.md, "For Home"): the question an
// app's page asks, what each answer keeps, the list of the apps that asked, and its own refusals.
describe("acting in the background: the supervisor's side, as the dummy answers it", () => {
    const listening = (hooks: BackgroundHooks) => {
        const events: (BackgroundAsked | BackgroundOver)[] = [];
        return { events, stop: hooks.backgroundAsks((event) => void events.push(event)) };
    };
    const rows = (hooks: BackgroundHooks) => (watching(hooks.backgroundList).items[0].data ?? []).map((row) => [row.app, row.on, row.reason]);

    it("nobody has asked: the list is there and has no app in it", () => {
        const { hooks } = hooksDummy();
        expect(watching(hooks.backgroundList).items).toEqual([{ pending: false, followed: true, data: [] }]);
    });
    it("an app asks: the question is put to whoever listens, with its own number, the app and the reason as given; one question for an app", () => {
        const dummy = hooksDummy();
        const heard = listening(dummy.hooks);
        const first = dummy.backgroundAsk("mail", "Fetch new mail while you are away");
        const second = dummy.backgroundAsk("psitube", "Finish uploads");
        expect(heard.events).toEqual([
            { kind: "dock-background-ask", session: 1, ask: first, app: "mail", reason: "Fetch new mail while you are away" },
            { kind: "dock-background-ask", session: 1, ask: second, app: "psitube", reason: "Finish uploads" },
        ]);
        expect(first).not.toBe(second);
        // (Asked again while its question is up: that question, and nobody is asked twice.)
        expect([dummy.backgroundAsk("mail", "Again"), heard.events.length]).toEqual([first, 2]);
        expect(dummy.backgroundAsking.map((one) => [one.app, one.reason])).toEqual([
            ["mail", "Fetch new mail while you are away"],
            ["psitube", "Finish uploads"],
        ]);
        // (Who no longer listens is told nothing.)
        heard.stop();
        dummy.backgroundAsk("tokens", "Send what you scheduled");
        expect(heard.events.length).toBe(2);
    });
    it('"Allow" is kept as on and "Not now" as off, each with the reason asked with; whoever watches the list is handed it, by name', async () => {
        const dummy = hooksDummy();
        const list = watching(dummy.hooks.backgroundList);
        const tube = dummy.backgroundAsk("psitube", "Finish uploads")!;
        const mail = dummy.backgroundAsk("mail", "Fetch new mail")!;
        expect(await dummy.hooks.backgroundAnswer({ session: 1, ask: tube }, "not-now", 0)).toEqual({ ok: true });
        expect(await dummy.hooks.backgroundAnswer({ session: 1, ask: mail }, "allow", 1200)).toEqual({ ok: true });
        expect(list.items.map((item) => item.data?.map((row) => [row.app, row.on, row.reason]))).toEqual([
            [],
            [["psitube", false, "Finish uploads"]],
            [
                ["mail", true, "Fetch new mail"],
                ["psitube", false, "Finish uploads"],
            ],
        ]);
        expect(list.items[2].data?.every((row) => Number.isFinite(row.at) && row.at > 0)).toBe(true);
        expect(dummy.backgroundAsking).toEqual([]);
        expect(dummy.done).toEqual([
            { did: "backgroundAnswer", with: { session: 1, ask: tube, answer: "not-now", shown_ms: 0 } },
            { did: "backgroundAnswer", with: { session: 1, ask: mail, answer: "allow", shown_ms: 1200 } },
        ]);
        // (An app that was asked is answered from its row: no question.)
        const heard = listening(dummy.hooks);
        expect([dummy.backgroundAsk("mail", "Fetch new mail"), dummy.backgroundAsk("psitube", "Finish uploads"), heard.events]).toEqual([undefined, undefined, []]);
    });
    it("closed with nothing pressed: nothing is kept, the question is done with, and the app may ask again", async () => {
        const dummy = hooksDummy();
        const list = watching(dummy.hooks.backgroundList);
        const heard = listening(dummy.hooks);
        const ask = dummy.backgroundAsk("mail", "Fetch new mail")!;
        expect(await dummy.hooks.backgroundAnswer({ session: 1, ask }, "undecided", 300)).toEqual({ ok: true });
        expect([list.items.length, rows(dummy.hooks), dummy.backgroundAsking]).toEqual([1, [], []]);
        const again = dummy.backgroundAsk("mail", "Fetch new mail");
        expect([again !== undefined && again !== ask, heard.events.length]).toEqual([true, 2]);
    });
    it('"Allow" pressed on a question that was up for less than 1200 ms is refused as too soon, and the question stays; "Not now" is not', async () => {
        const dummy = hooksDummy();
        const ask = dummy.backgroundAsk("mail", "Fetch new mail")!;
        expect(await dummy.hooks.backgroundAnswer({ session: 1, ask }, "allow", 1199)).toEqual({ ok: false, why: "too-soon" });
        expect([rows(dummy.hooks), dummy.backgroundAsking.length]).toEqual([[], 1]);
        expect(await dummy.hooks.backgroundAnswer({ session: 1, ask }, "not-now", 1199)).toEqual({ ok: true });
        expect(rows(dummy.hooks)).toEqual([["mail", false, "Fetch new mail"]]);
    });
    it("what is not an answer is refused; an answer to a question that is over, or to another session's, is taken and changes nothing", async () => {
        const dummy = hooksDummy();
        const ask = dummy.backgroundAsk("mail", "Fetch new mail")!;
        expect(await dummy.hooks.backgroundAnswer({ session: 1, ask }, "yes" as "allow", 5000)).toEqual({ ok: false, why: "not-an-answer" });
        expect(await dummy.hooks.backgroundAnswer({ session: 1, ask }, "allow", Number.NaN)).toEqual({ ok: false, why: "not-an-answer" });
        expect(await dummy.hooks.backgroundAnswer({ session: 1, ask: 1.5 }, "allow", 5000)).toEqual({ ok: false, why: "not-an-answer" });
        expect(await dummy.hooks.backgroundAnswer({ session: 2, ask }, "allow", 5000)).toEqual({ ok: true });
        expect(await dummy.hooks.backgroundAnswer({ session: 1, ask: ask + 7 }, "allow", 5000)).toEqual({ ok: true });
        expect([rows(dummy.hooks), dummy.backgroundAsking.length]).toEqual([[], 1]);
    });
    it("the call a question was asked in ended: whoever listens is told it is over, once, and nothing is kept", async () => {
        const dummy = hooksDummy();
        const heard = listening(dummy.hooks);
        const mail = dummy.backgroundAsk("mail", "Fetch new mail")!;
        const tube = dummy.backgroundAsk("psitube", "Finish uploads")!;
        dummy.backgroundOver(tube);
        dummy.backgroundOver(tube);
        expect(heard.events.slice(2)).toEqual([{ kind: "dock-background-over", session: 1, ask: tube }]);
        expect(dummy.backgroundAsking.map((one) => one.ask)).toEqual([mail]);
        expect(await dummy.hooks.backgroundAnswer({ session: 1, ask: tube }, "allow", 5000)).toEqual({ ok: true });
        expect(rows(dummy.hooks)).toEqual([]);
    });
    it("a switch: turned for an app that asked, and whoever watches is handed the list; refused for one that never asked and for what is no app", async () => {
        const dummy = hooksDummy();
        dummy.data.background = [
            { app: "tokens", on: true, reason: "Send what you scheduled", at: 3 },
            { app: "mail", on: true, reason: "Fetch new mail", at: 1 },
        ];
        const list = watching(dummy.hooks.backgroundList);
        expect(list.items[0].data?.map((row) => row.app)).toEqual(["mail", "tokens"]);
        expect(await dummy.hooks.backgroundSet("mail", false)).toEqual({ ok: true });
        expect(list.items[1].data?.map((row) => [row.app, row.on, row.reason])).toEqual([
            ["mail", false, "Fetch new mail"],
            ["tokens", true, "Send what you scheduled"],
        ]);
        expect(await dummy.hooks.backgroundSet("mail", true)).toEqual({ ok: true });
        expect(list.items[2].data?.map((row) => [row.app, row.on])).toEqual([
            ["mail", true],
            ["tokens", true],
        ]);
        expect(await dummy.hooks.backgroundSet("chat", true)).toEqual({ ok: false, why: "not-asked" });
        expect(await dummy.hooks.backgroundSet("Not An App", true)).toEqual({ ok: false, why: "not-an-app" });
        expect(await dummy.hooks.backgroundSet("mail", "yes" as unknown as boolean)).toEqual({ ok: false, why: "not-an-app" });
        expect([list.items.length, rows(dummy.hooks).map(([app]) => app)]).toEqual([3, ["mail", "tokens"]]);
        expect(dummy.done.map((one) => one.with)).toEqual([
            { app: "mail", on: false },
            { app: "mail", on: true },
            { app: "chat", on: true },
            { app: "Not An App", on: true },
            { app: "mail", on: "yes" },
        ]);
    });
    it("what the supervisor is put to refuse is refused in its word and changes nothing; from the start again nothing is refused and the questions that were up are over", async () => {
        const dummy = hooksDummy();
        dummy.data.background = [{ app: "mail", on: true, reason: "Fetch new mail", at: 1 }];
        const list = watching(dummy.hooks.backgroundList);
        const heard = listening(dummy.hooks);
        const ask = dummy.backgroundAsk("psitube", "Finish uploads")!;
        dummy.refuse("backgroundAnswer", "not-signed-in");
        dummy.refuse("backgroundSet", "unavailable");
        expect(await dummy.hooks.backgroundAnswer({ session: 1, ask }, "allow", 5000)).toEqual({ ok: false, why: "not-signed-in" });
        expect(await dummy.hooks.backgroundSet("mail", false)).toEqual({ ok: false, why: "unavailable" });
        expect([list.items.length, rows(dummy.hooks), dummy.backgroundAsking.length]).toEqual([1, [["mail", true, "Fetch new mail"]], 1]);
        dummy.reset();
        expect(heard.events.slice(1)).toEqual([{ kind: "dock-background-over", session: 1, ask }]);
        expect([dummy.backgroundAsking, list.items[list.items.length - 1].data]).toEqual([[], []]);
        const next = dummy.backgroundAsk("psitube", "Finish uploads")!;
        expect(await dummy.hooks.backgroundAnswer({ session: 1, ask: next }, "allow", 5000)).toEqual({ ok: true });
        expect(await dummy.hooks.backgroundSet("psitube", false)).toEqual({ ok: true });
    });
    it("put to refuse no longer (no word given): that one is done again as asked, and the other is refused still", async () => {
        const dummy = hooksDummy();
        dummy.data.background = [{ app: "mail", on: true, reason: "Fetch new mail", at: 1 }];
        dummy.refuse("backgroundAnswer", "not-signed-in");
        dummy.refuse("backgroundSet", "unavailable");
        dummy.refuse("backgroundSet");
        expect(await dummy.hooks.backgroundSet("mail", false)).toEqual({ ok: true });
        expect(rows(dummy.hooks)).toEqual([["mail", false, "Fetch new mail"]]);
        const ask = dummy.backgroundAsk("psitube", "Finish uploads")!;
        expect(await dummy.hooks.backgroundAnswer({ session: 1, ask }, "allow", 5000)).toEqual({ ok: false, why: "not-signed-in" });
    });
});

describe("acting in the background: what an app submitted, as the dummy tells it", () => {
    /** A dummy with a row that is on, one that is off, and whoever listens. */
    const heard = () => {
        const dummy = hooksDummy();
        dummy.data.background = [
            { app: "mail", on: true, reason: "Fetch new mail", at: 1 },
            { app: "psitube", on: false, reason: "Finish uploads", at: 2 },
        ];
        const events: BackgroundActed[] = [];
        const stop = dummy.hooks.backgroundActs((event) => void events.push(event));
        return { dummy, events, stop };
    };

    it("an app whose switch is on submits: whoever listens is told the app, when, the fuel, that it was applied, and the app's words", () => {
        const { dummy, events } = heard();
        expect(dummy.backgroundAct("mail", "Fetched 3 new messages", { at: 1234, fuel: "40000", applied: false })).toBe(true);
        expect(events).toEqual([{ kind: "dock-background-acted", session: 1, app: "mail", at: 1234, fuel: "40000", applied: false, words: "Fetched 3 new messages" }]);
    });
    it("said with nothing more: applied, no fuel, now", () => {
        const { dummy, events } = heard();
        const before = Date.now();
        dummy.backgroundAct("mail", "");
        expect([events[0].applied, events[0].fuel, events[0].words]).toEqual([true, "0", ""]);
        expect(events[0].at).toBeGreaterThanOrEqual(before);
    });
    it("an app whose switch is off, and one that never asked, cannot: nothing is submitted and nobody is told", () => {
        const { dummy, events } = heard();
        expect([dummy.backgroundAct("psitube", "Uploaded"), dummy.backgroundAct("chat", "Delivered")]).toEqual([false, false]);
        expect(events).toEqual([]);
    });
    it("switched off by the person, the app can no longer; switched on again, it can", async () => {
        const { dummy, events } = heard();
        await dummy.hooks.backgroundSet("mail", false);
        expect(dummy.backgroundAct("mail", "Fetched")).toBe(false);
        await dummy.hooks.backgroundSet("mail", true);
        expect(dummy.backgroundAct("mail", "Fetched")).toBe(true);
        expect(events.map((event) => event.words)).toEqual(["Fetched"]);
    });
    it("whoever stopped listening is not told, and each listener has its own copy", () => {
        const { dummy, events, stop } = heard();
        const other: BackgroundActed[] = [];
        dummy.hooks.backgroundActs((event) => void other.push(event));
        dummy.backgroundAct("mail", "one");
        events[0].words = "changed by a listener";
        stop();
        dummy.backgroundAct("mail", "two");
        expect(events.length).toBe(1);
        expect(other.map((event) => event.words)).toEqual(["one", "two"]);
    });
});
