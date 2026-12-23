// THE DUMMY HOOKS (hooks-dummy.ts): every value has an answer, each can be put in each state a view must draw, and
// what the person does changes what is watched.
import { afterEach, describe, expect, it, vi } from "vitest";

import type { BackgroundActed, BackgroundAsked, BackgroundHooks, BackgroundOver, HomeHooks, Live, SignedAsked, SignedElsewhere, SignedHooks, SignedOver, Watch } from "./hooks";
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
    ["signedList", (h) => h.signedList],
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
    it("an app added is among the account's apps; a changed key settled is gone from the list", async () => {
        const dummy = hooksDummy();
        const apps = watching(dummy.hooks.myApps);
        const keys = watching(dummy.hooks.changedKeys);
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
        expect(dummy.done.map((one) => one.did)).toEqual(["addApp", "addApp", "addApp", "removeApp", "removeApp", "dismissKey", "adoptKey"]);
        expect(dummy.done[0].with).toBe("forum");
    });
    // THE SETTINGS FILE, as the Files app keeps it for the dock's plugin: read with its id, and written only by a
    // writer that names the id the file has.
    const ONE = new Uint8Array([0, 0xff, 0x80]);
    const TWO = new Uint8Array([1, 2]);
    const hex = (bytes: Uint8Array | null | undefined) => bytes && [...bytes].map((byte) => byte.toString(16).padStart(2, "0")).join("");
    it("the settings file is made by a write that names no file, and whoever watches is handed its bytes with its id; a second write that names none is not done", async () => {
        const dummy = hooksDummy();
        const file = watching(dummy.hooks.settingsFile);
        const made = await dummy.hooks.settingsWriteIf(ONE, null);
        const now = file.items[1].data;
        expect([made.state, made.state === "written" && made.id.length, hex(now?.bytes), hex(now?.id) === hex(made.state === "written" ? made.id : null)]).toEqual(["written", 36, "00ff80", true]);
        expect(await dummy.hooks.settingsWriteIf(TWO, null)).toEqual({ state: "changed", id: now?.id });
        expect([file.items.length, hex(dummy.data.settingsFile?.bytes), dummy.done.map((one) => one.did)]).toEqual([2, "00ff80", ["settingsWriteIf", "settingsWriteIf"]]);
    });
    it("a write that names the id the file has is done, under another id; one that names the id of before is not, and is told the id the file has", async () => {
        const dummy = hooksDummy();
        const first = await dummy.hooks.settingsWriteIf(ONE, null);
        if (first.state !== "written") throw new Error("not written");
        const second = await dummy.hooks.settingsWriteIf(TWO, first.id);
        if (second.state !== "written") throw new Error("not written");
        expect([hex(second.id) === hex(first.id), hex(dummy.data.settingsFile?.bytes)]).toEqual([false, "0102"]);
        // (And one that names an id which differs from the file's in its last byte only.)
        const near = second.id.slice();
        near[35] ^= 1;
        expect([await dummy.hooks.settingsWriteIf(ONE, first.id), await dummy.hooks.settingsWriteIf(ONE, near), hex(dummy.data.settingsFile?.bytes)]).toEqual([{ state: "changed", id: second.id }, { state: "changed", id: second.id }, "0102"]);
        // (A write that names a file where there is none: not done, and told there is none.)
        expect(await hooksDummy().hooks.settingsWriteIf(ONE, first.id)).toEqual({ state: "changed", id: null });
    });
    it("what is handed and what is kept are copies: bytes changed afterwards by the writer or the reader change nothing", async () => {
        const dummy = hooksDummy();
        const file = watching(dummy.hooks.settingsFile);
        const mine = ONE.slice();
        const made = await dummy.hooks.settingsWriteIf(mine, null);
        if (made.state !== "written") throw new Error("not written");
        const id = made.id.slice();
        mine[0] = 9;
        file.items[1].data!.bytes[1] = 9;
        file.items[1].data!.id[0] ^= 0xff;
        made.id[1] ^= 0xff;
        // (The file is what was written, under the id it was given: a write that names that id is taken.)
        const again = watching(dummy.hooks.settingsFile).items[0].data;
        expect([hex(again?.bytes), hex(again?.id) === hex(id), (await dummy.hooks.settingsWriteIf(TWO, id)).state]).toEqual(["00ff80", true, "written"]);
    });
    it("another writer's write replaces the file under an id of its own: whoever watches is handed it, and a write over what was read before is not done", async () => {
        const dummy = hooksDummy();
        const file = watching(dummy.hooks.settingsFile);
        const first = await dummy.hooks.settingsWriteIf(ONE, null);
        dummy.settingsElsewhere(TWO);
        const theirs = file.items[2].data;
        expect([hex(theirs?.bytes), hex(theirs?.id) === hex(first.state === "written" ? first.id : null)]).toEqual(["0102", false]);
        expect(await dummy.hooks.settingsWriteIf(ONE, first.state === "written" ? first.id : null)).toEqual({ state: "changed", id: theirs?.id });
    });
    it("outrun: each of the next writes finds the file written again from elsewhere, the same bytes under a new id, however fresh its read; then writes are taken again", async () => {
        const dummy = hooksDummy();
        const file = watching(dummy.hooks.settingsFile);
        await dummy.hooks.settingsWriteIf(ONE, null);
        dummy.settingsOutrun(2);
        const fresh = () => file.items[file.items.length - 1].data!;
        const tries = [];
        for (let n = 0; n < 3; ++n) tries.push([(await dummy.hooks.settingsWriteIf(TWO, fresh().id)).state, hex(fresh().bytes)]);
        expect([tries, file.items.length]).toEqual([[["changed", "00ff80"], ["changed", "00ff80"], ["written", "0102"]], 5]);
        // (Where there is no file, no other writer has anything to write again: the write that makes it is taken, and the next is outrun.)
        const none = hooksDummy();
        none.settingsOutrun(1);
        const made = await none.hooks.settingsWriteIf(ONE, null);
        expect([made.state, made.state === "written" && (await none.hooks.settingsWriteIf(TWO, made.id)).state]).toEqual(["written", "changed"]);
    });
    it("outrun by a writer with bytes of its own: the write finds THOSE in the file; an outrun after it that names none writes what is there, again", async () => {
        const dummy = hooksDummy();
        const file = watching(dummy.hooks.settingsFile);
        const fresh = () => file.items[file.items.length - 1].data!;
        await dummy.hooks.settingsWriteIf(ONE, null);
        const THEIRS = Uint8Array.of(7, 7);
        dummy.settingsOutrun(1, THEIRS);
        expect([(await dummy.hooks.settingsWriteIf(TWO, fresh().id)).state, hex(fresh().bytes)]).toEqual(["changed", "0707"]);
        const taken = await dummy.hooks.settingsWriteIf(TWO, fresh().id);
        dummy.settingsOutrun(1);
        expect([taken.state, (await dummy.hooks.settingsWriteIf(ONE, fresh().id)).state, hex(fresh().bytes)]).toEqual(["written", "changed", "0102"]);
    });
    it("a write that is refused says why, and nothing is written or compared", async () => {
        const dummy = hooksDummy();
        dummy.answer("settingsWriteIf", { state: "refused", refused: "Not enough fuel." });
        expect([await dummy.hooks.settingsWriteIf(ONE, null), dummy.data.settingsFile]).toEqual([{ state: "refused", refused: "Not enough fuel." }, null]);
        dummy.answer("settingsWriteIf", { state: "refused" });
        expect(await dummy.hooks.settingsWriteIf(ONE, null)).toStrictEqual({ state: "refused" });
        dummy.answer("settingsWriteIf", { state: "applied" });
        expect((await dummy.hooks.settingsWriteIf(ONE, null)).state).toBe("written");
    });
    it("the start again: no file, and no write is outrun", async () => {
        const dummy = hooksDummy();
        await dummy.hooks.settingsWriteIf(ONE, null);
        dummy.settingsOutrun(5);
        dummy.reset();
        const made = await dummy.hooks.settingsWriteIf(ONE, null);
        expect([made.state, made.state === "written" && (await dummy.hooks.settingsWriteIf(TWO, made.id)).state]).toEqual(["written", "written"]);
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
    it("a switch, BY THE TREE'S RULE FOR AN APP'S NAME: a name of 24 characters is an app's (one that never asked), and it is turned once it has asked; one of 25 is no app", async () => {
        const dummy = hooksDummy();
        const [long, longer] = ["a".repeat(24), "a".repeat(25)];
        const before = [await dummy.hooks.backgroundSet(long, false), await dummy.hooks.backgroundSet(longer, false)];
        dummy.data.background = [{ app: long, on: true, reason: "Fetch new mail", at: 1 }];
        expect([...before, await dummy.hooks.backgroundSet(long, false), rows(dummy.hooks)]).toEqual([{ ok: false, why: "not-asked" }, { ok: false, why: "not-an-app" }, { ok: true }, [[long, false, "Fetch new mail"]]]);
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

// THE RECORD OF WHAT THIS BROWSER SENT, as the supervisor answers Home (Supervisor SIGNED-LOG.md, "For Home"): the
// question it puts when an app's page reads with no line, the line each answer writes, the list of the apps that have
// one, its own refusals, and its notice of a transaction this browser did not send.
describe("the record of what this browser sent: the supervisor's side, as the dummy answers it", () => {
    afterEach(() => void vi.useRealTimers());
    const listening = (hooks: SignedHooks) => {
        const events: (SignedAsked | SignedOver)[] = [];
        return { events, stop: hooks.signedAsks((event) => void events.push(event)) };
    };
    const lines = (hooks: SignedHooks) => (watching(hooks.signedList).items[0].data ?? []).map((line) => [line.app, line.allowed]);

    it("nobody has asked: the list is there and has no app in it", () => {
        const { hooks } = hooksDummy();
        expect(watching(hooks.signedList).items).toEqual([{ pending: false, followed: true, data: [] }]);
    });
    it("an app's page reads with no line: the question is put to whoever listens, with its own number and the app, and no text of the app's; one question for an app", () => {
        const dummy = hooksDummy();
        const heard = listening(dummy.hooks);
        const first = dummy.signedAsk("chat");
        const second = dummy.signedAsk("forum");
        expect(heard.events).toEqual([
            { kind: "dock-signed-ask", session: 1, ask: first, app: "chat" },
            { kind: "dock-signed-ask", session: 1, ask: second, app: "forum" },
        ]);
        expect(first).not.toBe(second);
        expect(dummy.signedAsking.map((one) => one.app)).toEqual(["chat", "forum"]);
        // (Read again while its question is up: that question, and nobody is asked twice.)
        expect([dummy.signedAsk("chat"), heard.events.length]).toEqual([first, 2]);
        // (Who no longer listens is told nothing.)
        heard.stop();
        dummy.signedAsk("tokens");
        expect(heard.events.length).toBe(2);
    });
    it("it is not the question about background transactions: whoever listens for those is told nothing, and their list is as it was", async () => {
        const dummy = hooksDummy();
        const others: unknown[] = [];
        dummy.hooks.backgroundAsks((event) => void others.push(event));
        const background = watching(dummy.hooks.backgroundList);
        const ask = dummy.signedAsk("chat")!;
        await dummy.hooks.signedAnswer({ session: 1, ask }, "allow", 1200);
        expect([others, background.items.length, dummy.backgroundAsking]).toEqual([[], 1, []]);
    });
    it('"allow" writes a line that gives leave and "deny" one that does not; the question is over with its line, and whoever watches the list is handed it, by name', async () => {
        const dummy = hooksDummy();
        const list = watching(dummy.hooks.signedList);
        const heard = listening(dummy.hooks);
        const forum = dummy.signedAsk("forum")!;
        const chat = dummy.signedAsk("chat")!;
        expect(await dummy.hooks.signedAnswer({ session: 1, ask: forum }, "deny", 0)).toEqual({ ok: true });
        expect(await dummy.hooks.signedAnswer({ session: 1, ask: chat }, "allow", 1200)).toEqual({ ok: true });
        expect(list.items.map((item) => item.data?.map((line) => [line.app, line.allowed]))).toEqual([
            [],
            [["forum", false]],
            [
                ["chat", true],
                ["forum", false],
            ],
        ]);
        expect(list.items[2].data?.every((line) => Number.isFinite(line.at) && line.at > 0)).toBe(true);
        expect(heard.events.slice(2)).toEqual([
            { kind: "dock-signed-over", session: 1, ask: forum },
            { kind: "dock-signed-over", session: 1, ask: chat },
        ]);
        expect(dummy.signedAsking).toEqual([]);
        expect(dummy.done).toEqual([
            { did: "signedAnswer", with: { session: 1, ask: forum, answer: "deny", shown_ms: 0 } },
            { did: "signedAnswer", with: { session: 1, ask: chat, answer: "allow", shown_ms: 1200 } },
        ]);
    });
    it('"allow" pressed on a question that was in view for less than 1200 ms is refused as too soon, and the question stays; "deny" is not', async () => {
        const dummy = hooksDummy();
        const ask = dummy.signedAsk("chat")!;
        expect(await dummy.hooks.signedAnswer({ session: 1, ask }, "allow", 1199)).toEqual({ ok: false, why: "too-soon" });
        expect([lines(dummy.hooks), dummy.signedAsking.length]).toEqual([[], 1]);
        expect(await dummy.hooks.signedAnswer({ session: 1, ask }, "deny", 1199)).toEqual({ ok: true });
        expect(lines(dummy.hooks)).toEqual([["chat", false]]);
    });
    it("an answer to a question that is not up (over, never asked, another frame's) has no page to be answered on; what is no answer writes no line", async () => {
        const dummy = hooksDummy();
        const ask = dummy.signedAsk("chat")!;
        const [noPage, noLine] = [{ ok: false, why: "not-a-page" }, { ok: false, why: "not-a-line" }];
        expect([await dummy.hooks.signedAnswer({ session: 2, ask }, "allow", 5000), await dummy.hooks.signedAnswer({ session: 1, ask: ask + 7 }, "allow", 5000)]).toEqual([noPage, noPage]);
        expect([await dummy.hooks.signedAnswer({ session: 1, ask }, "yes" as "allow", 5000), await dummy.hooks.signedAnswer({ session: 1, ask }, "allow", Number.NaN), lines(dummy.hooks), dummy.signedAsking.length]).toEqual([noLine, noLine, [], 1]);
        dummy.signedOver(ask);
        expect([await dummy.hooks.signedAnswer({ session: 1, ask }, "allow", 5000), lines(dummy.hooks)]).toEqual([noPage, []]);
    });
    it("nobody answered in the supervisor's time: whoever listens is told it is over, once, and no line is written", () => {
        const dummy = hooksDummy();
        const heard = listening(dummy.hooks);
        const chat = dummy.signedAsk("chat")!;
        const forum = dummy.signedAsk("forum")!;
        dummy.signedOver(forum);
        dummy.signedOver(forum);
        expect([heard.events.slice(2), dummy.signedAsking.map((one) => one.ask), lines(dummy.hooks)]).toEqual([[{ kind: "dock-signed-over", session: 1, ask: forum }], [chat], []]);
    });
    it("an app that has leave is answered with no question; one whose line says no is asked about again only where the person pressed, and no sooner than a minute after that line", () => {
        vi.useFakeTimers();
        vi.setSystemTime(1_800_000_000_000);
        const dummy = hooksDummy();
        dummy.data.signed = [
            { app: "chat", allowed: true, at: Date.now() - 600_000 },
            { app: "forum", allowed: false, at: Date.now() },
        ];
        const heard = listening(dummy.hooks);
        expect([dummy.signedAsk("chat"), dummy.signedAsk("chat", true), dummy.signedAsk("forum"), dummy.signedAsk("forum", true)]).toEqual([undefined, undefined, undefined, undefined]);
        vi.setSystemTime(1_800_000_000_000 + 59_999);
        expect(dummy.signedAsk("forum", true)).toBeUndefined();
        vi.setSystemTime(1_800_000_000_000 + 60_000);
        // (The page read by itself: nobody is asked. The person pressed: they are.)
        expect(dummy.signedAsk("forum")).toBeUndefined();
        const again = dummy.signedAsk("forum", true);
        expect(heard.events).toEqual([{ kind: "dock-signed-ask", session: 1, ask: again, app: "forum" }]);
    });
    it("a switch: the line of an app that has one is written again, and whoever watches is handed the list; refused for an app with no line, for what is no line, and for leave given too soon", async () => {
        const dummy = hooksDummy();
        dummy.data.signed = [
            { app: "tokens", allowed: true, at: 3 },
            { app: "chat", allowed: true, at: 1 },
        ];
        const list = watching(dummy.hooks.signedList);
        expect(list.items[0].data?.map((line) => line.app)).toEqual(["chat", "tokens"]);
        expect(await dummy.hooks.signedSet("chat", false, 0)).toEqual({ ok: true });
        expect(list.items[1].data?.map((line) => [line.app, line.allowed])).toEqual([
            ["chat", false],
            ["tokens", true],
        ]);
        expect([await dummy.hooks.signedSet("chat", true, 1199), list.items.length]).toEqual([{ ok: false, why: "too-soon" }, 2]);
        expect([await dummy.hooks.signedSet("chat", true, 1200), list.items[2]?.data?.map((line) => [line.app, line.allowed])]).toEqual([
            { ok: true },
            [
                ["chat", true],
                ["tokens", true],
            ],
        ]);
        expect(list.items[2].data?.[0].at).toBeGreaterThan(3);
        expect([await dummy.hooks.signedSet("forum", true, 5000), await dummy.hooks.signedSet("Not An App", true, 5000), await dummy.hooks.signedSet("chat", "yes" as unknown as boolean, 5000), list.items.length, lines(dummy.hooks)]).toEqual([
            { ok: false, why: "not-asked" },
            { ok: false, why: "not-a-line" },
            { ok: false, why: "not-a-line" },
            3,
            [
                ["chat", true],
                ["tokens", true],
            ],
        ]);
        expect(dummy.done.map((one) => one.with)).toEqual([
            { app: "chat", allowed: false, shown_ms: 0 },
            { app: "chat", allowed: true, shown_ms: 1199 },
            { app: "chat", allowed: true, shown_ms: 1200 },
            { app: "forum", allowed: true, shown_ms: 5000 },
            { app: "Not An App", allowed: true, shown_ms: 5000 },
            { app: "chat", allowed: "yes", shown_ms: 5000 },
        ]);
    });
    it("a switch, BY THE TREE'S RULE FOR AN APP'S NAME: a name of 24 characters is an app's (one with no line), and its line is written once it has one; one of 25 is no line", async () => {
        const dummy = hooksDummy();
        const [long, longer] = ["a".repeat(24), "a".repeat(25)];
        const before = [await dummy.hooks.signedSet(long, false, 0), await dummy.hooks.signedSet(longer, false, 0)];
        dummy.data.signed = [{ app: long, allowed: true, at: 1 }];
        expect([...before, await dummy.hooks.signedSet(long, false, 0), lines(dummy.hooks)]).toEqual([{ ok: false, why: "not-asked" }, { ok: false, why: "not-a-line" }, { ok: true }, [[long, false]]]);
    });
    it("a switch turned while that app's question is up: the question is over with the line", async () => {
        const dummy = hooksDummy();
        dummy.data.signed = [{ app: "forum", allowed: false, at: 1 }];
        const heard = listening(dummy.hooks);
        const ask = dummy.signedAsk("forum", true)!;
        await dummy.hooks.signedSet("forum", true, 5000);
        expect([heard.events.slice(1), dummy.signedAsking]).toEqual([[{ kind: "dock-signed-over", session: 1, ask }], []]);
    });
    it("what the supervisor is put to refuse is refused in its word and changes nothing; from the start again nothing is refused and the questions that were up are over", async () => {
        const dummy = hooksDummy();
        dummy.data.signed = [{ app: "chat", allowed: true, at: 1 }];
        const list = watching(dummy.hooks.signedList);
        const heard = listening(dummy.hooks);
        const ask = dummy.signedAsk("forum")!;
        dummy.refuse("signedAnswer", "not-this-app");
        dummy.refuse("signedSet", "unavailable");
        expect([await dummy.hooks.signedAnswer({ session: 1, ask }, "allow", 5000), await dummy.hooks.signedSet("chat", false, 0)]).toEqual([
            { ok: false, why: "not-this-app" },
            { ok: false, why: "unavailable" },
        ]);
        expect([list.items.length, lines(dummy.hooks), dummy.signedAsking.length]).toEqual([1, [["chat", true]], 1]);
        dummy.reset();
        expect(heard.events.slice(1)).toEqual([{ kind: "dock-signed-over", session: 1, ask }]);
        expect([dummy.signedAsking, list.items[list.items.length - 1].data]).toEqual([[], []]);
        const next = dummy.signedAsk("forum")!;
        expect([await dummy.hooks.signedAnswer({ session: 1, ask: next }, "allow", 5000), await dummy.hooks.signedSet("forum", false, 0)]).toEqual([{ ok: true }, { ok: true }]);
    });
    it("put to refuse one of them no longer (no word given): that one is done again as asked, and the other is refused still", async () => {
        const dummy = hooksDummy();
        dummy.data.signed = [{ app: "chat", allowed: true, at: 1 }];
        const ask = dummy.signedAsk("forum")!;
        dummy.refuse("signedAnswer", "not-this-app");
        dummy.refuse("signedSet", "unavailable");
        dummy.refuse("signedSet");
        expect([await dummy.hooks.signedSet("chat", false, 0), await dummy.hooks.signedAnswer({ session: 1, ask }, "allow", 5000)]).toEqual([{ ok: true }, { ok: false, why: "not-this-app" }]);
    });
    it("a refusal set for the background switch is not this switch's, nor this one's that one's", async () => {
        const dummy = hooksDummy();
        dummy.data.signed = [{ app: "chat", allowed: true, at: 1 }];
        dummy.data.background = [{ app: "mail", on: true, reason: "Fetch new mail", at: 1 }];
        dummy.refuse("backgroundSet", "unavailable");
        expect(await dummy.hooks.signedSet("chat", false, 0)).toEqual({ ok: true });
        dummy.refuse("backgroundSet");
        dummy.refuse("signedSet", "not-signed-in");
        expect(await dummy.hooks.backgroundSet("mail", false)).toEqual({ ok: true });
    });
});

describe("a transaction applied as the account that this browser did not send, as the dummy tells it", () => {
    const ID = "ab".repeat(32);
    const heard = () => {
        const dummy = hooksDummy();
        const events: SignedElsewhere[] = [];
        const stop = dummy.hooks.signedElsewhere((event) => void events.push(event));
        return { dummy, events, stop };
    };
    it("whoever listens is told the account, the transaction's id, the block and when, as said, and the name of its row: the first 24 digits of the id, as the supervisor names one", () => {
        const { dummy, events } = heard();
        dummy.signedSeen(ID, { block: 379, at: 1234 });
        expect(events).toEqual([{ kind: "dock-signed-elsewhere", session: 1, account: "alice1", id: ID, block: 379, at: 1234, name: "ab".repeat(12) }]);
    });
    it("said with nothing more: the sample's own account, now", () => {
        const { dummy, events } = heard();
        const before = Date.now();
        dummy.hooks.began("carol3");
        dummy.signedSeen(ID);
        expect([events[0].account, events[0].block]).toEqual(["carol3", 1]);
        expect(events[0].at).toBeGreaterThanOrEqual(before);
    });
    it("one that names another account is told as it was said, and an id said twice is told twice: what is made of either is Home's", () => {
        const { dummy, events } = heard();
        dummy.signedSeen(ID, { account: "bob22" });
        dummy.signedSeen(ID);
        dummy.signedSeen(ID);
        expect(events.map((event) => [event.account, event.id])).toEqual([
            ["bob22", ID],
            ["alice1", ID],
            ["alice1", ID],
        ]);
    });
    it("TOLD AS HOME'S READER READS THE FRAME'S NOTICE: one applied as an account of twenty-four characters, the longest the chain takes, is told with the name whole; one the reader does not read (a name of twenty-five) is told to nobody", () => {
        const { dummy, events } = heard();
        dummy.signedSeen(ID, { account: "a".repeat(24) });
        dummy.signedSeen(ID, { account: "a".repeat(25) });
        dummy.hooks.began("b".repeat(24));
        dummy.signedSeen(ID);
        expect(events.map((event) => event.account)).toEqual(["a".repeat(24), "b".repeat(24)]);
    });
    it("whoever stopped listening is not told, and each listener has its own copy", () => {
        const { dummy, events, stop } = heard();
        const other: SignedElsewhere[] = [];
        dummy.hooks.signedElsewhere((event) => void other.push(event));
        dummy.signedSeen(ID, { block: 1 });
        events[0].block = 99;
        stop();
        dummy.signedSeen(ID, { block: 2 });
        expect(events.length).toBe(1);
        expect(other.map((event) => event.block)).toEqual([1, 2]);
    });
});

// WHAT THE PERSON WAS NOT TOLD OF, as the supervisor answers Home (Supervisor SIGNED-LOG.md, "For Home": `signed-missed`,
// `signed-told`), and what its frame's hello names.
describe("what the person was not told of, as the dummy keeps and lists it", () => {
    const ID = (n: number) => n.toString(16).padStart(64, "0");
    const ROW = (n: number, at = n) => ({ id: ID(n), block: 1, at, name: ID(n).slice(0, 24) });
    it("found while Home was closed: a row, and nobody who listens is told; asked what was missed, the supervisor lists the rows of who is signed in, the newest first, and no other account's", async () => {
        const dummy = hooksDummy();
        const events: SignedElsewhere[] = [];
        dummy.hooks.signedElsewhere((event) => void events.push(event));
        dummy.signedFound(ID(1), { at: 100 });
        dummy.signedFound(ID(3), { at: 300 });
        dummy.signedFound(ID(2), { at: 200 });
        dummy.signedFound(ID(9), { at: 900, account: "bob22" });
        expect([events, await dummy.hooks.signedMissed()]).toEqual([[], { ok: true, missed: [ROW(3, 300), ROW(2, 200), ROW(1, 100)], more: false }]);
    });
    it("one that Home was told of as it was applied has its row too, written once however often it is said", async () => {
        const dummy = hooksDummy();
        dummy.signedSeen(ID(1), { at: 100 });
        dummy.signedSeen(ID(1), { at: 100 });
        dummy.signedFound(ID(1), { at: 500 });
        expect(await dummy.hooks.signedMissed()).toEqual({ ok: true, missed: [ROW(1, 100)], more: false });
    });
    it("50 are listed at the most, the newest, and it says whether there are others", async () => {
        const dummy = hooksDummy();
        for (let n = 1; n <= 50; ++n) dummy.signedFound(ID(n), { at: n });
        const all = await dummy.hooks.signedMissed();
        dummy.signedFound(ID(51), { at: 51 });
        const most = await dummy.hooks.signedMissed();
        expect([all.ok && [all.missed.length, all.more], most.ok && [most.missed.length, most.more, most.missed[0].id, most.missed[49].id]]).toEqual([
            [50, false],
            [50, true, ID(51), ID(2)],
        ]);
    });
    it("said to have been shown, a row is listed no more; the others still are, and an id that has no row changes nothing", async () => {
        const dummy = hooksDummy();
        for (const n of [1, 2, 3]) dummy.signedFound(ID(n), { at: n });
        const word = await dummy.hooks.signedTold([ID(1), ID(3), ID(7)]);
        expect([word, await dummy.hooks.signedMissed()]).toEqual([{ ok: true }, { ok: true, missed: [ROW(2)], more: false }]);
    });
    it.each([
        ["65 ids, one more than a call takes", Array.from({ length: 65 }, (_, i) => ID(i + 1))],
        ["an id in capitals", ["AB".repeat(32)]],
        ["an id of 63 digits", [ID(1).slice(1)]],
    ])("%s: refused (`not-a-line`), and every row is still listed", async (_name, ids) => {
        const dummy = hooksDummy();
        dummy.signedFound(ID(1), { at: 1 });
        const word = await dummy.hooks.signedTold(ids);
        const still = await dummy.hooks.signedMissed();
        expect([word, still.ok && still.missed.length]).toEqual([{ ok: false, why: "not-a-line" }, 1]);
    });
    it("64 ids are one call", async () => {
        const dummy = hooksDummy();
        expect(await dummy.hooks.signedTold(Array.from({ length: 64 }, (_, i) => ID(i + 1)))).toEqual({ ok: true });
    });
    it("what Home asked and said is kept, in order; what the supervisor is put to refuse is refused in its word and changes nothing", async () => {
        const dummy = hooksDummy();
        dummy.signedFound(ID(1), { at: 1 });
        dummy.refuse("signedMissed", "unavailable");
        dummy.refuse("signedTold", "not-signed-in");
        const refused = [await dummy.hooks.signedMissed(), await dummy.hooks.signedTold([ID(1)])];
        dummy.refuse("signedMissed");
        dummy.refuse("signedTold");
        expect([refused, await dummy.hooks.signedMissed()]).toEqual([[{ ok: false, why: "unavailable" }, { ok: false, why: "not-signed-in" }], { ok: true, missed: [ROW(1)], more: false }]);
        expect(dummy.done.map((one) => [one.did, one.with])).toEqual([
            ["signedMissed", { account: "alice1" }],
            ["signedTold", { ids: [ID(1)] }],
            ["signedMissed", { account: "alice1" }],
        ]);
    });
    it("A SUPERVISOR WHOSE FRAME NAMES NO `signed`: its list has no app, whatever lines it holds, and whoever watches is handed that when it is said; a switch is `not-asked`; named again, the lines are listed", async () => {
        const dummy = hooksDummy();
        dummy.data.signed = [{ app: "activity", allowed: true, at: 2 }];
        dummy.said("signedList");
        const list = watching(dummy.hooks.signedList);
        dummy.names(["signed-elsewhere"]);
        const word = await dummy.hooks.signedSet("activity", false, 0);
        dummy.names(["signed", "signed-elsewhere"]);
        expect([list.items.map((item) => item.data?.map((line) => line.app)), word, dummy.data.signed[0].allowed]).toEqual([[["activity"], [], ["activity"]], { ok: false, why: "not-asked" }, true]);
    });
    it("ONE WHOSE FRAME NAMES NO `signed-elsewhere`: nothing was missed that it knows of, whatever rows it holds, and what was shown is `no-answer`; from the start again it names both and holds no row", async () => {
        const dummy = hooksDummy();
        dummy.signedFound(ID(1), { at: 1 });
        dummy.names(["signed"]);
        const without = [await dummy.hooks.signedMissed(), await dummy.hooks.signedTold([ID(1)])];
        dummy.names(["signed", "signed-elsewhere"]);
        const again = await dummy.hooks.signedMissed();
        dummy.names([]);
        dummy.reset();
        dummy.data.signed = [{ app: "activity", allowed: true, at: 2 }];
        expect([without, again, await dummy.hooks.signedMissed(), watching(dummy.hooks.signedList).items[0].data?.length]).toEqual([[{ ok: true, missed: [], more: false }, { ok: false, why: "no-answer" }], { ok: true, missed: [ROW(1)], more: false }, { ok: true, missed: [], more: false }, 1]);
    });
});
