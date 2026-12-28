// Who an app is entered as when the key store's sealed record and the
// device's record are both there (entered-as.ts): the sealed record answers,
// a disagreement is said once and names no account, and nothing is repaired.
import { beforeEach, describe, expect, it } from "vitest";

import { accountFor } from "../sign-in/device";
import { askerEntered, askerEnteredByPerson, behind, enteredAs, takeUpFor } from "./entered-as";
import { stores, text, writer } from "./reader-test-stores";
import { type SessionRead, readSession } from "./session-reader";

const CHAIN = "00000002FB957AC2042A1865BF8B492EBECBBEF8CF4927442928319D4203B57E";
const KEY = Buffer.alloc(32, 7).toString("base64url");
const DEVICE_RECORD = "psibase.accounts.v1";
const readable = (user: string | null): SessionRead => ({ ok: true, session: { user, accounts: [] }, names: undefined });
const unreadable: SessionRead = { ok: false, why: "a test" };

describe("who an app is entered as, from the sealed record and the device's", () => {
    const made = (device: Record<string, string | undefined>) => {
        const lines: string[] = [];
        const reads: string[] = [];
        const ask = enteredAs(
            (app) => (reads.push(app), device[app]),
            (line) => lines.push(line),
        );
        return { ask, lines, reads };
    };
    it("the sealed record is the answer when it can be read; the device's is read too", () => {
        const { ask, lines, reads } = made({ tokens: "alice" });
        expect(ask("tokens", readable("alice"))).toBe("alice");
        expect(reads).toEqual(["tokens"]);
        expect(lines).toEqual([]);
    });
    it("the device's record is the answer only where the sealed one cannot be read, and nothing is logged of it", () => {
        const { ask, lines } = made({ tokens: "bob", symbol: undefined, nft: "" });
        expect(ask("tokens", unreadable)).toBe("bob");
        expect(ask("symbol", unreadable)).toBe("");
        expect(ask("nft", unreadable)).toBe("");
        expect(lines).toEqual([]);
    });
    it("nobody in both (no record, a guest, no choice) is no disagreement", () => {
        const { ask, lines } = made({ tokens: "", symbol: undefined });
        expect(ask("tokens", readable(null))).toBe("");
        expect(ask("symbol", readable(null))).toBe("");
        expect(lines).toEqual([]);
    });
    it("a disagreement: the answer stays the sealed record's, and it is logged naming the app and NOT the accounts", () => {
        const { ask, lines } = made({ tokens: "bobaccount" });
        expect(ask("tokens", readable("aliceaccount"))).toBe("aliceaccount");
        expect(lines).toHaveLength(1);
        expect(lines[0]).toContain("tokens");
        expect(lines[0]).toMatch(/differ/);
        expect(lines[0]).not.toContain("aliceaccount");
        expect(lines[0]).not.toContain("bobaccount");
        // Also when one side is nobody.
        expect(ask("tokens", readable(null))).toBe("");
        expect(lines).toHaveLength(2);
        expect(lines[1]).not.toContain("bobaccount");
    });
    it("is logged ONCE per (app, pair of values): again for another pair, again for another app, never twice for the same", () => {
        const device: Record<string, string | undefined> = { tokens: "bob", symbol: "bob" };
        const { ask, lines } = made(device);
        for (let i = 0; i < 5; ++i) ask("tokens", readable("alice"));
        expect(lines).toHaveLength(1);
        ask("symbol", readable("alice"));
        expect(lines).toHaveLength(2);
        expect(lines[1]).toContain("symbol");
        device.tokens = "carol";
        ask("tokens", readable("alice"));
        ask("tokens", readable("alice"));
        expect(lines).toHaveLength(3);
        // The two agree for a while, then the first pair comes back: it was said already.
        device.tokens = "alice";
        ask("tokens", readable("alice"));
        device.tokens = "bob";
        ask("tokens", readable("alice"));
        expect(lines).toHaveLength(3);
    });
});

describe("a disagreement repairs nothing", () => {
    beforeEach(() => window.localStorage.clear());
    it("leaves both stores byte for byte: the sealed records and the device's record, with the real readers", async () => {
        // The key store says alice; the device's record says bob.
        const w = await writer(KEY);
        const sealed: Record<string, string> = {};
        for (const [bucket, value] of [
            ["logged_in_user", text.encode("alice")],
            ["connected_accounts", Uint8Array.from([4, 0, 0, 0, 4, 0, 0, 0])],
        ] as const) {
            const [name, stored] = await w.seal(`${CHAIN}:non-trx:host:${bucket}:tokens`, value);
            sealed[name] = stored;
        }
        const device = JSON.stringify({ accounts: [{ name: "alice" }, { name: "bob" }], current: "alice", apps: { tokens: "bob" } });
        window.localStorage.setItem(DEVICE_RECORD, device);
        const sealedBefore = JSON.stringify(sealed);
        const all = () => JSON.stringify(Object.keys(window.localStorage).map((k) => [k, window.localStorage.getItem(k)]));
        const deviceBefore = all();

        // (This store throws on anything but getItem, and records every use.)
        const { env, trace } = stores({ local: sealed, clientKey: KEY });
        const lines: string[] = [];
        const ask = enteredAs(accountFor, (line) => lines.push(line));
        for (let i = 0; i < 3; ++i) expect(ask("tokens", await readSession("tokens", CHAIN, env))).toBe("alice");

        expect(lines).toHaveLength(1);
        expect(lines[0]).not.toMatch(/alice|bob/);
        expect(JSON.stringify(sealed)).toBe(sealedBefore);
        expect(all()).toBe(deviceBefore);
        expect(window.localStorage.getItem(DEVICE_RECORD)).toBe(device);
        expect(trace.filter((t) => t.startsWith("local.")).every((t) => t === "local.getItem")).toBe(true);
        expect(trace.some((t) => /createObjectStore|database-made|readwrite|put|delete/.test(t))).toBe(false);
    });
});

describe("whether the key store's record is behind the sign-in pages' (a second account made in the same browser)", () => {
    const sealed = (user: string | null): SessionRead => ({ ok: true, session: { user, accounts: [] }, names: undefined });
    const closed: SessionRead = { ok: false, why: "a test" };
    it("BEHIND: the device names an account for the app and the sealed record says AN EARLIER ACCOUNT, or nobody", () => {
        expect(behind("bob", sealed("alice"), false)).toBe(true);
        expect(behind("bob", sealed(null), false)).toBe(true);
        expect(behind("bob", sealed(""), false)).toBe(true);
    });
    it("not behind: the two agree; the device names nobody (logged out of the app, a guest); the sealed record cannot be read", () => {
        expect(behind("bob", sealed("bob"), false)).toBe(false);
        expect(behind(undefined, sealed("alice"), false)).toBe(false);
        expect(behind("", sealed("alice"), false)).toBe(false);
        expect(behind(undefined, sealed(null), false)).toBe(false);
        expect(behind("bob", closed, false)).toBe(false);
    });

    it("NEVER BEHIND FOR AN ACCOUNT THAT SIGNED OUT: the key store says nobody because the person left, and only the passkey brings them back", () => {
        expect(behind("bob", sealed(null), true)).toBe(false);
        expect(behind("bob", sealed(""), true)).toBe(false);
        expect(behind("bob", sealed("alice"), true)).toBe(false);
    });

    const taken = async (device: Record<string, string | undefined>, read: SessionRead | Error, again = false, app: string | null = "home", out: string[] = []) => {
        const calls: unknown[][] = [];
        const reads: string[] = [];
        await takeUpFor(
            async (...args) => void calls.push(args),
            "https://home.example",
            again,
            app ?? undefined,
            (of) => device[of],
            async (of) => {
                reads.push(of);
                if (read instanceof Error) throw read;
                return read;
            },
            (account) => out.includes(account),
        );
        return { calls, reads };
    };
    it("THE FRAME'S TAKING UP IS TOLD: behind, for the app of the origin, read as it is now", async () => {
        expect(await taken({ home: "bob" }, sealed("alice"))).toEqual({ calls: [["https://home.example", false, true]], reads: ["home"] });
        expect(await taken({ home: "bob", tokens: "carol" }, sealed("bob"), true)).toEqual({ calls: [["https://home.example", true, false]], reads: ["home"] });
        expect((await taken({ tokens: "bob" }, sealed("alice"))).calls).toEqual([["https://home.example", false, false]]);
        expect((await taken({ home: "bob" }, closed)).calls).toEqual([["https://home.example", false, false]]);
    });
    it("AFTER SIGN OUT NOTHING IS TAKEN UP FOR THE ACCOUNT: the device still names it for an app, the key store says nobody, and the frame is told NOT behind; another account of the browser is taken up as before", async () => {
        // (Home's Sign out as bob left the device's record naming bob for tokens, marked signed out.)
        expect((await taken({ home: "bob" }, sealed(null), false, "home", ["bob"])).calls).toEqual([["https://home.example", false, false]]);
        expect((await taken({ home: "bob" }, sealed("alice"), true, "home", ["bob"])).calls).toEqual([["https://home.example", true, false]]);
        // (alice signed out; bob, whom the device names for the app, did not.)
        expect((await taken({ home: "bob" }, sealed(null), false, "home", ["alice"])).calls).toEqual([["https://home.example", false, true]]);
    });
    it("an origin that is no app's: told not behind, and nothing is read", async () => {
        expect(await taken({ home: "bob" }, sealed("alice"), false, null)).toEqual({ calls: [["https://home.example", false, false]], reads: [] });
    });
    it("a reading or a taking up that fails resolves all the same; no seed: nothing is read", async () => {
        expect((await taken({ home: "bob" }, new Error("no store"))).calls).toEqual([]);
        await expect(takeUpFor(async () => Promise.reject(new Error("no")), "https://home.example", false, "home", () => "bob", async () => sealed("alice"), () => false)).resolves.toBeUndefined();
        let read = 0;
        await takeUpFor(undefined, "https://home.example", false, "home", () => "bob", async () => (++read, sealed("alice")), () => false);
        expect(read).toBe(0);
    });
});

// WHERE THE FRAME IS KEPT APART FROM THE SIGN-IN PAGES (Safari) every page load had the legacy path loaded to take a
// sign-in up, whether or not there was one (gofractally/psibase#2810). The frame now leaves it out ONLY WHEN NOTHING
// IS LEFT TO TAKE UP, which is when three things name ONE account, by its NUMBER: the key store's record as the
// session reader reads it, the frame's own note of what it took up last, and the account whose keys the vault's
// frame says were placed for the app LAST, at the very moment the note names. Anything missing, unreadable or
// different is the legacy path's to decide, exactly as before.
describe("kept apart: whether anything is left to take up (the short path)", () => {
    const sealed = (user: string | null): SessionRead => ({ ok: true, session: { user, accounts: [] }, names: undefined });
    const closed: SessionRead = { ok: false, why: "a test" };
    const ORIGIN = "https://tokens.example";
    const AT = 1797774710212;
    // A READABLE name is the one spelling of its number. A HASHED name's number has two: the name, and the text of
    // the number ("#" and 13 characters), which is how the node writes it.
    const PEOPLE = [
        { kind: "readable", name: "alice", text: "alice", other: "bob" },
        { kind: "hashed", name: "carolaccount1", text: "#lepoiyzbznuaa", other: "tkhgiqwbu" },
    ] as const;
    const note = (account: unknown, at: unknown = AT) => JSON.stringify({ account, at });
    const vault = (accounts: unknown, at: unknown = AT, partition: unknown = true) => ({ partition, accounts, at });
    type Given = { mark: string | null | Error; read: SessionRead | Error; held: unknown; again?: boolean; dock?: boolean; device?: string; out?: boolean; noApp?: boolean };
    const taken = async (given: Given) => {
        const legacy: unknown[][] = [];
        const vaultAsked: string[] = [];
        const marksRead: string[] = [];
        const done = takeUpFor(
            async (...args) => void legacy.push(args),
            ORIGIN,
            given.again ?? false,
            given.noApp ? undefined : "tokens",
            () => given.device,
            async () => {
                if (given.read instanceof Error) throw given.read;
                return given.read;
            },
            () => given.out ?? false,
            {
                held: async (app) => {
                    vaultAsked.push(app);
                    if (given.held instanceof Error) throw given.held;
                    return given.held;
                },
                mark: (app) => {
                    marksRead.push(app);
                    if (given.mark instanceof Error) throw given.mark;
                    return given.mark;
                },
                dock: () => given.dock ?? false,
            },
        );
        await expect(done).resolves.toBeUndefined();
        return { legacy, vaultAsked, marksRead: marksRead.length };
    };
    /** The legacy path asked exactly as before the short path existed: once, for the origin, not again, not behind. */
    const LEGACY = [[ORIGIN, false, false]];

    it.each(PEOPLE)("NOTHING IS LEFT ($kind name): the key store, the mark and the vault's frame name the account, keys placed when the mark says. The legacy path is NOT asked; the vault's frame is asked once, for the app; the mark is read, and nothing is written (there is no door to write by)", async (who) => {
        expect(await taken({ mark: note(who.name), read: sealed(who.name), held: vault([who.name]) })).toEqual({ legacy: [], vaultAsked: ["tokens"], marksRead: 1 });
        // (Other accounts the app was entered as here before are held too: the one placed LAST is first.)
        expect((await taken({ mark: note(who.name), read: sealed(who.name), held: vault([who.name, who.other]) })).legacy).toEqual([]);
        // (A grant with no moment noted is placed "at 0" for the vault's frame and for the mark alike.)
        expect((await taken({ mark: note(who.name, 0), read: sealed(who.name), held: vault([who.name], 0) })).legacy).toEqual([]);
    });

    it("THE THREE AGREE BY NUMBER, SPELLED DIFFERENTLY (a hashed name: its name here, the text of its number there): nothing is left; a readable name has one spelling, and what is not it names no account", async () => {
        const hashed = PEOPLE[1];
        for (const [mark, read, held] of [
            [hashed.text, hashed.name, hashed.name],
            [hashed.name, hashed.name, hashed.text],
            [hashed.text, hashed.name, hashed.text],
        ])
            expect((await taken({ mark: note(mark), read: sealed(read), held: vault([held]) })).legacy, `${mark} ${read} ${held}`).toEqual([]);
        // (Two hashed names are two numbers, however alike they are spelled: never one account.)
        expect((await taken({ mark: note(hashed.text), read: sealed(hashed.name), held: vault([hashed.other]) })).legacy).toEqual(LEGACY);
        const readable = PEOPLE[0];
        for (const [mark, held] of [
            ["#asf4paaaaaaaa", readable.name],
            [readable.name, "#asf4paaaaaaaa"],
            ["Alice", readable.name],
            [readable.name, " alice"],
        ])
            expect((await taken({ mark: note(mark), read: sealed(readable.name), held: vault([held]) })).legacy, `${mark} ${held}`).toEqual(LEGACY);
    });

    it.each(PEOPLE)("THE MARK NAMES ANOTHER ACCOUNT ($kind name): the legacy path, as before, and the vault's frame is not asked here (the legacy path asks it)", async (who) => {
        expect(await taken({ mark: note(who.other), read: sealed(who.name), held: vault([who.name]) })).toMatchObject({ legacy: LEGACY, vaultAsked: [] });
    });

    it.each(PEOPLE)("NO MARK, or one that is not this frame's note ($kind name): the legacy path", async (who) => {
        const agreed = { read: sealed(who.name), held: vault([who.name]) };
        for (const mark of [null, "", "null", "{", "[]", JSON.stringify(who.name), note(undefined), note(""), note(7), note(who.name, String(AT)), note(who.name, null), JSON.stringify({ account: who.name }), JSON.stringify({ at: AT })])
            expect((await taken({ mark, ...agreed })).legacy, String(mark)).toEqual(LEGACY);
        // (No storage here: reading the mark fails. The legacy path, and nothing hangs.)
        expect((await taken({ mark: new Error("no storage"), ...agreed })).legacy).toEqual(LEGACY);
    });

    it.each(PEOPLE)("THE KEYS WERE PLACED AT ANOTHER MOMENT THAN THE MARK NOTES ($kind name; placed again since: a new entry, which the legacy path notes or follows): the legacy path", async (who) => {
        expect((await taken({ mark: note(who.name, AT), read: sealed(who.name), held: vault([who.name], AT + 1) })).legacy).toEqual(LEGACY);
        expect((await taken({ mark: note(who.name, AT), read: sealed(who.name), held: vault([who.name], AT - 1) })).legacy).toEqual(LEGACY);
        expect((await taken({ mark: note(who.name, AT), read: sealed(who.name), held: { partition: true, accounts: [who.name] } })).legacy).toEqual(LEGACY);
        expect((await taken({ mark: note(who.name, AT), read: sealed(who.name), held: vault([who.name], String(AT)) })).legacy).toEqual(LEGACY);
        // (A moment is a number, on both sides: two texts that are alike are no moment.)
        expect((await taken({ mark: note(who.name, String(AT)), read: sealed(who.name), held: vault([who.name], String(AT)) })).legacy).toEqual(LEGACY);
        expect((await taken({ mark: JSON.stringify({ account: who.name }), read: sealed(who.name), held: { partition: true, accounts: [who.name] } })).legacy).toEqual(LEGACY);
    });

    it.each(PEOPLE)("THE VAULT'S FRAME HOLDS NOTHING FOR THE ACCOUNT ($kind name): no keys for the app; another account's; the account's, with another's placed last; an answer that is not one of a frame that keeps grants: the legacy path", async (who) => {
        const own = { mark: note(who.name), read: sealed(who.name) };
        for (const held of [vault([]), vault([who.other]), vault([who.other, who.name]), vault([who.name], AT, false), vault([who.name], AT, "true"), vault(who.name), vault(undefined), { accounts: [who.name], at: AT }, null, 7, "held", [who.name]])
            expect(await taken({ ...own, held }), JSON.stringify(held)).toMatchObject({ legacy: LEGACY, vaultAsked: ["tokens"] });
    });

    it.each(PEOPLE)("THE VAULT'S ANSWER FAILS, OR NEVER COMES ($kind name; the door answers undefined once the vault's client has waited its own limit, vault-client.ts): the legacy path, and the taking up resolves", async (who) => {
        const own = { mark: note(who.name), read: sealed(who.name) };
        expect(await taken({ ...own, held: new Error("the vault could not be asked") })).toMatchObject({ legacy: LEGACY, vaultAsked: ["tokens"] });
        expect(await taken({ ...own, held: undefined })).toMatchObject({ legacy: LEGACY, vaultAsked: ["tokens"] });
    });

    it.each(PEOPLE)("THE SESSION READER SAYS NOBODY, another account, or cannot read ($kind name): the legacy path, and the vault's frame is not asked here", async (who) => {
        const rest = { mark: note(who.name), held: vault([who.name]) };
        for (const read of [sealed(null), sealed(""), sealed(who.other), closed])
            expect(await taken({ ...rest, read }), JSON.stringify(read)).toMatchObject({ legacy: LEGACY, vaultAsked: [] });
    });

    it.each(PEOPLE)("AFTER A SIGN-OUT AND A SIGN-IN AS ANOTHER ACCOUNT ($kind name) THE OLD MARK DECIDES NOTHING: the mark still names the account that left; the legacy path is asked whatever the key store here still says", async (who) => {
        // (Home's Sign out ends the account's grants at the vault; the other account's keys are then placed for the app.)
        const after = vault([who.other], AT + 60_000);
        // The key store under this app's pages was not reached by the sign-out and still names the account that left:
        expect((await taken({ mark: note(who.name), read: sealed(who.name), held: after })).legacy).toEqual(LEGACY);
        // it says nobody (the app's own "Log out" was pressed here too):
        expect((await taken({ mark: note(who.name), read: sealed(null), held: after })).legacy).toEqual(LEGACY);
        // it names the new account already, and the mark is the old one:
        expect((await taken({ mark: note(who.name), read: sealed(who.other), held: after })).legacy).toEqual(LEGACY);
        // nobody has entered the app since (the vault's frame holds no keys for it any more):
        expect((await taken({ mark: note(who.name), read: sealed(who.name), held: vault([], 0) })).legacy).toEqual(LEGACY);
        // THE SAME ACCOUNT signed in again: its keys were placed anew, at another moment than the mark notes.
        expect((await taken({ mark: note(who.name), read: sealed(who.name), held: vault([who.name], AT + 60_000) })).legacy).toEqual(LEGACY);
    });

    it.each(PEOPLE)("THE APP HAS JUST BEEN ENTERED AS ANOTHER ACCOUNT ($kind name; `again`, frame.ts `reread`): the legacy path always, though all three agree", async (who) => {
        expect(await taken({ mark: note(who.name), read: sealed(who.name), held: vault([who.name]), again: true })).toMatchObject({ legacy: [[ORIGIN, true, false]], vaultAsked: [] });
    });

    it.each(PEOPLE)("UNDER THE DOCK ($kind name) the legacy path enters the app as the dock's account itself: always asked, though all three agree", async (who) => {
        expect(await taken({ mark: note(who.name), read: sealed(who.name), held: vault([who.name]), dock: true })).toMatchObject({ legacy: LEGACY, vaultAsked: [] });
    });

    it.each(PEOPLE)("WHERE THE KEY STORE'S RECORD IS BEHIND THE SIGN-IN PAGES' ($kind name) the legacy path is told so, as before, though the mark and the vault's frame agree with the key store", async (who) => {
        expect(await taken({ mark: note(who.name), read: sealed(who.name), held: vault([who.name]), device: who.other })).toMatchObject({ legacy: [[ORIGIN, false, true]], vaultAsked: [] });
    });

    it.each(PEOPLE)("A NOTE SOMEBODY ELSE WROTE DECIDES NOTHING BY ITSELF ($kind name): it cannot name the account. One that agrees with the vault's frame on ANOTHER account than the key store's, one that names the key store's account while the vault's frame names another, one that names a moment of its own: the legacy path", async (who) => {
        expect((await taken({ mark: note(who.other), read: sealed(who.name), held: vault([who.other]) })).legacy).toEqual(LEGACY);
        expect((await taken({ mark: note(who.name), read: sealed(who.name), held: vault([who.other]) })).legacy).toEqual(LEGACY);
        expect((await taken({ mark: note(who.name, AT + 86_400_000), read: sealed(who.name), held: vault([who.name]) })).legacy).toEqual(LEGACY);
        expect((await taken({ mark: note(who.name, Number.MAX_SAFE_INTEGER), read: sealed(who.name), held: vault([who.name]) })).legacy).toEqual(LEGACY);
    });

    it.each(PEOPLE)("AN ORIGIN THAT IS NO APP'S (a page of another network; $kind name): nothing is looked at, neither the note nor the vault's frame, though everything would agree for the wallet; the legacy path is told as before", async (who) => {
        expect(await taken({ mark: note(who.name), read: sealed(who.name), held: vault([who.name]), noApp: true })).toEqual({ legacy: LEGACY, vaultAsked: [], marksRead: 0 });
    });
});

// gofractally/psibase#3405. THE STANDING NOTE THAT THE DOCK WAS LEFT (../left-list.ts) IS DROPPED WHERE THE FRAME FINDS
// THE DOCK ENTERED AS AN ACCOUNT AGAIN, and this is the rule of where that is: the session app of the page (the app of
// the origin that opened the channel), the shell its channel names (./shell.ts `viewOf`: none for a page's own channel)
// and who the page's app is entered as. Answers the name whose note is dropped, or none. (The one line that asks it,
// frame.ts `enter`: frame-asker-left.test.ts.)
describe("whose standing note is dropped where a page is entered (`askerEntered`)", () => {
    it("THE DOCK'S OWN PAGE, ENTERED AS AN ACCOUNT: the dock's", () => {
        expect(askerEntered("home", undefined, "alice")).toBe("home");
    });

    it("the dock's own page entered as NOBODY: none", () => {
        expect(askerEntered("home", undefined, "")).toBeUndefined();
    });

    it("a channel of the dock's that names a shell (an app's plugin for the dock, a page the dock carries): none, though the dock is entered as an account", () => {
        expect(askerEntered("home", "home", "alice")).toBeUndefined();
    });

    it("AN APP'S OWN PAGE, entered as an account at its own address: none. It says nothing of the dock", () => {
        expect(askerEntered("chat", undefined, "alice")).toBeUndefined();
    });
});

// gofractally/psibase#3452. THE SAME NOTE IS DROPPED A SECOND WAY, WHERE THE PERSON CAME BACK BY THEIR OWN DOING, before
// any frame has entered: the dock's page names the account from the node's word, and a tab that left then never reached
// the frame's drop above. This is the rule of that second place: the app the person is on the way into, who as, whether
// the entry is their own doing, and whether the round is a quiet one. Answers the name whose note is dropped, or none.
// (The sign-in pages' door that asks it: ../sign-in/person-chose.test.ts. The round it is there for, at the signed-in
// page's answer: frame-asker-left.test.ts. The arriving frame: ../arrive.test.ts.)
describe("whose standing note is dropped where a person came back by their own doing (`askerEnteredByPerson`)", () => {
    it("THE DOCK, AN ACCOUNT, THE PERSON'S OWN DOING, NOT A QUIET ROUND: the dock's", () => {
        // FAULT (the rule answers none): red here.
        expect(askerEnteredByPerson("home", "alice", true, false)).toBe("home");
    });

    it("ANOTHER APP, the rest the same: none. A choice for an app says nothing of the dock", () => {
        // FAULT (the app is not asked): red here.
        expect(askerEnteredByPerson("chat", "alice", true, false)).toBeUndefined();
    });

    it("the dock and NOBODY (no account; an empty name): none", () => {
        // FAULT (the account is not asked): red here.
        expect([askerEnteredByPerson("home", undefined, true, false), askerEnteredByPerson("home", "", true, false)]).toEqual([undefined, undefined]);
    });

    it("the dock, an account, NOT THE PERSON'S OWN DOING: none. That road's drop is the frame's", () => {
        // FAULT (`own` is not asked): red here.
        expect(askerEnteredByPerson("home", "alice", false, false)).toBeUndefined();
    });

    it("the dock, an account, the person's own doing, IN A QUIET ROUND: none", () => {
        // FAULT (`quiet` is not asked): red here.
        expect(askerEnteredByPerson("home", "alice", true, true)).toBeUndefined();
    });
});
