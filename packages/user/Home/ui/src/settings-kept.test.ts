// How the dock keeps an account's settings (settings-kept.ts): the record as the page goes by it, a change of the
// page's as a change of the record, the device's copy as a text, and the settings opened over a store, a vault and
// a device that are played here. The records are the vectors' (the file the Rust side's test writes beside its
// crate), and every byte is psio's.
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

import * as psio from "../../../../../external/psio/js/src/index";

import { accountName, accountNumber } from "../../../CommonApi/common/packages/common-lib/src/account-number";
import type { SettingsCopy, SettingsCopyStore, SettingsFileRead, SettingsWriteAnswer } from "../../../CommonApi/common/packages/common-lib/src/settings-open";
import type { HomeSettings } from "./desk";
import { cannotChange, changeOf, copyIn, notChanged, offWords, openHomeSettings, viewOf } from "./settings-kept";
import { type AccountNumber, HomeRecord, homeSettings, noHomeSettings } from "./settings-record";

const { fromHex, toHex } = psio;

const VECTORS = readFileSync(join(dirname(fileURLToPath(import.meta.url)), "../../client-plugin/api/settings-vectors.txt"), "utf8")
    .split("\n")
    .filter((line) => line !== "")
    .map((line) => ({ name: line.slice(0, line.indexOf(" ")), hex: line.slice(line.lastIndexOf(" ") + 1) }));
const plainOf = (name: string) => {
    const found = VECTORS.find((vector) => vector.name === name);
    if (!found) throw new Error(`the vectors file has no line ${name}`);
    return fromHex(found.hex);
};
/** The record of a line of the vectors that is this build's own. */
const recordOf = (name: string): HomeRecord => {
    const got = homeSettings.get(plainOf(name));
    if (!got.ok || got.value.later) throw new Error(`${name} is no record of this build's`);
    return got.value.shown;
};
const hexOf = (plain: Uint8Array) => toHex(plain).toUpperCase();
const packed = (value: HomeRecord) => {
    const set = homeSettings.set(value);
    return set.ok ? hexOf(set.value) : set.refused.kind;
};
const app = (name: string): AccountNumber => ({ value: accountNumber(name) });
/** A map of the record's as plain values: each app by its account's text. */
const byText = <V>(map: ReadonlyMap<AccountNumber, V> | null | undefined) => map && Object.fromEntries([...map].map(([account, value]) => [accountName(account.value), value]));
/** The account of the vectors that has no spelling, and so is no app by the dock's word: the page shows nothing for it. */
const UNSEEN = "#mi6grdblmssia";

describe("the record as the page goes by it", () => {
    it("a look is its word, an app its name, the home screen the launcher's own layout; what is no app by the dock's word is not shown", () => {
        expect(viewOf(recordOf("fullest"))).toEqual({
            appearance: "light",
            reach: { tokens: false, bob: true },
            media: { chat: true },
            asks: { forum: false },
            hostsRefused: { chat: ["example.com", "cdn.example.org"] },
            launcher: { pages: [["tokens", { id: "f:2", name: "Café", apps: ["chat"] }], ["bob"]] },
        });
    });

    it("a member that is not set is absent, the look among them; each of the three looks has its word", () => {
        const looks = ["appearance-dark", "appearance-auto", "appearance-light"].map((name) => viewOf(recordOf(name)));
        expect([viewOf(recordOf("none")), ...looks]).toStrictEqual([{}, { appearance: "dark" }, { appearance: "auto" }, { appearance: "light" }]);
    });

    it("a home screen with nothing on it is the launcher's blank one; a map that is set and holds nothing is there, empty", () => {
        expect([viewOf(recordOf("launcher-blank")), viewOf({ ...noHomeSettings(), asks: new Map() })]).toStrictEqual([{ launcher: { pages: [[]] } }, { asks: {} }]);
    });
});

describe("a change of the page's as a change of the record", () => {
    const fullest = recordOf("fullest");

    it("names the members the page named and no other", () => {
        const changes: Partial<HomeSettings>[] = [{}, { appearance: "dark" }, { media: {} }, { hostsRefused: { chat: [] }, asks: { chat: false } }, { launcher: { pages: [[]] } }];
        expect(changes.map((values) => Object.keys(changeOf(fullest, values)))).toEqual([[], ["appearance"], ["media"], ["asks", "hosts_refused"], ["launcher"]]);
    });

    it("a look is its number; a look taken back is none", () => {
        const looks: Partial<HomeSettings>[] = [{ appearance: "dark" }, { appearance: "auto" }, { appearance: "light" }, { appearance: undefined }];
        expect(looks.map((values) => changeOf(fullest, values).appearance)).toEqual([0, 1, 2, null]);
    });

    it("in a map the page's entries stand in place of the ones it shows, and an entry it does not show stays", () => {
        const change = changeOf(fullest, { reach: { chat: true, tokens: true }, media: { forum: false }, asks: {}, hostsRefused: { tokens: ["a.b"] } });
        expect([byText(change.reach), byText(change.media), byText(change.asks), byText(change.hosts_refused)]).toEqual([
            { [UNSEEN]: true, chat: true, tokens: true },
            { forum: false },
            {},
            { tokens: ["a.b"] },
        ]);
    });

    it("what stays is the map's own: each of the four keeps the entry of its own that the page does not show", () => {
        // (Four accounts that are no app by the dock's word, one in each map.)
        const unseen = (name: string) => app(name);
        const kept: HomeRecord = {
            ...noHomeSettings(),
            reach: new Map([[unseen("9a"), true]]),
            media: new Map([[unseen("9b"), true]]),
            asks: new Map([[unseen("9c"), false]]),
            hosts_refused: new Map([[unseen("9d"), ["a.b"]]]),
        };
        const change = changeOf(kept, { reach: { chat: true }, media: { chat: true }, asks: { chat: false }, hostsRefused: { chat: ["c.d"] } });
        expect([byText(change.reach), byText(change.media), byText(change.asks), byText(change.hosts_refused)]).toEqual([
            { "9a": true, chat: true },
            { "9b": true, chat: true },
            { "9c": false, chat: false },
            { "9d": ["a.b"], chat: ["c.d"] },
        ]);
    });

    it("a map taken back is none, or only what the page does not show of it", () => {
        const change = changeOf(fullest, { reach: undefined, media: undefined });
        expect([byText(change.reach), change.media]).toEqual([{ [UNSEEN]: true }, null]);
    });

    it("a name that is no app's by the dock's word is not written: no account's text, and an account's that begins with a digit", () => {
        const change = changeOf(recordOf("none"), { reach: { "Not An App": true, "9lives": true, chat: true }, launcher: { pages: [["Not An App", "9lives", "chat", { id: "f:1", name: "Two", apps: ["9lives", "forum"] }]] } });
        expect([byText(change.reach), change.launcher]).toEqual([{ chat: true }, { pages: [[{ type: "App", value: app("chat") }, { type: "Folder", value: { id: 1, name: "Two", apps: [app("forum")] } }]] }]);
    });

    it("and such an account in the record is not shown, in a map or on the home screen", () => {
        const kept = { ...noHomeSettings(), asks: new Map([[app("9lives"), false], [app("chat"), false]]), launcher: { pages: [[{ type: "App" as const, value: app("9lives") }, { type: "App" as const, value: app("chat") }]] } };
        expect(viewOf(kept)).toEqual({ asks: { chat: false }, launcher: { pages: [["chat"]] } });
    });

    it("the home screen is written as the person arranged it: apps by their accounts, a folder with its number, its name and its apps", () => {
        // (A folder whose id is not the launcher's own for one has no number to be written with, and is left out.)
        const layout = { pages: [["tokens", { id: "f:7", name: "Talk", apps: ["chat", "forum"] }], ["bob", { id: "g:1", name: "Odd", apps: ["mail"] }]] };
        expect(changeOf(recordOf("none"), { launcher: layout }).launcher).toEqual({
            pages: [[{ type: "App", value: app("tokens") }, { type: "Folder", value: { id: 7, name: "Talk", apps: [app("chat"), app("forum")] } }], [{ type: "App", value: app("bob") }]],
        });
        expect(changeOf(fullest, { launcher: undefined }).launcher).toBeNull();
    });

    it("the page's own view written back changes no byte of what it shows whole, and leaves what it does not show", () => {
        const back = (name: string) => {
            const kept = recordOf(name);
            return packed({ ...kept, ...changeOf(kept, viewOf(kept)) });
        };
        // (Every line but the fullest, whose folder names the account the page does not show: the home screen is the
        // person's arrangement as a whole, so that account leaves it with the next arrangement.)
        const whole = VECTORS.map(({ name }) => name).filter((name) => !name.startsWith("later") && name !== "fullest");
        expect(whole.map(back)).toEqual(whole.map((name) => hexOf(plainOf(name))));
        const kept = recordOf("fullest");
        const { launcher: _arranged, ...maps } = changeOf(kept, viewOf(kept));
        expect(packed({ ...kept, ...maps })).toBe(hexOf(plainOf("fullest")));
    });
});

// THE VAULT, THE STORE AND THE DEVICE, played. Sealed bytes are the plain ones after one byte; a file's id is 36
// bytes that say which write of this world made it.
const sealed = (plain: Uint8Array) => Uint8Array.of(0xa5, ...plain);
const world = () => {
    const w = {
        file: null as SettingsFileRead | null,
        made: 0,
        /** What another writer does between this page's read and its next write, one for each write. */
        meanwhile: [] as (() => void)[],
        /** Another writer's write: whatever is there is replaced. */
        put: (plain: Uint8Array) => void (w.file = { id: new Uint8Array(36).fill(++w.made), bytes: sealed(plain) }),
        /** The record the file holds. */
        kept: (): HomeRecord => {
            const got = w.file && homeSettings.get(w.file.bytes.slice(1));
            if (!got || !got.ok) throw new Error("the file holds no record");
            return got.value.shown;
        },
        seal: { seal: async (plain: Uint8Array) => sealed(plain), open: async (bytes: Uint8Array) => bytes.slice(1) },
        store: {
            read: async () => w.file && { id: w.file.id.slice(), bytes: w.file.bytes.slice() },
            writeIf: async (bytes: Uint8Array, was: Uint8Array | null): Promise<SettingsWriteAnswer> => {
                w.meanwhile.shift()?.();
                const now = w.file?.id ?? null;
                if (!(was === null ? now === null : now !== null && hexOf(was) === hexOf(now))) return { changed: now };
                w.file = { id: new Uint8Array(36).fill(++w.made), bytes };
                return { written: w.file.id };
            },
        },
    };
    return w;
};
/** A device: its copy, and the one timer of a burst of changes, run by hand. */
const device = () => {
    let kept: SettingsCopy | null = null;
    const timers: (() => void)[] = [];
    const copy: SettingsCopyStore = { read: () => kept, write: (now) => void (kept = now) };
    return {
        copy,
        /** What the device keeps now. */
        kept: () => kept,
        later: (fn: () => void) => timers.push(fn),
        cancel: (timer: unknown) => void (timers[(timer as number) - 1] = () => undefined),
    };
};
const opened = (w: ReturnType<typeof world>, d: ReturnType<typeof device>) => openHomeSettings({ copy: d.copy, seal: w.seal, store: w.store, later: d.later, cancel: d.cancel });
const record = (members: Partial<HomeRecord>): Uint8Array => {
    const set = homeSettings.set({ ...noHomeSettings(), ...members });
    if (!set.ok) throw new Error("no record");
    return set.value;
};

describe("the settings, opened", () => {
    it("shows the file's record as the page goes by it, and writes a change of the page's with what the page does not show still in it", async () => {
        const [w, d] = [world(), device()];
        w.put(plainOf("fullest"));
        const kept = opened(w, d);
        expect([kept.get(), await kept.load(), kept.get().reach]).toEqual([{}, true, { tokens: false, bob: true }]);
        const set = kept.set({ reach: { tokens: false, bob: true, chat: true } });
        expect([set.ok && set.value.reach, kept.unwritten]).toEqual([{ tokens: false, bob: true, chat: true }, true]);
        await kept.flush();
        expect([byText(w.kept().reach), kept.unwritten, packed({ ...w.kept(), reach: recordOf("fullest").reach })]).toEqual([{ [UNSEEN]: true, bob: true, chat: true, tokens: false }, false, hexOf(plainOf("fullest"))]);
    });

    it("the page's view of a record is made once: asked for again, it is the same one until the record is another", async () => {
        const [w, d] = [world(), device()];
        w.put(plainOf("media"));
        const kept = opened(w, d);
        await kept.load();
        const before = kept.get();
        expect(kept.get()).toBe(before);
        kept.set({ appearance: "dark" });
        expect([kept.get() === before, kept.get()]).toEqual([false, { appearance: "dark", media: { chat: true } }]);
    });

    it("two writers who each change another app's entry of the same map both keep theirs", async () => {
        const [w, d] = [world(), device()];
        w.put(record({ reach: new Map([[app("tokens"), false]]) }));
        const kept = opened(w, d);
        await kept.load();
        // (Between this page's read and its write, another device lets Chat reach the person.)
        w.meanwhile.push(() => w.put(record({ reach: new Map([[app("tokens"), false], [app("chat"), true]]) })));
        kept.set({ reach: { ...kept.get().reach, forum: true } });
        await kept.flush();
        expect([byText(w.kept().reach), kept.get().reach, kept.notice]).toEqual([{ chat: true, forum: true, tokens: false }, { chat: true, forum: true, tokens: false }, undefined]);
    });

    it("so it is for each map of the record: who may use the camera, who is blocked from asking, the hosts refused", async () => {
        const [w, d] = [world(), device()];
        const kept = opened(w, d);
        await kept.load();
        w.meanwhile.push(() => w.put(record({ media: new Map([[app("chat"), true]]), asks: new Map([[app("chat"), false]]), hosts_refused: new Map([[app("chat"), ["a.b"]]]) })));
        kept.set({ media: { forum: true }, asks: { forum: false }, hostsRefused: { forum: ["c.d"] } });
        await kept.flush();
        expect([byText(w.kept().media), byText(w.kept().asks), byText(w.kept().hosts_refused)]).toEqual([{ chat: true, forum: true }, { chat: false, forum: false }, { chat: ["a.b"], forum: ["c.d"] }]);
    });

    it("a listener is told in the page's own terms whenever the record may be another, and a watcher when what waits was written", async () => {
        const [w, d] = [world(), device()];
        const kept = opened(w, d);
        await kept.load();
        const told: HomeSettings[] = [];
        const watched: boolean[] = [];
        kept.subscribe((now) => told.push(now));
        kept.watch(() => watched.push(kept.unwritten));
        kept.set({ appearance: "light" });
        await kept.flush();
        expect([told, watched, kept.remote, openHomeSettings({ copy: d.copy }).remote]).toEqual([[{ appearance: "light" }], [true, false], true, false]);
    });

    it("a later build's record is shown and not changed; what is no record is not shown and not changed; each in a sentence", async () => {
        const [later, none] = [world(), world()];
        later.put(plainOf("later"));
        // (What the dock kept before the record: a text.)
        const BEFORE = new TextEncoder().encode('{"v":1,"at":1766000000000,"values":{"appearance":"dark"}}');
        none.put(BEFORE);
        const [shown, hidden] = [opened(later, device()), opened(none, device())];
        await Promise.all([shown.load(), hidden.load()]);
        expect([shown.get().appearance, shown.set({ appearance: "dark" }), shown.get().appearance, hexOf(later.file!.bytes.slice(1))]).toEqual(["light", { ok: false, refused: { kind: "later" } }, "light", hexOf(plainOf("later"))]);
        expect([hidden.get(), hidden.set({ appearance: "dark" }).ok, hidden.get(), hexOf(none.file!.bytes.slice(1))]).toEqual([{}, false, {}, hexOf(BEFORE)]);
        expect([cannotChange({ kind: "own" }), cannotChange(shown.state), cannotChange(hidden.state)]).toEqual([
            undefined,
            "A newer version wrote what your Files keep as Home's settings, and this version cannot change them without losing what it does not know.",
            "What your Files keep as Home's settings is not valid (pssz: record fixed region truncated). It is left as it is: nothing is shown and nothing is written.",
        ]);
    });

    it("where nothing can be changed, each thing outside Settings that would change them has its one line, and the press that leads to Settings; none where they can be", () => {
        const [later, none] = [offWords({ kind: "later" }), offWords({ kind: "refused", refused: { kind: "version", found: 2, known: 1 } })];
        expect(offWords({ kind: "own" })).toBeUndefined();
        expect(later && [later.go, later.arrange, later.block.said('@shop ("Corner Shop")'), later.block.then, later.deny]).toEqual([
            "Settings",
            "Arranging is off: a newer version wrote your settings.",
            'Blocking @shop ("Corner Shop") is off:',
            "a newer version wrote your settings.",
            "“Don't allow” will not be remembered: a newer version wrote your settings.",
        ]);
        expect(none && [none.go, none.arrange, none.block.said("@shop"), none.block.then, none.deny]).toEqual([
            "Settings",
            "Arranging is off: your settings cannot be read.",
            "Blocking @shop is off:",
            "your settings cannot be read.",
            "“Don't allow” will not be remembered: your settings cannot be read.",
        ]);
    });

    // (What the dock kept before the record: a text.)
    const TEXT_OF_BEFORE = new TextEncoder().encode('{"v":1,"at":1766000000000,"values":{"appearance":"dark"}}');
    it("what the dock kept before the record is started anew by the person: nothing set is written over that file alone, and it is changed as ever from then", async () => {
        const w = world();
        w.put(TEXT_OF_BEFORE);
        const page = opened(w, device());
        await page.load();
        expect([page.anewOffered, await page.anew(), page.anewOffered, cannotChange(page.state), hexOf(w.file!.bytes.slice(1)), w.made]).toEqual([true, "written", false, undefined, hexOf(record({})), 2]);
        expect([page.set({ appearance: "dark" }).ok, page.get().appearance]).toEqual([true, "dark"]);
    });

    it("started anew while another device wrote its settings: nothing is written over them, and they are what is shown", async () => {
        const w = world();
        w.put(TEXT_OF_BEFORE);
        const page = opened(w, device());
        await page.load();
        w.meanwhile = [() => w.put(plainOf("appearance-dark"))];
        expect([await page.anew(), page.get().appearance, page.anewOffered, hexOf(w.file!.bytes.slice(1)), w.made]).toEqual(["changed", "dark", false, hexOf(plainOf("appearance-dark")), 2]);
    });

    it("starting anew is not offered over a later build's record, over what a newer version wrote, or over this build's own, and writes nothing there", async () => {
        const files: [string, Uint8Array][] = [
            ["later", plainOf("later")],
            ["refused", HomeRecord.encodeChecked({ ...noHomeSettings(), v: 2 })],
            ["own", plainOf("appearance-dark")],
        ];
        for (const [kind, plain] of files) {
            const w = world();
            w.put(plain);
            const page = opened(w, device());
            await page.load();
            expect([page.state.kind, page.anewOffered, await page.anew(), hexOf(w.file!.bytes.slice(1)), w.made]).toEqual([kind, false, "not-offered", hexOf(plain), 1]);
        }
    });

    it("a change that was outrun three times, or that the record cannot hold, is said in a sentence", async () => {
        const [w, d] = [world(), device()];
        const kept = opened(w, d);
        await kept.load();
        const elsewhere = (n: number) => () => w.put(record({ media: new Map([[app(`app${n}`), true]]) }));
        w.meanwhile.push(elsewhere(1), elsewhere(2), elsewhere(3));
        kept.set({ appearance: "dark" });
        await kept.flush();
        // (What the page has is the record as it last read it: the second of the three the other writer wrote.)
        expect([kept.get(), kept.notice && notChanged(kept.notice)]).toEqual([{ media: { app2: true } }, "Not changed: what your Files keep as Home's settings was changed from somewhere else each of the 3 times this was written. Nothing was written: choose again."]);
        expect(notChanged({ kind: "not-saved", refused: { kind: "pssz", why: "pssz: encoded size exceeds maxDynamicData cap" } })).toBe("Not changed: Home's settings could not be saved: not valid (pssz: encoded size exceeds maxDynamicData cap).");
    });

    it("more than the record holds is refused at once, and nothing is changed", () => {
        const kept = opened(world(), device());
        const many = Object.fromEntries(Array.from({ length: 1025 }, (_, n) => [`app${n}`, true]));
        expect([kept.set({ reach: many }).ok, kept.get(), kept.unwritten]).toEqual([false, {}, false]);
    });
});

describe("the person's own settings copied into a role's", () => {
    /** A role's settings: on the device only. */
    const role = () => openHomeSettings({ copy: device().copy });

    it("every member is taken, with what the person's page has not written yet, and what the page does not show", async () => {
        const [w, d] = [world(), device()];
        w.put(plainOf("fullest"));
        const own = opened(w, d);
        await own.load();
        own.set({ appearance: "dark" });
        const [mine, into] = [device(), role()];
        const kept = openHomeSettings({ copy: mine.copy });
        kept.set({ media: { forum: true }, asks: { tokens: false } });
        expect([into.copyFrom(d.copy)?.ok, into.get()]).toEqual([true, { ...viewOf(recordOf("fullest")), appearance: "dark" }]);
        // (What the role had of its own leaves: the record is the person's, with the entry the page does not show.)
        expect([kept.copyFrom(d.copy)?.ok, hexOf(mine.kept()!.mine!)]).toEqual([true, packed({ ...recordOf("fullest"), appearance: 0 })]);
    });

    it("where the person's page changed nothing, the record as the file was read is taken", async () => {
        const [w, d] = [world(), device()];
        w.put(plainOf("media"));
        await opened(w, d).load();
        const into = role();
        expect([into.copyFrom(d.copy)?.ok, into.get()]).toEqual([true, { media: { chat: true } }]);
    });

    it("nothing is taken where there is no copy, or it holds a later build's record or none", async () => {
        const [w, d] = [world(), device()];
        w.put(plainOf("later"));
        await opened(w, d).load();
        const into = role();
        into.set({ appearance: "light" });
        const noRecord: SettingsCopyStore = { read: () => ({ id: null, read: Uint8Array.of(9), mine: null }), write: () => undefined };
        expect([into.copyFrom(device().copy), into.copyFrom(d.copy), into.copyFrom(noRecord), into.get()]).toEqual([undefined, undefined, undefined, { appearance: "light" }]);
    });
});

describe("the device's copy, as a text", () => {
    const texts = () => {
        const kept = new Map<string, string>();
        return { kept, getItem: (key: string) => kept.get(key) ?? null, setItem: (key: string, text: string) => void kept.set(key, text) };
    };
    const copy: SettingsCopy = { id: new Uint8Array(36).fill(7), read: plainOf("fullest"), mine: plainOf("media") };

    it("is read back as the bytes that were kept, each of the three, set or not", () => {
        const store = texts();
        const at = copyIn(store, "here");
        const back = [copy, { id: null, read: null, mine: plainOf("none") }, { id: null, read: null, mine: null }].map((one) => {
            at.write(one);
            return at.read();
        });
        expect(back).toEqual([copy, { id: null, read: null, mine: plainOf("none") }, { id: null, read: null, mine: null }]);
    });

    it("is kept under its key alone: another key's is another account's", () => {
        const store = texts();
        copyIn(store, "one").write(copy);
        expect([copyIn(store, "other").read(), copyIn(store, "one").read()]).toEqual([null, copy]);
    });

    it("what is there and is no copy is none: another version of the copy, no text of a record, no text", () => {
        const store = texts();
        const at = copyIn(store, "here");
        at.write(copy);
        const good = store.kept.get("here")!;
        const read = (text: string) => {
            store.kept.set("here", text);
            return at.read();
        };
        expect([read(good), read(good.replace('"v":1', '"v":2')), read("not a record"), read("")]).toEqual([copy, null, null, null]);
    });

    it("the settings opened over it come back as they were left: the record read, and a change not written yet", async () => {
        const [w, store] = [world(), texts()];
        w.put(plainOf("media"));
        const d = device();
        const first = openHomeSettings({ copy: copyIn(store, "here"), seal: w.seal, store: w.store, later: d.later, cancel: d.cancel });
        await first.load();
        first.set({ appearance: "dark" });
        const again = openHomeSettings({ copy: copyIn(store, "here"), seal: w.seal, store: w.store, later: d.later, cancel: d.cancel });
        expect([again.get(), again.unwritten]).toEqual([{ appearance: "dark", media: { chat: true } }, true]);
    });
});
