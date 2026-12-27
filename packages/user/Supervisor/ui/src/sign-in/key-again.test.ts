// A KEY THIS DEVICE DOES NOT HAVE, AND THE PASSKEY THAT PUTS IT RIGHT (key-again.ts; gofractally/psibase#3359).
//
// WHAT IS HELD HERE, by the page's own rule for an arrival with `refresh=1` (`keyRound`) and for its own retry of a
// login (`retry`):
//   R1. the sentence about storage kept apart is said only where storage is kept apart;
//   R2. a round the dock made ends at the passkey for the account, or at the vault's unlock page, whatever the tab
//       keeps and however long ago the call failed;
//   R3. an arrival nobody pressed for is turned to the passkey at most once for one key, decided by the key the
//       network takes and by no clock.
// And the three shapes of the fault, each played as it happened: a round that went well, a round the person left,
// and a press long after the call that failed.
//
// WHAT IS PLAYED: the tab's own storage, the network's answer for the account's key, and whether the app's pages
// keep the vault's storage apart. WHAT IS REAL: the rule (key-again.ts) and the notes of the supervisor's frame, as
// that frame writes them and as the page takes them (vault-locked.ts), in this test's own window, with its clock set.
//
// NOT HELD HERE: the page's own lines that hand the rule its facts and do what it answers (main.ts). The page cannot
// be loaded in a test; a walk on a node shows them.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { noteKeyMissing, noteVaultLocked, takeKeyMissing, takeVaultLocked } from "../vault-locked";
import { type KeyNow, asksByItself, isDockRound, keyRound, markKey, markOf, noKeyWords, passkeyOpened, refreshed, retry, whyOf } from "./key-again";

const T0 = 1_800_000_000_000;
const MINUTE = 60_000;

type Tab = Pick<Storage, "getItem" | "setItem" | "removeItem">;
/** The tab's own storage, played. */
const tab = (): Tab => {
    const kept = new Map<string, string>();
    return { getItem: (key) => kept.get(key) ?? null, setItem: (key, value) => void kept.set(key, value), removeItem: (key) => void kept.delete(key) };
};
/** A storage that takes nothing and says nothing. */
const deaf = (): Tab => ({ getItem: () => null, setItem: () => undefined, removeItem: () => undefined });
/** One that throws at every touch. */
const broken = (): Tab => {
    const no = () => {
        throw new Error("no storage");
    };
    return { getItem: no, setItem: no, removeItem: no };
};

/** The key the network takes for an account, and two it takes after the key was replaced (the active key; the owner key). */
const KEY: KeyNow = { owner: "0", active: "0" };
const ACTIVE_REPLACED: KeyNow = { owner: "0", active: "1" };
const OWNER_REPLACED: KeyNow = { owner: "1", active: "0" };

/** The addresses the tab arrives with: sent by an app's page in a tab of its own; and the dock's round, with its cause. */
const BY_APP = "app=tokens&path=%2Fsend&refresh=1";
const DOCK_NO_KEY = "app=home&path=%2F%40tokens%2Fsend&refresh=1&asked=1&why=no-key";
const DOCK_LOCKED = "app=home&path=%2F%40tokens%2Fsend&refresh=1&asked=1&why=locked";

/**
 * THE TAB ARRIVES at the page with `address`, the frame's notes being what this window keeps now. `key`: what the
 * network answers for the account's key ("down": it cannot be asked). What the page does, and what it asked the
 * network for.
 */
const arrive = async (given: { address: string; tab: Tab; recorded?: string; key?: KeyNow | "down"; apart?: boolean }) => {
    const query = new URLSearchParams(given.address);
    const asked: string[] = [];
    const does = await keyRound({
        dock: isDockRound(query, query.get("app") ?? ""),
        why: whyOf(query),
        locked: takeVaultLocked,
        missing: takeKeyMissing,
        isName: (name) => /^[a-z][a-z0-9-]{0,17}$/.test(name),
        recorded: given.recorded,
        apart: async () => given.apart ?? false,
        withRequest: query.has("enter"),
        tab: given.tab,
        keyNow: async (account) => {
            asked.push(account);
            if (given.key === "down") throw new Error("the node did not answer");
            return given.key;
        },
    });
    return { does, asked };
};

beforeEach(() => {
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(T0);
    window.localStorage.clear();
});
afterEach(() => {
    vi.useRealTimers();
});

describe("R3, THE GUARD: by itself, the page asks for the passkey at most once for one key", () => {
    it("NO MARK: asked, and the tab keeps the key the network takes for the account", () => {
        const kept = tab();
        expect([asksByItself(kept, "alice", KEY), markOf(kept, "alice")]).toEqual([true, KEY]);
    });

    it("THE SAME KEY AGAIN: not asked a second time, however often, and the mark stands", () => {
        const kept = tab();
        asksByItself(kept, "alice", KEY);
        expect([asksByItself(kept, "alice", { ...KEY }), asksByItself(kept, "alice", KEY), markOf(kept, "alice")]).toEqual([false, false, KEY]);
    });

    it("THE KEY WAS REPLACED SINCE (either of its two numbers is another): asked, and the tab keeps the new one", () => {
        for (const now of [ACTIVE_REPLACED, OWNER_REPLACED]) {
            const kept = tab();
            asksByItself(kept, "alice", KEY);
            expect([asksByItself(kept, "alice", now), markOf(kept, "alice")], JSON.stringify(now)).toEqual([true, now]);
        }
    });

    it("THE NETWORK COULD NOT SAY: not asked by itself, with a mark or without, and nothing is written", () => {
        const [none, marked] = [tab(), tab()];
        asksByItself(marked, "alice", KEY);
        expect([asksByItself(none, "alice", undefined), markOf(none, "alice"), asksByItself(marked, "alice", undefined), markOf(marked, "alice")]).toEqual([false, undefined, false, KEY]);
    });

    it("A TAB THAT KEEPS NOTHING is not turned by itself: `once` could not be held", () => {
        expect([asksByItself(deaf(), "alice", KEY), asksByItself(broken(), "alice", KEY)]).toEqual([false, false]);
    });

    it("WHAT THE TAB HOLDS THAT IS NO SUCH MARK (a time, other JSON, numbers that are not text, no JSON) is read as none: asked, and the mark stands in its place", () => {
        for (const held of ["1800000000000", "null", "{}", '{"owner":"0"}', '{"owner":0,"active":0}', '["0","0"]', '"0.0"', "", "{"]) {
            const kept = tab();
            kept.setItem(markKey("alice"), held);
            expect([markOf(kept, "alice"), asksByItself(kept, "alice", KEY), markOf(kept, "alice")], JSON.stringify(held)).toEqual([undefined, true, KEY]);
        }
    });

    it("THE MARK IS ONE ACCOUNT'S: another account with the same numbers is asked, and each keeps its own", () => {
        const kept = tab();
        asksByItself(kept, "alice", KEY);
        expect([asksByItself(kept, "bob", KEY), asksByItself(kept, "alice", KEY), asksByItself(kept, "bob", KEY)]).toEqual([true, false, false]);
    });

    it("THE ONE GOOD END (the passkey opened the account): that account's mark goes, and no other's", () => {
        const kept = tab();
        asksByItself(kept, "alice", KEY);
        asksByItself(kept, "bob", KEY);
        passkeyOpened(kept, "alice");
        passkeyOpened(broken(), "alice");
        expect([markOf(kept, "alice"), markOf(kept, "bob")]).toEqual([undefined, KEY]);
    });
});

describe("THE THREE SHAPES OF THE FAULT, each as it happened", () => {
    it("1. A ROUND THAT WENT WELL: the passkey opened the account, and the next key this device loses in the same tab is asked for", async () => {
        const kept = tab();
        noteKeyMissing("alice");
        const first = await arrive({ address: BY_APP, tab: kept, key: KEY });
        passkeyOpened(kept, "alice");
        // (Later, the same tab: a call fails for want of the key again. The network takes the same key as before.)
        vi.setSystemTime(T0 + 30 * MINUTE);
        noteKeyMissing("alice");
        const second = await arrive({ address: BY_APP, tab: kept, key: KEY });
        expect([first.does, second.does]).toEqual([
            { does: "passkey", account: "alice" },
            { does: "passkey", account: "alice" },
        ]);
    });

    it("2. A ROUND THE PERSON LEFT: the dock's round, made on their press, is asked all the same, and neither reads nor writes the mark", async () => {
        const kept = tab();
        noteKeyMissing("alice");
        await arrive({ address: BY_APP, tab: kept, key: KEY });
        // (The passkey was not used: nothing ended the round. The person presses in the dock's note.)
        const pressed = await arrive({ address: DOCK_NO_KEY, tab: kept, recorded: "alice", key: ACTIVE_REPLACED });
        expect([pressed.does, pressed.asked, markOf(kept, "alice")]).toEqual([{ does: "passkey", account: "alice" }, [], KEY]);
    });

    it("2, the other side: after the round that was left, the same arrival BY ITSELF is not asked again; the page says so", async () => {
        const kept = tab();
        noteKeyMissing("alice");
        await arrive({ address: BY_APP, tab: kept, key: KEY });
        noteKeyMissing("alice");
        expect((await arrive({ address: BY_APP, tab: kept, key: KEY })).does).toEqual({ does: "says", account: "alice" });
    });

    it("3. A PRESS LONG AFTER THE CALL THAT FAILED: the cause is the address's, and the account is the one this page's record has the dock entered as, whatever a note of the frame's says", async () => {
        noteKeyMissing("bob");
        vi.setSystemTime(T0 + 10 * MINUTE);
        const pressed = await arrive({ address: DOCK_NO_KEY, tab: tab(), recorded: "alice" });
        expect(pressed.does).toEqual({ does: "passkey", account: "alice" });
    });

    it("3, with no note at all (it was taken, or never written here): the account is the one this page's record has the dock entered as", async () => {
        const pressed = await arrive({ address: DOCK_NO_KEY, tab: tab(), recorded: "alice" });
        expect(pressed.does).toEqual({ does: "passkey", account: "alice" });
    });

    it("3, a locked vault: the vault's unlock page, for the record's account whatever a note says; for the note's, however old the note, only where the record names nobody", async () => {
        noteVaultLocked("bob");
        vi.setSystemTime(T0 + 10 * MINUTE);
        const recorded = await arrive({ address: DOCK_LOCKED, tab: tab(), recorded: "alice" });
        noteVaultLocked("bob");
        vi.setSystemTime(T0 + 20 * MINUTE);
        const noted = await arrive({ address: DOCK_LOCKED, tab: tab() });
        expect([recorded.does, noted.does]).toEqual([
            { does: "unlock", account: "alice" },
            { does: "unlock", account: "bob" },
        ]);
    });
});

describe("R2: THE DOCK'S ROUND, whatever the tab keeps", () => {
    it("is asked with the mark holding the very key the network takes, and writes none where there is none", async () => {
        const [marked, none] = [tab(), tab()];
        asksByItself(marked, "alice", KEY);
        const again = await arrive({ address: DOCK_NO_KEY, tab: marked, recorded: "alice", key: KEY });
        const first = await arrive({ address: DOCK_NO_KEY, tab: none, recorded: "alice", key: KEY });
        expect([again.does, first.does, markOf(none, "alice")]).toEqual([{ does: "passkey", account: "alice" }, { does: "passkey", account: "alice" }, undefined]);
    });

    it("THE CAUSE IS THE ADDRESS'S: a note of the OTHER cause is not read for it, and stays", async () => {
        noteVaultLocked("bob");
        const pressed = await arrive({ address: DOCK_NO_KEY, tab: tab(), recorded: "alice" });
        expect([pressed.does, takeVaultLocked()]).toEqual([{ does: "passkey", account: "alice" }, "bob"]);
    });

    // (The frame keeps ONE note of a cause, for whichever page's call failed last, in any tab.)
    it("THE NOTE IS ANOTHER TAB'S (an app at its own address, entered as another account, wrote it after the dock's own was taken): the dock's press asks for the account the DOCK is entered as, and the note is gone afterwards", async () => {
        noteKeyMissing("alice");
        const byItself = await arrive({ address: DOCK_NO_KEY, tab: tab(), recorded: "alice" });
        noteKeyMissing("bob");
        const pressed = await arrive({ address: DOCK_NO_KEY, tab: tab(), recorded: "alice" });
        expect([byItself.does, pressed.does, takeKeyMissing(true)]).toEqual([{ does: "passkey", account: "alice" }, { does: "passkey", account: "alice" }, undefined]);
    });

    it("THE NOTE OF THE CAUSE IS TAKEN OUT although the record names the account: inside its minute it does not turn the next arrival, which has nothing to do with it, to the passkey", async () => {
        noteKeyMissing("alice");
        await arrive({ address: DOCK_NO_KEY, tab: tab(), recorded: "alice" });
        expect((await arrive({ address: BY_APP, tab: tab(), key: KEY })).does).toEqual({ does: "ordinary" });
    });

    it("WHERE THE RECORD NAMES NOBODY the account is the frame's note's, however old the note, once", async () => {
        noteKeyMissing("bob");
        vi.setSystemTime(T0 + 10 * MINUTE);
        const noted = await arrive({ address: DOCK_NO_KEY, tab: tab() });
        const again = await arrive({ address: DOCK_NO_KEY, tab: tab() });
        expect([noted.does, again.does]).toEqual([{ does: "passkey", account: "bob" }, { does: "ordinary" }]);
    });

    it("A NOTE THAT NAMES NO ACCOUNT is not one: where the record names nobody either, nothing of a key", async () => {
        noteKeyMissing("Not A Name");
        expect((await arrive({ address: DOCK_NO_KEY, tab: tab() })).does).toEqual({ does: "ordinary" });
    });

    it("NOBODY TO ASK FOR (no note, and the record has the dock entered as nobody): nothing of a key, the ordinary road", async () => {
        expect([(await arrive({ address: DOCK_NO_KEY, tab: tab() })).does, (await arrive({ address: DOCK_LOCKED, tab: tab() })).does]).toEqual([{ does: "ordinary" }, { does: "ordinary" }]);
    });

    it("WITHOUT A CAUSE IN ITS ADDRESS the dock's round goes by the frame's notes as any arrival does, and still steps round the guard", async () => {
        const kept = tab();
        asksByItself(kept, "alice", KEY);
        noteKeyMissing("alice");
        const noted = await arrive({ address: "app=home&path=%2F&refresh=1&asked=1", tab: kept, recorded: "alice", key: KEY });
        const bare = await arrive({ address: "app=home&path=%2F&refresh=1&asked=1", tab: kept, recorded: "alice", key: KEY });
        expect([noted.does, bare.does]).toEqual([{ does: "passkey", account: "alice" }, { does: "ordinary" }]);
    });
});

describe("ONLY THE DOCK'S ROUND STEPS ROUND THE GUARD: for any other app `asked=1` is an arrival like any other", () => {
    it("a round is the dock's where the address says `asked=1` AND the app is the dock; nothing else is one", () => {
        const dock = (address: string) => {
            const query = new URLSearchParams(address);
            return isDockRound(query, query.get("app") ?? "");
        };
        expect(["app=home&asked=1", "app=home&asked=1&refresh=1&why=no-key", "app=tokens&asked=1", "app=home", "app=home&asked=true", "app=home&quiet=1", "asked=1", "app=homes&asked=1"].map(dock)).toEqual([true, true, false, false, false, false, false, false]);
    });

    it("an app's own `asked=1` address with the same key marked is NOT asked again: the guard holds", async () => {
        const kept = tab();
        asksByItself(kept, "alice", KEY);
        noteKeyMissing("alice");
        expect((await arrive({ address: "app=tokens&path=%2F&refresh=1&asked=1&why=no-key", tab: kept, recorded: "alice", key: KEY })).does).toEqual({ does: "says", account: "alice" });
    });

    it("an app's own address that says a cause is about no key without a note of the frame's: the cause is read for the dock alone, and the account is never the record's there", async () => {
        const asked = await arrive({ address: "app=tokens&path=%2F&refresh=1&asked=1&why=no-key", tab: tab(), recorded: "alice", key: KEY });
        const locked = await arrive({ address: "app=tokens&path=%2F&refresh=1&asked=1&why=locked", tab: tab(), recorded: "alice", key: KEY });
        expect([asked.does, locked.does]).toEqual([{ does: "ordinary" }, { does: "ordinary" }]);
    });

    it("the cause is one of the dock's two words, as written; anything else is none", () => {
        const why = (said: string) => whyOf(new URLSearchParams(said));
        expect(["why=locked", "why=no-key", "why=replaced", "why=Locked", "why=", "", "why=no-key&why=locked", "why=locked%20"].map(why)).toEqual(["locked", "no-key", undefined, undefined, undefined, undefined, "no-key", undefined]);
    });
});

describe("AN ARRIVAL NOBODY PRESSED FOR: the road is chosen by the frame's notes of the last minute", () => {
    it("a locked vault: the vault's unlock page, and the note is taken", async () => {
        noteVaultLocked("alice");
        const first = await arrive({ address: BY_APP, tab: tab(), key: KEY });
        const second = await arrive({ address: BY_APP, tab: tab(), key: KEY });
        expect([first.does, second.does]).toEqual([{ does: "unlock", account: "alice" }, { does: "ordinary" }]);
    });

    it("a key that is missing: the network is asked for the account's key, the passkey is asked for, and the tab keeps that key", async () => {
        const kept = tab();
        noteKeyMissing("alice");
        const first = await arrive({ address: BY_APP, tab: kept, key: ACTIVE_REPLACED });
        expect([first.does, first.asked, markOf(kept, "alice")]).toEqual([{ does: "passkey", account: "alice" }, ["alice"], ACTIVE_REPLACED]);
    });

    it("THE SAME KEY / ANOTHER KEY: asked by itself once for the key; again once the key was replaced; then not again for that one", async () => {
        const kept = tab();
        const did: unknown[] = [];
        for (const key of [KEY, KEY, ACTIVE_REPLACED, ACTIVE_REPLACED, OWNER_REPLACED]) {
            noteKeyMissing("alice");
            did.push((await arrive({ address: BY_APP, tab: kept, key })).does.does);
        }
        expect(did).toEqual(["passkey", "says", "passkey", "says", "passkey"]);
    });

    it("THE NETWORK CANNOT BE ASKED, or has no key record of the account: not asked by itself; the page says so, and nothing is written", async () => {
        const kept = tab();
        noteKeyMissing("alice");
        const down = await arrive({ address: BY_APP, tab: kept, key: "down" });
        noteKeyMissing("alice");
        const none = await arrive({ address: BY_APP, tab: kept });
        expect([down.does, none.does, markOf(kept, "alice")]).toEqual([{ does: "says", account: "alice" }, { does: "says", account: "alice" }, undefined]);
    });

    it("BOTH NOTES: the locked vault first, and the other note stays for the arrival that follows", async () => {
        noteVaultLocked("alice");
        noteKeyMissing("alice");
        const first = await arrive({ address: BY_APP, tab: tab(), key: KEY });
        expect([first.does, takeKeyMissing()]).toEqual([{ does: "unlock", account: "alice" }, "alice"]);
    });

    it("A NOTE OLDER THAN A MINUTE chooses no road: it is dropped, nothing of a key is done, and the tab keeps no mark", async () => {
        const kept = tab();
        noteVaultLocked("alice");
        noteKeyMissing("alice");
        vi.setSystemTime(T0 + MINUTE);
        const stale = await arrive({ address: BY_APP, tab: kept, key: KEY });
        expect([stale.does, stale.asked, markOf(kept, "alice"), takeVaultLocked(true), takeKeyMissing(true)]).toEqual([{ does: "ordinary" }, [], undefined, undefined, undefined]);
    });

    it("A NOTE THAT NAMES NO ACCOUNT chooses no road, of either cause", async () => {
        noteKeyMissing("Not A Name");
        const missing = await arrive({ address: BY_APP, tab: tab(), key: KEY });
        noteVaultLocked("Not A Name");
        const locked = await arrive({ address: BY_APP, tab: tab(), key: KEY });
        // FAULT (a missing key's note taken for an account whatever it names): red here, at the first.
        // FAULT (a locked vault's note taken for an account whatever it names): red here, at the second.
        expect([missing.does, locked.does]).toEqual([{ does: "ordinary" }, { does: "ordinary" }]);
    });
});

describe("THE APP'S PAGES KEEP THE VAULT'S STORAGE APART: `no key` there takes no passkey of this page's asking", () => {
    it("without a request of the vault's frame there: to the app's entering page for one; with one: the round goes on and the keys are placed on the way", async () => {
        const kept = tab();
        noteKeyMissing("alice");
        const without = await arrive({ address: BY_APP, tab: kept, key: KEY, apart: true });
        noteKeyMissing("alice");
        const withOne = await arrive({ address: `${BY_APP}&enter=rq.1`, tab: kept, key: KEY, apart: true });
        expect([without.does, withOne.does]).toEqual([{ does: "enter-anew" }, { does: "placing" }]);
    });

    it("the mark is not touched and the network is not asked: nothing was asked for by this page", async () => {
        const kept = tab();
        noteKeyMissing("alice");
        const placed = await arrive({ address: `${BY_APP}&enter=rq.1`, tab: kept, key: KEY, apart: true });
        expect([placed.asked, markOf(kept, "alice")]).toEqual([[], undefined]);
    });

    it("the dock's round the same way, with the vault's request it carries", async () => {
        const placed = await arrive({ address: `${DOCK_NO_KEY}&enter=rq.1`, tab: tab(), recorded: "alice", apart: true });
        const anew = await arrive({ address: DOCK_NO_KEY, tab: tab(), recorded: "alice", apart: true });
        expect([placed.does, anew.does]).toEqual([{ does: "placing" }, { does: "enter-anew" }]);
    });

    it("a locked vault is unlocked on the vault's own page whether or not storage is kept apart", async () => {
        noteVaultLocked("alice");
        expect((await arrive({ address: BY_APP, tab: tab(), apart: true })).does).toEqual({ does: "unlock", account: "alice" });
    });
});

describe("THE PAGE'S OWN RETRY of a login that failed (`retry`)", () => {
    const facts = (kept: Tab, change: Partial<Parameters<typeof retry>[0]> = {}) => {
        const asked: string[] = [];
        const now = { wantOfKey: true, opened: false, dock: false, tab: kept, account: "alice", keyNow: async (account: string) => (asked.push(account), KEY as KeyNow | undefined), ...change };
        return { now, asked };
    };

    it("a login that failed for anything but the want of the key is the caller's to say", async () => {
        const kept = tab();
        const { now, asked } = facts(kept, { wantOfKey: false });
        expect([await retry(now), asked, markOf(kept, "alice")]).toEqual(["caller", [], undefined]);
    });

    it("THE PASSKEY OPENED THE ACCOUNT IN THIS DOCUMENT and the login still found no key: not asked for again, in the dock's round or any other; the caller's to say", async () => {
        const kept = tab();
        const { now, asked } = facts(kept, { opened: true });
        expect([await retry(now), await retry({ ...now, dock: true }), asked, markOf(kept, "alice")]).toEqual(["caller", "caller", [], undefined]);
    });

    it("by itself: asked once for the key, then the page says so; asked again once the key was replaced", async () => {
        const kept = tab();
        const { now } = facts(kept);
        const replaced = { ...now, keyNow: async () => ACTIVE_REPLACED };
        expect([await retry(now), await retry(now), await retry(replaced), await retry(replaced)]).toEqual(["passkey", "says", "passkey", "says"]);
    });

    it("by itself, where the network cannot be asked: the page says so, and nothing is written", async () => {
        const kept = tab();
        const { now } = facts(kept, {
            keyNow: async () => {
                throw new Error("the node did not answer");
            },
        });
        expect([await retry(now), markOf(kept, "alice")]).toEqual(["says", undefined]);
    });

    it("IN THE DOCK'S ROUND: asked whatever the tab keeps; the network is not asked and the mark is as it was", async () => {
        const [marked, none] = [tab(), tab()];
        asksByItself(marked, "alice", KEY);
        const [again, first] = [facts(marked, { dock: true }), facts(none, { dock: true })];
        expect([await retry(again.now), await retry(first.now), again.asked, first.asked, markOf(marked, "alice"), markOf(none, "alice")]).toEqual(["passkey", "passkey", [], [], KEY, undefined]);
    });
});

describe("R1: what an arrival with `refresh=1` that is about no key comes to", () => {
    it("THE SENTENCE ABOUT STORAGE KEPT APART IS SAID ONLY WHERE IT IS KEPT APART; where it is shared nothing is said and the visit goes on", () => {
        expect([refreshed(true, true), refreshed(true, false)]).toEqual(["goes-on", "kept-apart"]);
    });

    it("this page's own session is not honoured: the first screen, whatever the storage", () => {
        expect([refreshed(false, true), refreshed(false, false)]).toEqual(["first-screen", "first-screen"]);
    });
});

describe("WHERE THE PAGE DOES NOT ASK BY ITSELF, it says so", () => {
    it("in the words of the dock's note, naming the account, with ONE press", () => {
        expect(noKeyWords("alice", "passkey")).toEqual({ said: "This device has no key for alice.", press: "Use your passkey" });
    });
    // (gofractally/psibase#3310: an account that signs in on this browser with its secret key is never asked for a
    // passkey, and the press asks for the key.)
    it("AN ACCOUNT THAT SIGNS IN HERE WITH ITS SECRET KEY: the press names the key, and nothing of a passkey", () => {
        expect(noKeyWords("alice", "key")).toEqual({ said: "This device has no key for alice.", press: "Use your secret key" });
    });
    it("an account of which this browser does not know how it signs in: the passkey, as ever", () => {
        expect(noKeyWords("alice", "unknown")).toEqual({ said: "This device has no key for alice.", press: "Use your passkey" });
    });
    // (gofractally/psibase#3409: the press opens the form for its key file, main.ts `toKeyFile`, and says so.)
    it("AN ACCOUNT WHOSE KEY WAS BROUGHT IN FROM A KEY FILE: the press names the key file; the sentence above it is the same", () => {
        expect(noKeyWords("alice", "key-file")).toEqual({ said: "This device has no key for alice.", press: "Use your key file" });
    });
});

describe("THE FRAME'S NOTES (vault-locked.ts): taken once, young or at any age", () => {
    const NOTES = [
        ["a locked vault", noteVaultLocked, takeVaultLocked],
        ["a key that is missing", noteKeyMissing, takeKeyMissing],
    ] as const;
    for (const [what, note, take] of NOTES) {
        it(`${what}: within the minute it names the account, once`, () => {
            note("alice");
            vi.setSystemTime(T0 + MINUTE - 1);
            expect([take(), take(), take(true)]).toEqual(["alice", undefined, undefined]);
        });

        it(`${what}: a minute old it names nobody, and is gone all the same`, () => {
            note("alice");
            vi.setSystemTime(T0 + MINUTE);
            expect([take(), take(true)]).toEqual([undefined, undefined]);
        });

        it(`${what}: asked at any age it names the account however old, once`, () => {
            note("alice");
            vi.setSystemTime(T0 + 24 * 60 * MINUTE);
            expect([take(true), take(true)]).toEqual(["alice", undefined]);
        });
    }
});
