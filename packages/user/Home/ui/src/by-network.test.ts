// WHAT THE DOCK KEEPS ON THIS DEVICE IS FILED BY NETWORK (by-network.ts). The page itself is not loaded in a test:
// what is held here is the door every such item goes through, with THE PAGE'S OWN READERS AND WRITERS on it (the
// desk's, the icons', the settings' copy under common-lib's real `openSettings`, the notes of what was dropped, the
// starting grid's, the installed app's last place, the role's stack, the passkey round's marks), as main.ts and
// pwa.ts hand them the door's two stores.
import { describe, expect, it } from "vitest";

import { openSettings } from "../../../CommonApi/common/packages/common-lib/src/settings";
import { ID_WAIT_MS, askNode, chainAsker, chainIdOf, deviceStores, filedName, startGate } from "./by-network";
import { HOME_SETTINGS, type HomeSettings, ICONS_KEY, STORE_KEY, cleanSettings, goneApps, opened, read, readIcons, settingsKeyOf } from "./desk";
import { START_KEY, startCopy } from "./grid";
import { KEY_MARK, keepMark, marksOf } from "./key-round";
import { LAST_KEY, resumeAt } from "./pwa-core";
import type { Timer } from "./reach";
import { ROLE_KEY, stackOnStart } from "./roles-core";
import { deskFor, settingsCopy } from "./settings-core";

/** Two chains: their ids as the door is told them. */
const A = "a1".repeat(32);
const B = "b2".repeat(32);

/** A store of a browser, and all it holds (by name, in order). */
const store = (holds: Record<string, string> = {}) => {
    const kept = new Map(Object.entries(holds));
    return {
        getItem: (name: string) => kept.get(name) ?? null,
        setItem: (name: string, text: string) => void kept.set(name, text),
        removeItem: (name: string) => void kept.delete(name),
        all: () => Object.fromEntries([...kept].sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))),
    };
};
/** A browser: what it keeps for the dock's origin on the device, and in one tab. */
const browser = (local: Record<string, string> = {}, tab: Record<string, string> = {}) => ({ local: store(local), tab: store(tab) });
type Browser = ReturnType<typeof browser>;
/** The door of one load of the dock's page in that browser. */
const loadOn = (on: Browser) => deviceStores({ local: () => on.local, tab: () => on.tab });
type Door = ReturnType<typeof loadOn>;
/** A load whose id is in. */
const loadedOn = (on: Browser, id: string | undefined) => {
    const door = loadOn(on);
    door.took(id);
    return door;
};

const ICON = "data:image/png;base64,iVBORw0KGgo=";
const roleOf = (app: string) => [{ account: "team1", name: `Team ${app}`, level: "approve" }];
const settingsOf = (door: Door, who: string) => openSettings<HomeSettings>({ account: who, app: "home", name: "preferences", defaults: HOME_SETTINGS, clean: cleanSettings, cache: settingsCopy(door.local, who, []) });

/** EVERYTHING THE DOCK KEEPS BY NETWORK, kept for `who` as the page keeps each. `app`: the app all of it is about, so that two keepings differ in every item. */
const keepAll = (door: Door, who: string, app = "shop"): { marked: boolean } => {
    const desks = read(door.local.getItem(STORE_KEY));
    opened(deskFor(desks, who, []), app, "/cart");
    door.local.setItem(STORE_KEY, JSON.stringify(desks));
    door.local.setItem(ICONS_KEY, JSON.stringify({ [app]: ICON }));
    settingsOf(door, who).set({ apps: [app], media: { [app]: true } });
    const dropped = goneApps({ account: () => who, store: () => door.local });
    dropped.read();
    dropped.drop({ allowed: [app], blocks: [app] });
    startCopy(door.local).write([app, "forum"]);
    door.local.setItem(LAST_KEY, `/@${app}/cart`);
    door.tab.setItem(ROLE_KEY(who), JSON.stringify(roleOf(app)));
    return { marked: keepMark(door.tab, who) };
};
/** EVERYTHING THE DOCK READS BY NETWORK, read for `who` as the page reads each. */
const readAll = (door: Door, who: string) => {
    const dropped = goneApps({ account: () => who, store: () => door.local });
    dropped.read();
    return {
        desk: deskFor(read(door.local.getItem(STORE_KEY)), who, []),
        icons: readIcons(door.local.getItem(ICONS_KEY)),
        settings: settingsOf(door, who).get(),
        // (Which apps the settings still name for a block and for what was allowed: none, where both were dropped here.)
        named: dropped.named({ media: { shop: true }, asks: { shop: false } }),
        start: startCopy(door.local).read(),
        // (Where the installed app would start, launched at its start address.)
        resume: resumeAt({ standalone: true, first: true, path: "/", search: "", hash: "", last: door.local.getItem(LAST_KEY) }),
        role: stackOnStart(who, (account) => door.tab.getItem(ROLE_KEY(account))),
        marks: marksOf(door.tab),
    };
};
/** What `readAll` gives after `keepAll`. */
const KEPT = {
    desk: { open: ["shop"], routes: { shop: "/cart" } },
    icons: { shop: ICON },
    settings: { appearance: "auto", apps: ["shop"], media: { shop: true } },
    named: { blocked: [], allowed: [] },
    start: ["shop", "forum"],
    resume: "/@shop/cart",
    role: roleOf("shop"),
    marks: ["alice"],
};
/** What it gives where nothing is kept. */
const NOTHING = {
    desk: { open: [], routes: {} },
    icons: {},
    settings: { appearance: "auto" },
    named: { blocked: ["shop"], allowed: ["shop"] },
    start: undefined,
    resume: undefined,
    role: [],
    marks: [],
};

/**
 * WHAT A BROWSER OF BEFORE HOLDS: each item under its name with no id, as the dock's page wrote them until this rule
 * (the texts are what `keepAll` writes). On the device, and in the tab.
 */
const before = () => {
    const was = browser();
    const plain = { getItem: was.local.getItem, setItem: was.local.setItem, removeItem: was.local.removeItem };
    const plainTab = { getItem: was.tab.getItem, setItem: was.tab.setItem, removeItem: was.tab.removeItem };
    // (A door that files nothing: the names as they were.)
    keepAll({ took: () => undefined, network: undefined, local: plain, tab: plainTab }, "alice");
    return { local: was.local.all(), tab: was.tab.all() };
};
const NAMES = [STORE_KEY, ICONS_KEY, settingsKeyOf("alice"), "home.allowed.gone.v1.alice", "home.asks.gone.v1.alice", START_KEY, LAST_KEY];
const TAB_NAMES = [ROLE_KEY("alice"), KEY_MARK];

describe("the chain's id as it is kept in a name (chainIdOf)", () => {
    it("32 bytes as 64 hex letters, said in capitals (as the node says them) or small: the small form", () => {
        expect([chainIdOf(A.toUpperCase()), chainIdOf(A), chainIdOf("0123456789abcdefABCDEF".padEnd(64, "0"))]).toEqual([A, A, "0123456789abcdefabcdef".padEnd(64, "0")]);
    });

    it("anything else is no id: fewer or more letters, a letter that is no hex digit, what is not a text", () => {
        const not = [A.slice(1), `${A}0`, `${A.slice(0, 63)}g`, ` ${A.slice(1)}`, "", "abc", 12, null, undefined, {}, Array.from({ length: 32 }, () => 1), [A]];
        expect(not.map(chainIdOf)).toEqual(not.map(() => undefined));
    });
});

describe("the name an item is kept under on a network (filedName)", () => {
    it("the item's own name, then the chain's WHOLE id: two chains whose ids differ only in their last letter have two names", () => {
        const near = `${A.slice(0, 63)}f`;
        expect([filedName(A, STORE_KEY), filedName(near, STORE_KEY)]).toEqual([`home.desk.v1@${A}`, `home.desk.v1@${near}`]);
    });
});

describe("a. what was kept for an account on one chain is not read on another", () => {
    it("the desk, the icons, the settings' copy, the notes of what was dropped, the starting grid, the installed app's last place, the role and the passkey round's marks, kept for alice on chain A: on chain B alice has none of them", () => {
        const one = browser();
        keepAll(loadedOn(one, A), "alice");
        expect(readAll(loadedOn(one, B), "alice")).toEqual(NOTHING);
    });
});

describe("b. on chain B the account has no settings file yet, and this device holds its copy of chain A", () => {
    it("NOTHING IS WRITTEN INTO THE ACCOUNT AND NOTHING OF THAT COPY IS SHOWN: the copy as a browser of before holds it, and as it is filed under chain A", async () => {
        // (A copy that was made equal to chain A's file: it holds values and no change of its own. Such a copy is what the
        // settings' first load writes into an account that has no file: common-lib settings.ts `load`.)
        const copy = JSON.stringify({ v: 1, at: 5, values: { apps: ["shop"], media: { shop: true }, asks: { notes: false } }, seen: "0f" });
        const one = browser({ [settingsKeyOf("alice")]: copy, [filedName(A, settingsKeyOf("alice"))]: copy });
        // (On chain A itself the copy is the account's, and is shown.)
        const onA = settingsOf(loadedOn(one, A), "alice").get().apps;
        const door = loadedOn(one, B);
        const calls = { sealed: 0, written: 0, told: 0 };
        const settings = openSettings<HomeSettings>({
            account: "alice",
            app: "home",
            name: "preferences",
            defaults: HOME_SETTINGS,
            clean: cleanSettings,
            cache: settingsCopy(door.local, "alice", []),
            // (The vault's two calls and the account's file: the file is not there yet.)
            seal: { seal: async (plain) => (calls.sealed++, plain), open: async (sealed) => sealed },
            store: { read: async () => null, write: async () => void calls.written++ },
        });
        settings.subscribe(() => void calls.told++);
        const first = settings.get();
        const loaded = await settings.load();
        expect([onA, first, loaded, calls, settings.get(), settings.unwritten]).toEqual([["shop"], HOME_SETTINGS, true, { sealed: 0, written: 0, told: 0 }, HOME_SETTINGS, false]);
    });
});

describe("c. on the same chain everything is read and written as before", () => {
    it("what one load kept, the next load of the same chain reads", () => {
        const one = browser();
        const kept = keepAll(loadedOn(one, A), "alice");
        expect([kept, readAll(loadedOn(one, A), "alice")]).toEqual([{ marked: true }, KEPT]);
    });

    it("EVERY ITEM IS UNDER ITS OWN NAME WITH THE CHAIN'S ID, and under no other name", () => {
        const one = browser();
        keepAll(loadedOn(one, A), "alice");
        const filed = (names: string[]) => names.map((name) => filedName(A, name)).sort();
        expect([Object.keys(one.local.all()), Object.keys(one.tab.all())]).toEqual([filed(NAMES), filed(TAB_NAMES)]);
    });

    it("what was removed through the door is gone on that chain, and stays on the other", () => {
        const one = browser();
        keepAll(loadedOn(one, A), "alice");
        keepAll(loadedOn(one, B), "alice");
        const door = loadedOn(one, A);
        door.local.removeItem(LAST_KEY);
        door.tab.removeItem(ROLE_KEY("alice"));
        const [onA, onB] = [readAll(loadedOn(one, A), "alice"), readAll(loadedOn(one, B), "alice")];
        expect([onA.resume, onA.role, onB.resume, onB.role]).toEqual([undefined, [], KEPT.resume, KEPT.role]);
    });
});

describe("d. the id is not known in this load: nothing by network is read, and nothing is written", () => {
    const cases: [string, (on: Browser) => Door][] = [
        ["it is not in yet", (on) => loadOn(on)],
        ["it was not had", (on) => loadedOn(on, undefined)],
    ];
    for (const [when, load] of cases)
        it(`${when}: a device that holds chain A's items and the items of before gives none of them, and is byte for byte what it was after everything was kept`, () => {
            const was = before();
            const one = browser(was.local, was.tab);
            keepAll(loadedOn(one, A), "alice");
            const held = [one.local.all(), one.tab.all()];
            const door = load(one);
            const first = readAll(door, "alice");
            // (Kept about another app than what the device holds, so that a write under any name would show. And nobody is
            // taken to the passkey by itself: the tab kept no mark. key-round.ts `keepMark`.)
            const kept = keepAll(door, "alice", "notes");
            // (And what a sign-out removes is not removed under any name.)
            door.local.removeItem(LAST_KEY);
            door.tab.removeItem(ROLE_KEY("alice"));
            expect([door.network, first, kept, readAll(door, "alice"), one.local.all(), one.tab.all()]).toEqual([undefined, NOTHING, { marked: false }, NOTHING, ...held]);
        });

    it("the same where the node's answer is what decides it: the request failed, or what came is not a 32-byte id", async () => {
        const answers: (() => Promise<unknown>)[] = [() => Promise.reject(new Error("no network")), async () => undefined, async () => A.slice(2), async () => 7];
        const seen = [];
        for (const answer of answers) {
            const one = browser(before().local);
            keepAll(loadedOn(one, A), "alice");
            const asker = chainAsker(answer);
            const who = await asker.beside(Promise.resolve("alice"));
            const door = loadOn(one);
            door.took(asker.id);
            seen.push([who, door.network, readAll(door, who)]);
        }
        expect(seen).toEqual(answers.map(() => ["alice", undefined, NOTHING]));
    });
});

describe("e. the items of before are not read, and are still on the device after a load", () => {
    it("a whole load on a chain (everything read, everything kept, two things removed): each item under a name with no id is there, byte for byte, and nothing of it was read", () => {
        const was = before();
        const one = browser(was.local, was.tab);
        const door = loadedOn(one, B);
        const first = readAll(door, "alice");
        // (Kept about another app than the items of before are about: a write under a plain name would change one.)
        keepAll(door, "alice", "notes");
        door.local.removeItem(LAST_KEY);
        door.tab.removeItem(ROLE_KEY("alice"));
        // (Everything the browser holds under a name that carries no id.)
        const plain = (all: Record<string, string>) => Object.fromEntries(Object.entries(all).filter(([name]) => !name.includes("@")));
        // (What `before` made is every item, each under its plain name: without that, "still there" would say nothing.)
        expect([Object.keys(was.local), Object.keys(was.tab), first, plain(one.local.all()), plain(one.tab.all())]).toEqual([[...NAMES].sort(), [...TAB_NAMES].sort(), NOTHING, was.local, was.tab]);
    });
});

describe("the id is said once for a load", () => {
    it("what is said afterwards changes nothing: what was read under one id is not written under another", () => {
        const one = browser();
        const door = loadedOn(one, A);
        door.took(B);
        door.took(undefined);
        door.local.setItem(STORE_KEY, "kept");
        expect([door.network, one.local.all()]).toEqual([A, { [filedName(A, STORE_KEY)]: "kept" }]);
    });
});

const tick = () => new Promise<void>((done) => setTimeout(done, 0));
/** A clock that runs nothing by itself: what was set, and `run` to let the first of them fire. */
const clockOf = () => {
    const set: { fn: () => void; ms: number; cleared: boolean }[] = [];
    const timer: Timer = { set: (fn, ms) => set[set.push({ fn, ms, cleared: false }) - 1], clear: (handle) => void ((handle as (typeof set)[number]).cleared = true) };
    return { timer, set };
};

describe("where the id comes from: the node, asked at the dock's own host", () => {
    it("the request is for `/common/chainid`, PAST THE BROWSER'S CACHE, and can be given up; what an OK answer says is given on, and an answer that is not OK says nothing", async () => {
        const asked: unknown[] = [];
        const stop = new AbortController();
        const answering = (ok: boolean) => (async (input: unknown, init?: RequestInit) => (asked.push([input, init?.cache, init?.signal === stop.signal]), { ok, json: async () => "said" })) as unknown as typeof fetch;
        expect([await askNode(answering(true))(stop.signal), await askNode(answering(false))(stop.signal), asked]).toEqual(["said", undefined, [["/common/chainid", "no-store", true], ["/common/chainid", "no-store", true]]]);
    });

    it("WHO IS SIGNED IN IS GIVEN ON ONLY WHEN THIS ASKING'S ID IS IN TOO", async () => {
        let say: (said: unknown) => void = () => undefined;
        const asker = chainAsker(() => new Promise((done) => (say = done)), clockOf().timer);
        const got: unknown[] = [];
        void asker.beside(Promise.resolve("alice")).then((who) => got.push(who, asker.id));
        await tick();
        const early = [...got];
        say(A.toUpperCase());
        await tick();
        expect([early, got]).toEqual([[], ["alice", A]]);
    });

    it("NOTHING COMES: after the wait the asking is not had, the request is given up, and who is signed in is given on", async () => {
        const clock = clockOf();
        let signal: AbortSignal | undefined;
        const asker = chainAsker((given) => ((signal = given), new Promise(() => undefined)), clock.timer);
        const got: unknown[] = [];
        void asker.beside(Promise.resolve("alice")).then((who) => got.push(who, asker.id));
        await tick();
        const early = [[...got], signal?.aborted, clock.set.map((one) => one.ms)];
        clock.set[0].fn();
        await tick();
        expect([early, got, signal?.aborted]).toEqual([[[], false, [ID_WAIT_MS]], ["alice", undefined], true]);
    });

    it("an answer in time ends the wait: nothing is given up later", async () => {
        const clock = clockOf();
        let signal: AbortSignal | undefined;
        const asker = chainAsker(async (given) => ((signal = given), A), clock.timer);
        await asker.beside(Promise.resolve("alice"));
        expect([clock.set.map((one) => one.cleared), signal?.aborted, asker.id]).toEqual([[true], false, A]);
    });

    it("NOT HAD BESIDE ONE ASKING, IT IS ASKED AGAIN BESIDE THE NEXT; once had it is the load's, and is not asked again", async () => {
        const answers: unknown[] = [undefined, "not an id", A, B];
        let asks = 0;
        const asker = chainAsker(async () => answers[asks++], clockOf().timer);
        const had = [];
        for (let i = 0; i < 5; i++) {
            await asker.beside(Promise.resolve(null));
            had.push(asker.id);
        }
        expect([had, asks]).toEqual([[undefined, undefined, A, A, A], 3]);
    });

    it("two askings that are under way together wait for ONE request of the node; an asking after it ended without an id asks anew", async () => {
        const says: ((said: unknown) => void)[] = [];
        const asker = chainAsker(() => new Promise((done) => says.push(done)), clockOf().timer);
        const got: unknown[] = [];
        void asker.beside(Promise.resolve("alice")).then((who) => got.push(who));
        void asker.beside(Promise.resolve(null)).then((who) => got.push(who));
        await tick();
        const together = [says.length, [...got]];
        says[0]("not an id");
        await tick();
        const missed = [[...got], asker.id];
        void asker.beside(Promise.resolve("bob")).then((who) => got.push(who));
        await tick();
        says[1]?.(A);
        await tick();
        expect([together, missed, says.length, got, asker.id]).toEqual([[1, []], [["alice", null], undefined], 2, ["alice", null, "bob"], A]);
    });
});

/** A gate over an asker whose request is answered by `say`; `did`: what the dock was told, in order. */
const gateOf = () => {
    let say: (said: unknown) => void = () => undefined;
    const asker = chainAsker(() => new Promise((done) => (say = done)), clockOf().timer);
    const did: unknown[] = [];
    const gate = startGate(asker, { filed: (id) => did.push(["filed", id]), start: (who) => did.push(["start", who]) });
    return { asker, gate, did, say: (said: unknown) => say(said) };
};

describe("the dock starts as nobody and as no account before the id's outcome is in", () => {
    it("THE NODE SAYS WHO IS SIGNED IN FIRST: nobody is started; when the id is in, what was kept is read under it, THEN the dock starts as that account", async () => {
        const { gate, did, say } = gateOf();
        gate.said("alice");
        await tick();
        const early = [...did];
        say(A);
        await tick();
        expect([early, did]).toEqual([[], [["filed", A], ["start", "alice"]]]);
    });
    it("the node says so more than once meanwhile: started ONCE, as whom it said LAST (null: nobody)", async () => {
        const { gate, did, say } = gateOf();
        gate.said("alice");
        gate.said("bob");
        gate.said(null);
        await tick();
        say(A);
        await tick();
        expect(did).toEqual([["filed", A], ["start", null]]);
    });
    it("THE ID IS NOT HAD: the dock is told so once, and starts all the same", async () => {
        const { gate, did, say } = gateOf();
        gate.said("alice");
        await tick();
        say("not an id");
        await tick();
        expect(did).toEqual([["filed", undefined], ["start", "alice"]]);
    });
    it("after the outcome each word of the node starts at once, and nothing is read as kept a second time", async () => {
        const { gate, did, say } = gateOf();
        gate.said("alice");
        await tick();
        say(A);
        await tick();
        gate.said("bob");
        const atOnce = [...did];
        gate.answered("alice");
        await tick();
        expect([atOnce, did]).toEqual([[["filed", A], ["start", "alice"], ["start", "bob"]], [["filed", A], ["start", "alice"], ["start", "bob"]]]);
    });
    it("the asking that waited for the id is answered: a word held meanwhile is the newer one and is started as", async () => {
        const { asker, gate, did, say } = gateOf();
        void asker.beside(Promise.resolve("alice")).then((who) => gate.answered(who));
        await tick();
        gate.said("bob");
        say(A);
        await tick();
        expect(did).toEqual([["filed", A], ["start", "bob"]]);
    });
    it("the asking is answered and the node's word was heard nowhere else: started as its answer", async () => {
        const { asker, gate, did, say } = gateOf();
        void asker.beside(Promise.resolve(null)).then((who) => gate.answered(who));
        await tick();
        const early = [...did];
        say(A);
        await tick();
        expect([early, did]).toEqual([[], [["filed", A], ["start", null]]]);
    });
});
