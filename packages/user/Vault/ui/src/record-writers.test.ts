// @vitest-environment node
// EVERY WRITER OF A VAULT'S RECORD READS IT AND WRITES IT IN ONE TRANSACTION (gofractally/psibase#3462; store.ts
// `update`), AND AN UNLOCK THAT BEGAN BEFORE A LOCK DOES NOT LAND AFTER IT.
//
// Each writer read the record in one transaction and wrote it back in another, with the whole record as it had read
// it. Whatever another tab wrote between the two was lost: a lock (the vault was open again, with the cache the
// writer had read), a passkey's wrapper, a sub-seed. And nothing told an unlock that a lock had come since it began:
// a sign-out's lock of a vault that was locked already wrote nothing at all.
//
// THE STORE IS THE REAL ONE over the stand-in the vault's tests share (browser.testkit.ts), which runs the
// transactions over the vault's records one at a time. WHAT ANOTHER TAB DOES BETWEEN TWO STEPS is started as the
// record is about to be read for the n-th time (`asItIsRead`), for EVERY read the step under test makes: it then has
// its turn right after that read, before whatever the step does next.
//
// A RECORD KEPT BESIDE THE VAULTS has the same one way where its write depends on what is under its id (store.ts
// `changeRecord`): the last section. What the key store writes by it is held in kept-key-record.test.ts.
import { bytesToHex, randomBytes } from "@noble/hashes/utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { fakeIndexedDBOver, fakeJar } from "./browser.testkit";
import { ERASABLE, IMPORTED } from "./core";
import { accountNumber, stateKey } from "./derive";
import { exportedKeyPem, rootOfSeed, seedOf, vaultSecretOf, vaultWrapKey } from "./passkey/account-keys";
import type { VaultRecord, Wrapper } from "./store";
import { type OpenedHow, openVault } from "./vault.testkit";

const CHAIN = new Uint8Array(32).fill(7);
const ID = `${bytesToHex(CHAIN)}:alice`;
/** What an unlock that began before a lock ends with. */
const LOCKED_MEANWHILE = "The vault was locked while it was being opened. Use the passkey again.";
/** A phrase the vault takes in (the standard's first test phrase). */
const PHRASE = "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about";

/** The vault's rows, as its storage keeps them. */
let rows: Map<string, unknown>;
/** Told the id of each of the vault's rows as it is about to be read. */
let reads: ((id: string) => void) | undefined;
/** What is done right after what a passkey unlocked was read from where it is held (the tests of `pk/adopt` and `pk/open-vault`). */
let afterTake: (() => Promise<unknown>) | undefined;
let session: typeof import("./session");
let store: typeof import("./store");
let keystore: typeof import("./keystore");
let ops: typeof import("./passkey/ops");
let passkeys: typeof import("./passkey/passkey");
let held: typeof import("./passkey/held");

beforeEach(async () => {
    vi.resetModules();
    rows = new Map();
    reads = undefined;
    afterTake = undefined;
    vi.stubGlobal(
        "indexedDB",
        fakeIndexedDBOver(rows, (id) => reads?.(id)),
    );
    // (The vault's own page: its window is the top one.)
    const window: Record<string, unknown> = {};
    window.top = window;
    vi.stubGlobal("window", window);
    vi.stubGlobal("document", fakeJar().document());
    vi.stubGlobal("fetch", async (url: string) => (url === "/common/chainid" ? new Response(JSON.stringify(bytesToHex(CHAIN))) : new Response("", { status: 404 })));
    // (What a passkey unlocked is read from where it is held as ever; `afterTake` then has its turn.)
    vi.doMock("./passkey/held", async () => {
        const real = await vi.importActual<typeof import("./passkey/held")>("./passkey/held");
        return {
            ...real,
            take: async (handle: string) => {
                const kept = await real.take(handle);
                await afterTake?.();
                return kept;
            },
        };
    });
    session = await import("./session");
    store = await import("./store");
    keystore = await import("./keystore");
    ops = await import("./passkey/ops");
    passkeys = await import("./passkey/passkey");
    held = await import("./passkey/held");
});
afterEach(() => {
    vi.doUnmock("./passkey/held");
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
});

/** What a passkey makes for alice: her vault's wrap key and P, as passkey/ops.ts `openVaultWith` makes them. */
const passkey = (secret: number) => {
    const root = rootOfSeed(CHAIN, seedOf(CHAIN, new Uint8Array(32).fill(secret)));
    const n = accountNumber("alice");
    return { key: vaultWrapKey(CHAIN, root, n), p: vaultSecretOf(CHAIN, root, n), credentialId: new Uint8Array(16).fill(secret) };
};
/** The passkey alice's vault is made with, and one she was given later. */
const OWN = 0x2a;
const LATER = 0x2b;
/** What a use of the passkey `secret` unlocks, as the vault's pages have it after the passkey's answer. */
const used = (secret: number) => passkeys.unlockWith({ credentialId: new Uint8Array(16).fill(secret), secret: new Uint8Array(32).fill(secret), secretIs: "answer" });

const record = () => rows.get(ID) as VaultRecord | undefined;
/** Whether alice's vault is open here, asked as its pages ask. */
const isOpen = async () => {
    const v = await store.recall(ID);
    v?.fill(0);
    return v !== undefined;
};
/** How `run` ended: what it answered, or the words it failed with. */
const ending = (run: Promise<unknown>): Promise<unknown> =>
    run.then(
        (answered) => answered,
        (e: unknown) => (e instanceof Error ? e.message : String(e)),
    );
/** The vault's lock count as its storage keeps it (none: 0): what an unlock reads where it begins. */
const locks = () => record()?.locks ?? 0;
/**
 * ALICE'S VAULT IS OPENED WITH WHAT THE PASSKEY `k` MADE, through the door the vault's tests share (vault.testkit.ts):
 * held to the count as the storage keeps it now unless the test read one itself, and stamped with the epoch 1 unless
 * the test names another. (The count is read from the rows here and not through the store: the reads the tests below
 * count are the opening's own.)
 */
const throughDoor = (k: ReturnType<typeof passkey>, how: OpenedHow = {}) => openVault(session, store, "alice", k.key, k.credentialId, { begun: { locks: locks() }, ...how });

/** `other` is started, and not waited for, as alice's record is about to be read for the `nth` time from now. How `other` ended, once it has. */
const asItIsRead = (nth: number, other: () => Promise<unknown>) => {
    let seen = 0;
    let started: Promise<unknown> | undefined;
    reads = (id) => {
        if (id === ID && ++seen === nth) started = ending(other());
    };
    return async () => {
        const ended = await started;
        reads = undefined;
        return ended;
    };
};
/** How often `step` reads alice's record, on a vault that `fresh` has just set up. */
const readsOf = async (fresh: () => Promise<unknown>, step: () => Promise<unknown>): Promise<number> => {
    await fresh();
    let seen = 0;
    reads = (id) => void (id === ID && ++seen);
    await ending(step());
    reads = undefined;
    return seen;
};

/** A wrapper as the store keeps one (the store does not open it). */
const wrapper = (n: number): Wrapper => ({ credentialId: new Uint8Array(16).fill(n), nonce: new Uint8Array(12).fill(n), wrapped: new Uint8Array(48).fill(n) });
/** The check value of the secret that the passkey `secret` makes for alice's vault, made by what the vault's making makes it with (store.ts `sealCheck`). */
const checkOf = (secret: number) => store.sealCheck(ID, stateKey(passkey(secret).p, { chainId: CHAIN, account: "alice" }));

/**
 * ALICE'S VAULT AS A SIGN-UP LEAVES IT, in storage that is emptied first: made for a new account (so not yet the
 * account's own), open, the passkey just used for the vault's page, its V not from the passkey. Every writer below
 * but the one that writes the state has something of its own to write to it.
 */
const signedUp = async () => {
    reads = undefined;
    rows.clear();
    const k = passkey(OWN);
    await throughDoor(k, { fresh: true, forNewAccount: true });
};
/**
 * THE SAME VAULT WHERE IT IS THE ACCOUNT'S OWN (made by an opening that is not for a new account): what a writer of
 * the STATE writes to. A record that carries the mark of a new account's making is written no state (store.ts
 * `editContents`; its own rows are at the end of this file).
 */
const ownVault = async () => {
    reads = undefined;
    rows.clear();
    const k = passkey(OWN);
    // (Found to be the account's: where no vault is kept, one is made.)
    await throughDoor(k, { fresh: true, foundOwn: true });
};
/**
 * What was written to alice's record since `theirs` was put there. Nothing: it is the very row (the storage copies a
 * row as it is written, so any write leaves another). Else the names of what differs.
 */
const writtenTo = (theirs: VaultRecord): string => {
    const now = record()!;
    if (now === theirs) return "nothing";
    const bytes = (value: unknown) => JSON.stringify(value, (_, v: unknown) => (v instanceof ArrayBuffer ? [...new Uint8Array(v)] : v instanceof Uint8Array ? [...v] : v));
    const differs = [...new Set([...Object.keys(now), ...Object.keys(theirs)])].filter((name) => bytes(now[name as keyof VaultRecord]) !== bytes(theirs[name as keyof VaultRecord]));
    return differs.sort().join(", ") || "the same again";
};

/**
 * One writer of the record: what it does, and whether its write is in the record. (Those of an unlock are held to the
 * count of the vault as `signedUp` and `ownVault` leave it: never locked, 0.)
 */
interface Writer {
    name: string;
    run: () => Promise<unknown>;
    landed: (r: VaultRecord) => boolean;
    /**
     * How many of its reads of the record come BEFORE the transaction that writes, in a writer that holds its write to
     * the vault's count: a lock at one of those came before the write, which is then refused in words.
     */
    readsBeforeItsWrite?: number;
}
const WRITERS: Writer[] = [
    { name: "a passkey's wrapper is added (`addWrapper`)", run: () => store.addWrapper(ID, wrapper(LATER), 0), landed: (r) => r.wrappers.length === 2 },
    { name: "what opened the vault is noted (`noteOpenedBy`)", run: () => store.noteOpenedBy(ID, true, 0), landed: (r) => r.byKey === true },
    {
        name: "P is kept beside V (`keepPortable`)",
        run: () => store.keepPortable(ID, new Uint8Array(32).fill(3), new Uint8Array(32).fill(4), 0),
        landed: (r) => r.portable !== undefined,
        // (It looks whether there is anything to keep, seals P, and then writes: the sealing takes longer than a lock does.)
        readsBeforeItsWrite: 1,
    },
    { name: "the vault is made the account's own (`confirm`)", run: () => store.confirm(ID, 0), landed: (r) => r.provisional === undefined },
    { name: "a sub-seed is made in the state (`createErasable`)", run: () => session.createErasable("alice", "notes", `${ERASABLE}one`), landed: (r) => r.state !== undefined },
    { name: "the passkey's freshness is spent (`takeProved`)", run: () => store.takeProved(ID), landed: (r) => r.proved === undefined },
];
/** The writer of the state, and the writer that takes off the mark of a new account's making. */
const writesState = (w: Writer) => /`createErasable`/.test(w.name);
const takesMarkOff = (w: Writer) => /`confirm`/.test(w.name);
/** The vault these writers each have something to write to: the account's own where one of them writes the state, else the one a sign-up leaves. */
const vaultFor = (...writers: Writer[]) => (writers.some(writesState) ? ownVault : signedUp);

describe("TWO WRITERS OF ONE RECORD LOSE NEITHER WRITE: the second is started as the first reads the record, at each of the first's reads", () => {
    for (const first of WRITERS)
        // (The state's writer and the one that takes the mark off are not a pair of this table: a state is written
        // only once the mark is gone, so the two do not both land at every read. Their own rows are at the end of
        // this file.)
        for (const second of WRITERS.filter((w) => w !== first && !(writesState(first) && takesMarkOff(w)) && !(takesMarkOff(first) && writesState(w))))
            it(`${first.name}, and meanwhile ${second.name}: both are in the record`, async () => {
                const said: unknown[] = [];
                const vault = vaultFor(first, second);
                const n = await readsOf(vault, first.run);
                expect(n).toBeGreaterThan(0);
                for (let nth = 1; nth <= n; ++nth) {
                    await vault();
                    const other = asItIsRead(nth, second.run);
                    await ending(first.run());
                    await other();
                    said.push({ nth, first: first.landed(record()!), second: second.landed(record()!) });
                }
                expect(said).toEqual(said.map((_, i) => ({ nth: i + 1, first: true, second: true })));
            });

    it("THE WRAPPER'S CASE: two passkeys are each given a wrapper in the same moment, and the vault keeps both beside its own", async () => {
        await signedUp();
        const other = asItIsRead(1, () => store.addWrapper(ID, wrapper(0x2c), 0));
        await store.addWrapper(ID, wrapper(LATER), 0);
        await other();
        expect(record()!.wrappers.map((w) => w.credentialId[0]).sort()).toEqual([OWN, LATER, 0x2c]);
    });

    /** The names of the sub-seeds alice's state holds. */
    const subSeeds = async () => {
        const v = (await store.recall(ID))!;
        const contents = await store.readContents(ID, stateKey(v, { chainId: CHAIN, account: "alice" }));
        return Object.keys(contents.erasable ?? {}).sort();
    };

    it("TWO SUB-SEEDS MADE IN THE SAME MOMENT, at each read of the first's making: the state holds both (the later change is made on the state that is really there)", async () => {
        const make = (name: string) => () => session.createErasable("alice", "notes", `${ERASABLE}${name}`);
        const said: unknown[] = [];
        const n = await readsOf(ownVault, make("one"));
        for (let nth = 1; nth <= n; ++nth) {
            await ownVault();
            const other = asItIsRead(nth, make("two"));
            const first = await ending(make("one")());
            said.push({ nth, first, second: await other(), held: await subSeeds() });
        }
        expect(said).toEqual(said.map((_, i) => ({ nth: i + 1, first: undefined, second: undefined, held: [`notes\n${ERASABLE}one`, `notes\n${ERASABLE}two`] })));
    });

    it("THE SAME SUB-SEED ASKED FOR TWICE IN THE SAME MOMENT: it is made ONCE, and the other is told that it exists; its bytes are not made anew under the one who was answered", async () => {
        const make = () => session.createErasable("alice", "notes", `${ERASABLE}one`);
        const said: unknown[] = [];
        const n = await readsOf(ownVault, make);
        for (let nth = 1; nth <= n; ++nth) {
            await ownVault();
            const other = asItIsRead(nth, make);
            const ended = [await ending(make()), await other()].map((e) => e ?? "made").sort();
            said.push({ nth, ended, held: await subSeeds() });
        }
        expect(said).toEqual(said.map((_, i) => ({ nth: i + 1, ended: ["That sub-seed exists already.", "made"], held: [`notes\n${ERASABLE}one`] })));
    });

    it("TWO MAKINGS OF ONE VAULT IN THE SAME MOMENT, the second started at each read the first makes of the record: ONE makes it and the other is told there is one, and the vault keeps the wrapper of the one that made it (it is not made twice, the later over the earlier)", async () => {
        const THERE = "This account already has a vault in this browser.";
        const k = passkey(OWN);
        const empty = async () => {
            reads = undefined;
            rows.clear();
        };
        const make = () => throughDoor(k, { foundOwn: true });
        const check = await checkOf(0x2c);
        const said: unknown[] = [];
        const n = await readsOf(empty, make);
        expect(n).toBeGreaterThan(1);
        for (let nth = 1; nth <= n; ++nth) {
            await empty();
            const other = asItIsRead(nth, () => store.create(ID, wrapper(0x2c), check));
            const first = await ending(make());
            const second = await other();
            // (Which of the two was answered that it made the vault, and whose wrapper the vault keeps.)
            said.push({ nth, told: [first, second].filter((ended) => ended === THERE).length, made: first === "created" ? OWN : 0x2c, kept: record()!.wrappers.map((w) => w.credentialId[0]) });
        }
        expect(said).toEqual(said.map((s, i) => ({ nth: i + 1, told: 1, made: (s as { made: number }).made, kept: [(s as { made: number }).made] })));
        // (And both ways round were seen: the second made it where it came before the first's making, and not after.)
        expect(new Set(said.map((s) => (s as { made: number }).made))).toEqual(new Set([OWN, 0x2c]));
    });
});

describe("A LOCK THAT LANDS WHILE A WRITER IS AT WORK LEAVES THE VAULT LOCKED, and the writer's write is not lost: the lock is started as the writer reads the record, at each of its reads", () => {
    for (const writer of WRITERS)
        it(`${writer.name}, and meanwhile the account is signed out (the lock a sign-out makes): the vault is locked, and the write is in the record${writer.readsBeforeItsWrite ? "; where the lock came before the transaction that writes, the write is refused with the sentence a lock has, and nothing of it is in the record" : ""}`, async () => {
            const said: unknown[] = [];
            const vault = vaultFor(writer);
            const n = await readsOf(vault, writer.run);
            expect(n).toBeGreaterThan(writer.readsBeforeItsWrite ?? 0);
            for (let nth = 1; nth <= n; ++nth) {
                await vault();
                const lock = asItIsRead(nth, () => store.lock(ID, false));
                const ended = await ending(writer.run());
                await lock();
                said.push({ nth, open: await isOpen(), refused: ended === LOCKED_MEANWHILE, landed: writer.landed(record()!) });
            }
            expect(said).toEqual(
                said.map((_, i) => {
                    const lockedFirst = i < (writer.readsBeforeItsWrite ?? 0);
                    return { nth: i + 1, open: false, refused: lockedFirst, landed: !lockedFirst };
                }),
            );
        });

    // THE OTHER WAY ROUND: THE LOCK IS A WRITER TOO, and must not write back a record it read before another's write.
    // (For the two writers that write at once and need no open vault.) A writer that is started as the lock reads the
    // record comes AFTER the lock, which reads and writes in one transaction, and is held to the count the lock moved:
    // IT IS REFUSED IN WORDS. A lock that read in one transaction and wrote in another would let the writer land
    // between the two, answer that it was done, and then write the record back without it.
    for (const writer of WRITERS.filter((w) => /`(noteOpenedBy|confirm)`/.test(w.name)))
        it(`the account is signed out, and meanwhile ${writer.name} (started as the lock reads the record, at each of its reads): the vault is locked, and the write is refused with the sentence a lock has. It is not answered as done and then gone from the record`, async () => {
            const said: unknown[] = [];
            const n = await readsOf(signedUp, () => store.lock(ID, false));
            expect(n).toBeGreaterThan(0);
            for (let nth = 1; nth <= n; ++nth) {
                await signedUp();
                const other = asItIsRead(nth, writer.run);
                await store.lock(ID, false);
                said.push({ nth, ended: await other(), open: await isOpen(), landed: writer.landed(record()!) });
            }
            expect(said).toEqual(said.map((_, i) => ({ nth: i + 1, ended: LOCKED_MEANWHILE, open: false, landed: false })));
        });

    it("A PHRASE IS BROUGHT IN (`importPhrase`, which leaves the vault usable at once), and meanwhile the account is signed out: THE VAULT IS LOCKED whichever read the lock came at; the phrase is kept where the vault's secret was read before the lock, and where it was not the import says that the passkey is needed", async () => {
        const bring = () => session.importPhrase("alice", "notes", `${IMPORTED}one`, PHRASE);
        const said: unknown[] = [];
        const n = await readsOf(ownVault, bring);
        expect(n).toBeGreaterThan(2);
        for (let nth = 1; nth <= n; ++nth) {
            await ownVault();
            const lock = asItIsRead(nth, () => store.lock(ID, false));
            const ended = await ending(bring());
            await lock();
            // (Told, with the rest: the import either kept the phrase and said nothing, or kept nothing and said why.)
            said.push({ nth, open: await isOpen(), saidAndKept: `${ended === undefined ? "done" : ended}; ${record()!.state ? "kept" : "nothing kept"}` });
        }
        expect(said.map((s) => (s as { open: boolean }).open)).toEqual(said.map(() => false));
        expect(new Set(said.map((s) => (s as { saidAndKept: string }).saidAndKept))).toEqual(new Set(["done; kept", "Your passkey is needed for this.; nothing kept"]));
    });
});

describe("AN UNLOCK THAT BEGAN BEFORE A LOCK DOES NOT LAND AFTER IT: every lock raises the vault's count, and an unlock writes only where the count is the one it read as it began", () => {
    /** Alice's vault, made by her passkey (found to be hers), the account's own, and locked by a sign-out. */
    const lockedVault = async () => {
        reads = undefined;
        rows.clear();
        const k = passkey(OWN);
        await throughDoor(k, { derived: k.p, foundOwn: true });
        await store.lock(ID, false);
        expect(await isOpen()).toBe(false);
        return k;
    };

    it("A SIGN-OUT'S LOCK OF A VAULT THAT IS LOCKED ALREADY IS A LOCK TOO: V is not kept by an unlock that read the count before it (`remember`); the unlock fails in words and the vault stays locked. Begun after it, the unlock lands", async () => {
        await lockedVault();
        const begun = locks();
        await store.lock(ID, false);
        const ended = await ending(store.remember(ID, new Uint8Array(32).fill(9), begun, false, 1));
        expect({ ended, open: await isOpen() }).toEqual({ ended: LOCKED_MEANWHILE, open: false });
        expect(await ending(store.remember(ID, new Uint8Array(32).fill(9), locks(), false, 1))).toBeUndefined();
        expect(await isOpen()).toBe(true);
    });

    it("AN OPENING THAT IS HANDED WHAT WAS READ BEFORE THE PASSKEY WAS ASKED FOR (`openWith`): a lock since then, and the opening fails with the sentence and the vault stays locked; the passkey used again opens it", async () => {
        const k = await lockedVault();
        const begun = { locks: locks() };
        await store.lock(ID, false);
        const ended = await ending(throughDoor(k, { fresh: true, derived: k.p, begun }));
        expect({ ended, open: await isOpen(), proved: await store.isProved(ID) }).toEqual({ ended: LOCKED_MEANWHILE, open: false, proved: false });
        expect(await throughDoor(k, { fresh: true, derived: k.p, begun: { locks: locks() } })).toBe("unlocked");
        expect({ open: await isOpen(), proved: await store.isProved(ID) }).toEqual({ open: true, proved: true });
    });

    it("A LOCK AT ANY MOMENT OF AN OPENING WITH THE VAULT'S OWN PASSKEY (started at each read the opening makes of the record): the vault is locked afterwards, whatever the opening answered", async () => {
        const open = (k: ReturnType<typeof passkey>) => throughDoor(k, { fresh: true, derived: k.p });
        const said: unknown[] = [];
        const n = await readsOf(lockedVault, () => open(passkey(OWN)));
        expect(n).toBeGreaterThan(2);
        for (let nth = 1; nth <= n; ++nth) {
            const k = await lockedVault();
            const lock = asItIsRead(nth, () => store.lock(ID, false));
            await ending(open(k));
            await lock();
            said.push({ nth, open: await isOpen(), proved: await store.isProved(ID) });
        }
        expect(said).toEqual(said.map((_, i) => ({ nth: i + 1, open: false, proved: false })));
    });

    it("A LOCK AT ANY MOMENT OF AN OPEN VAULT'S TAKING A NEW PASSKEY (the account's passkey was replaced, and the new one found to be the account's; `openWith` wraps V for it): the vault is locked afterwards; and a lock that came before the wrapper was written leaves NO wrapper for the new passkey", async () => {
        /** Alice's vault, open, made by the passkey she had before. */
        const vaultOpen = async () => {
            const k = await lockedVault();
            await throughDoor(k, { derived: k.p });
            expect(await isOpen()).toBe(true);
        };
        const later = passkey(LATER);
        const take = () => throughDoor(later, { derived: later.p, foundOwn: true });
        const said: { nth: number; open: boolean; wrappers: number; ended: unknown }[] = [];
        const n = await readsOf(vaultOpen, take);
        expect(n).toBeGreaterThan(3);
        for (let nth = 1; nth <= n; ++nth) {
            await vaultOpen();
            const lock = asItIsRead(nth, () => store.lock(ID, false));
            const ended = await ending(take());
            await lock();
            said.push({ nth, open: await isOpen(), wrappers: record()!.wrappers.length, ended });
        }
        expect(said.map((s) => s.open)).toEqual(said.map(() => false));
        // (The opening's first two reads are its look at the record and its reading of V: a lock at either came before the wrapper.)
        expect(said.slice(0, 2).map((s) => ({ wrappers: s.wrappers, ended: s.ended }))).toEqual([
            { wrappers: 1, ended: "wrong-passkey" },
            { wrappers: 1, ended: LOCKED_MEANWHILE },
        ]);
        // (And with no lock at all the new passkey is given its wrapper, as before.)
        await vaultOpen();
        expect(await take()).toBe("unlocked");
        expect(record()!.wrappers.length).toBe(2);
    });

    it("A SIGN-UP'S VAULT THAT IS STARTED AGAIN (it was made for an account that never came to be, and a new sign-up of the name makes it anew): locked since the new sign-up's passkey was asked for, NOTHING IS MADE ANEW and the making fails with the sentence. Made anew, the vault's count goes on from the one it replaces: an unlock begun before a lock of that one does not land on the new one", async () => {
        const first = passkey(OWN);
        const again = passkey(LATER);
        /** A sign-up's vault as it is left where the sign-up was given up. */
        const leftBySignUp = async () => {
            reads = undefined;
            rows.clear();
            await throughDoor(first, { forNewAccount: true, startAgain: true, derived: first.p });
        };
        const signUpAgain = (begun?: { locks: number }) => throughDoor(again, { forNewAccount: true, startAgain: true, derived: again.p, ...(begun ? { begun } : {}) });
        const madeFor = () => record()!.wrappers.map((w) => w.credentialId[0]);

        await leftBySignUp();
        const begun = { locks: locks() };
        await store.lock(ID, false);
        expect({ ended: await ending(signUpAgain(begun)), madeFor: madeFor(), open: await isOpen() }).toEqual({ ended: LOCKED_MEANWHILE, madeFor: [OWN], open: false });

        await leftBySignUp();
        // (What an unlock in another tab read before the lock that follows.)
        const early = locks();
        await store.lock(ID, false);
        expect({ ended: await signUpAgain(), madeFor: madeFor() }).toEqual({ ended: "created", madeFor: [LATER] });
        // (The other tab's unlock would keep ITS secret for a vault that is another's now.)
        expect(await ending(store.remember(ID, new Uint8Array(32).fill(9), early, false, 1))).toBe(LOCKED_MEANWHILE);
    });
});

describe("A SIGN-UP THAT STARTS A VAULT AGAIN MOVES THE VAULT'S COUNT, AS A LOCK DOES (store.ts `create`): the vault it replaces is gone, and nothing that an unlock of THAT one still has to write lands on the new one", () => {
    /** Where the secret of the vault that was left is from: its passkey (P itself), or not (a vault from before a passkey made its vault's secret). */
    const LEFT = ["its secret is its passkey's own", "its secret is not its passkey's"] as const;
    /**
     * A SIGN-UP'S VAULT AS IT LIES WHERE THE SIGN-UP WAS GIVEN UP: made for an account that never came to be, locked
     * since, and with no check value yet (it was made before one was kept). An unlock of it with its own passkey has
     * every one of an unlock's writes to make.
     */
    const leftBySignUp = async (left: (typeof LEFT)[number]) => {
        reads = undefined;
        rows.clear();
        const k = passkey(OWN);
        await throughDoor(k, { forNewAccount: true, ...(left === LEFT[0] ? { derived: k.p } : {}) });
        await store.lock(ID, false);
        const { check: _none, ...lies } = record()!;
        rows.set(ID, lies);
    };
    /**
     * THE OLD UNLOCK, in another tab: that vault's own passkey is answered on the vault's own page. (Said to be the
     * account's secret key, typed in a passkey's place: what opened the vault is then a thing the opening has to note
     * on the record, as its other writes are things it has to keep. And said to be found the account's: the wrapper
     * that an open vault gives such a passkey is then one more write for the count to hold back.)
     */
    const oldUnlock = () => {
        const k = passkey(OWN);
        return throughDoor(k, { fresh: true, derived: k.p, byKey: true, foundOwn: true });
    };

    /** How far the new sign-up of the name has come when the old unlock reads the record. */
    const NEW = ["it has made the vault anew and written nothing more yet", "it is through: the vault is made anew and open"] as const;
    /**
     * THE RECORD OF THE NEW SIGN-UP, made by the store over the vault that was left (which is set up first, and is put
     * back here): kept to be put in that vault's place at a read of the old unlock, as the row the new sign-up wrote.
     *
     * (The first is made with no P handed: it is neither rooted nor keeps a P, and the old unlock's two writes that
     * keep P have something to write to it. A sign-up of today hands P and its vault is rooted as it is made: those
     * two writes leave such a record alone, whatever they hold themselves to.)
     */
    const theirsOver = async (done: (typeof NEW)[number]): Promise<VaultRecord> => {
        const left = record()!;
        const k = passkey(LATER);
        if (done === NEW[0]) await store.create(ID, wrapper(LATER), await checkOf(LATER), undefined, true, false, { locks: locks() });
        else await throughDoor(k, { forNewAccount: true, derived: k.p });
        const theirs = record()!;
        rows.set(ID, left);
        return theirs;
    };

    /** The steps of the store that an opening takes and that read the vault's record. */
    const STEPS = ["load", "recall", "addWrapper", "markRooted", "keepPortable", "keepCheck", "confirm", "noteOpenedBy", "remember"] as const;
    /** Which step of the store each read of alice's record belongs to while `run` runs: one name for each read, in order. */
    const readsBy = async (run: () => Promise<unknown>): Promise<string[]> => {
        const steps = store as unknown as Record<string, (...args: unknown[]) => unknown>;
        const by: string[] = [];
        let now = "";
        const noted = STEPS.map((step) => {
            const real = steps[step];
            return vi.spyOn(steps, step).mockImplementation((...args: unknown[]) => {
                now = step;
                return real(...args);
            });
        });
        reads = (id) => void (id === ID && by.push(now));
        await ending(run());
        reads = undefined;
        for (const spy of noted) spy.mockRestore();
        return by;
    };

    it("THE VAULT IS MADE ANEW BY A NEW SIGN-UP OF THE NAME RIGHT BEFORE EACH READ THE OLD UNLOCK MAKES OF THE RECORD (its first look, and the read inside each of its writes): THE OLD UNLOCK WRITES NOTHING TO THE NEW VAULT, which stays byte for byte the new sign-up's, and it ends with the sentence a lock has. Not the wrapper its passkey would be given of a new vault that is open, not P, not the check value, not the mark that the account came to be, not what opened it, and not the opening", async () => {
        const said: unknown[] = [];
        const expected: unknown[] = [];
        for (const left of LEFT) {
            await leftBySignUp(left);
            const by = await readsBy(oldUnlock);
            expect(by).toEqual(left === LEFT[0] ? ["load", "markRooted", "keepCheck", "confirm", "noteOpenedBy", "remember"] : ["load", "keepPortable", "keepPortable", "keepCheck", "confirm", "noteOpenedBy", "remember"]);
            for (const done of NEW)
                // (Before the old unlock's first look too. The new sign-up's vault carries the mark, and the old
                // unlock's passkey, which was found to be the account's, opens none of its wrappers: it would start
                // that vault again, and that making is held to the count it read on the old one, as its other writes
                // are.)
                for (let nth = 1; nth <= by.length; ++nth) {
                    await leftBySignUp(left);
                    const theirs = await theirsOver(done);
                    let seen = 0;
                    reads = (id) => {
                        if (id === ID && ++seen === nth) rows.set(ID, theirs);
                    };
                    const ended = await ending(oldUnlock());
                    reads = undefined;
                    const row = { left, done, before: `read ${nth}, of \`${by[nth - 1]}\`` };
                    said.push({ ...row, ended, written: writtenTo(theirs) });
                    expected.push({ ...row, ended: LOCKED_MEANWHILE, written: "nothing" });
                }
        }
        expect(said).toEqual(expected);
    });

    it("THE NEW SIGN-UP ITSELF GOES ON UNDER THE COUNT ITS MAKING WROTE: the count moved by one, its maker is told the new one, the vault has the check value of its new secret and is open with it. THE MARK THAT THE ACCOUNT CAME TO BE (the sign-up's page, once the account exists) lands where it is held to the count the maker was told, and not where it is held to the count from before the making, which is what the page of a sign-up whose vault was made anew by another still holds", async () => {
        await leftBySignUp(LEFT[0]);
        const was = locks();
        const k = passkey(LATER);
        const told: number[] = [];
        const ended = await throughDoor(k, { forNewAccount: true, derived: k.p, begun: { locks: was, made: (count) => void told.push(count) } });
        const made = record()!;
        const v = await store.recall(ID);
        expect({
            ended,
            moved: locks() - was,
            told,
            madeFor: made.wrappers.map((w) => w.credentialId[0]),
            checkOfItsSecret: await store.opensCheck(ID, stateKey(k.p, { chainId: CHAIN, account: "alice" }), made.check),
            openWithItsSecret: v !== undefined && bytesToHex(v) === bytesToHex(k.p),
        }).toEqual({ ended: "created", moved: 1, told: [was + 1], madeFor: [LATER], checkOfItsSecret: true, openWithItsSecret: true });
        expect([await ending(store.confirm(ID, was)), record()!.provisional]).toEqual([LOCKED_MEANWHILE, true]);
        expect([await ending(store.confirm(ID, told[0])), record()!.provisional]).toEqual([undefined, undefined]);
    });
});

describe("A VAULT THAT CARRIES THE MARK IS STARTED AGAIN BY A MAKING THAT ASKS FOR IT, AND BY NO OTHER (store.ts `create`; session.ts `openWith`): the opening of a passkey that was found to be the account's and opens none of its wrappers asks, and it is held to the vault's count as a sign-up's making is", () => {
    const THERE = "This account already has a vault in this browser.";
    /** A sign-up's vault as it is left where the sign-up was given up: made for an account that never came to be, open, the mark standing. */
    const leftBySignUp = async () => {
        reads = undefined;
        rows.clear();
        const k = passkey(OWN);
        await throughDoor(k, { forNewAccount: true, derived: k.p });
    };
    const madeFor = () => record()!.wrappers.map((w) => w.credentialId[0]);
    /** The account's own passkey at the door, found to be the account's by the key: it opens no wrapper of the vault that was left. */
    const ownPasskey = (how: OpenedHow = {}) => {
        const k = passkey(LATER);
        return throughDoor(k, { derived: k.p, foundOwn: true, ...how });
    };
    /** Whether alice's vault is open with the secret her own passkey makes by itself. */
    const openWithItsSecret = async () => {
        const v = await store.recall(ID);
        const its = v !== undefined && bytesToHex(v) === bytesToHex(passkey(LATER).p);
        v?.fill(0);
        return its;
    };

    it("THE STORE'S MAKING, OVER A RECORD THAT IS THERE. Asked to start the vault again, and not for a new account, over a record that carries the mark: taken; the new record has no mark, its one wrapper, and the count of the one it replaces and one more. Asked, over a record WITHOUT the mark: refused, and the record is the very row. NOT asked, and not for a new account, over a record that carries the mark: refused, and the record is the very row", async () => {
        const check = await checkOf(LATER);
        const make = (again?: boolean) => ending(store.create(ID, wrapper(LATER), check, undefined, false, false, { locks: locks() }, again));

        await leftBySignUp();
        const was = locks();
        expect({ ended: await make(true), mark: record()!.provisional, madeFor: madeFor(), count: locks() }).toEqual({ ended: was + 1, mark: undefined, madeFor: [LATER], count: was + 1 });

        await ownVault();
        const own = record()!;
        expect({ ended: await make(true), written: writtenTo(own) }).toEqual({ ended: THERE, written: "nothing" });

        await leftBySignUp();
        const left = record()!;
        expect({ ended: await make(), written: writtenTo(left) }).toEqual({ ended: THERE, written: "nothing" });
    });

    it("A FIRST MAKING THAT READ NO RECORD, AND A SIGN-UP OF THE NAME HAS MADE ITS VAULT BY THE TIME THAT MAKING WRITES: it did not ask to start a vault again, and is told there is one. The sign-up's record is byte for byte as that sign-up wrote it", async () => {
        await leftBySignUp();
        const theirs = record()!;
        rows.clear();
        // (The making's first read of the record is its look, which finds none; its second is inside the write that makes the vault.)
        let seen = 0;
        reads = (id) => {
            if (id === ID && ++seen === 2) rows.set(ID, theirs);
        };
        const ended = await ending(ownPasskey());
        reads = undefined;
        expect({ seen, ended, written: writtenTo(theirs) }).toEqual({ seen: 2, ended: THERE, written: "nothing" });
    });

    it("LOCKED SINCE THE PASSKEY WAS ASKED FOR, NOTHING IS STARTED AGAIN: the opening fails with the sentence a lock has, and the vault that was left is as the lock left it. STARTED AGAIN, the count goes on from the vault it replaces: it moved by one, the maker is told the new one, the vault has the check value of the passkey's own secret and is open with it, and carries no mark", async () => {
        await leftBySignUp();
        const begun = { locks: locks() };
        await store.lock(ID, false);
        const locked = record()!;
        expect({ ended: await ending(ownPasskey({ begun })), written: writtenTo(locked) }).toEqual({ ended: LOCKED_MEANWHILE, written: "nothing" });

        await leftBySignUp();
        await store.lock(ID, false);
        const was = locks();
        const told: number[] = [];
        const ended = await ownPasskey({ begun: { locks: was, made: (count) => void told.push(count) } });
        const made = record()!;
        expect({
            ended,
            moved: locks() - was,
            told,
            mark: made.provisional,
            madeFor: madeFor(),
            checkOfItsSecret: await store.opensCheck(ID, stateKey(passkey(LATER).p, { chainId: CHAIN, account: "alice" }), made.check),
            openWithItsSecret: await openWithItsSecret(),
        }).toEqual({ ended: "created", moved: 1, told: [was + 1], mark: undefined, madeFor: [LATER], checkOfItsSecret: true, openWithItsSecret: true });
    });

    it("WHAT IS HELD FROM A BACKUP FILE UNDER THE NAME IS NEITHER TAKEN NOR ENDED WHERE THE VAULT IS STARTED AGAIN: the new vault has the passkey's own secret and no state, and what was held is held still", async () => {
        await leftBySignUp();
        await store.lock(ID, false);
        await store.holdRestore(ID, new Uint8Array(32).fill(5), { nonce: new Uint8Array(12).fill(5), data: new Uint8Array(40).fill(5) });
        expect({ ended: await ownPasskey(), openWithItsSecret: await openWithItsSecret(), state: record()!.state, held: await store.holdsRestore(ID) }).toEqual({ ended: "created", openWithItsSecret: true, state: undefined, held: true });
    });
});

describe("A STATE SEALED UNDER A SECRET IS WRITTEN ONLY INTO THE RECORD OF THE VAULT THAT SECRET OPENS (store.ts `editContents`, the check value): the record under the name is ANOTHER VAULT'S at a read that a change to the state makes of it, as where the browser erased this site's storage and a sign-in made the account's vault again under another passkey", () => {
    /** How far the making of the vault again has come when the change reads the record. */
    const AGAIN = ["it is made again and nothing more is written yet", "it is made again and open"] as const;
    /**
     * THE RECORD OF THE VAULT MADE AGAIN, by the store where storage holds nothing of the first one (which is set up
     * before this, and is put back here): the account's own from its making, under the secret of another passkey, and
     * with the count of a vault that was never locked, as the first one's is. Kept to be put in the first one's place
     * at a read of the change, as the row that the other making wrote.
     *
     * NEITHER RECORD CARRIES THE MARK OF A NEW ACCOUNT'S MAKING: a record with the mark is written no state whatever
     * the secret (the rows at the end of this file). Here the count is the same in both and each is the account's
     * own: the check value alone tells the two vaults apart.
     */
    const madeAgain = async (done: (typeof AGAIN)[number]): Promise<VaultRecord> => {
        const first = record()!;
        const k = passkey(LATER);
        rows.delete(ID);
        if (done === AGAIN[0]) await store.create(ID, wrapper(LATER), await checkOf(LATER));
        else await throughDoor(k, { derived: k.p, foundOwn: true });
        const theirs = record()!;
        rows.set(ID, first);
        return theirs;
    };
    /** The sub-seeds the vault that is there holds, read with the secret of the vault made again; or that this secret does not open the state. */
    const heldByTheirs = async (): Promise<string> => {
        try {
            return Object.keys((await store.readContents(ID, stateKey(passkey(LATER).p, { chainId: CHAIN, account: "alice" }))).erasable ?? {}).join(", ") || "no sub-seed";
        } catch {
            return "ITS OWN SECRET DOES NOT OPEN ITS STATE";
        }
    };

    it("A CHANGE TO THE STATE OF AN OPEN VAULT (a sub-seed is made: `createErasable`), AND THE VAULT MADE AGAIN, OPEN, IS IN ITS PLACE RIGHT BEFORE EACH READ THE CHANGE MAKES OF THE RECORD: NOTHING SEALED UNDER THE SECRET OF THE VAULT THAT IS GONE IS WRITTEN TO THE NEW ONE, whose state its own secret opens afterwards. The change is the new vault's own where it read that vault's secret, is refused with the sentence a lock has where it read the first one's and had not written yet, and where it had written, what it wrote went with the vault that is gone", async () => {
        const at = `notes\n${ERASABLE}one`;
        const make = () => session.createErasable("alice", "notes", `${ERASABLE}one`);
        const OWN_CHANGE = `done; written to the new vault: revision, state; the new vault holds: ${at}`;
        const REFUSED = `${LOCKED_MEANWHILE}; written to the new vault: nothing; the new vault holds: no sub-seed`;
        const WENT_WITH_THE_OLD = "done; written to the new vault: nothing; the new vault holds: no sub-seed";
        const n = await readsOf(ownVault, make);
        expect(n).toBeGreaterThan(2);
        const said: { nth: number; what: string }[] = [];
        for (let nth = 1; nth <= n; ++nth) {
            await ownVault();
            const theirs = await madeAgain(AGAIN[1]);
            let seen = 0;
            reads = (id) => {
                if (id === ID && ++seen === nth) rows.set(ID, theirs);
            };
            const ended = await ending(make());
            reads = undefined;
            said.push({ nth, what: `${ended === undefined ? "done" : String(ended)}; written to the new vault: ${writtenTo(theirs)}; the new vault holds: ${await heldByTheirs()}` });
        }
        // (Each ending is one of the three, and nothing else.)
        expect(said.filter((s) => ![OWN_CHANGE, REFUSED, WENT_WITH_THE_OLD].includes(s.what))).toEqual([]);
        // (And each was seen: the vault made again before the change read any secret; between that reading and the write; after the write.)
        expect(new Set(said.map((s) => s.what))).toEqual(new Set([OWN_CHANGE, REFUSED, WENT_WITH_THE_OLD]));
    });

    /**
     * ALICE'S VAULT AS `ownVault` LEAVES IT, EXCEPT THAT ITS RECORD KEEPS NO CHECK VALUE: a record from before the making
     * wrote one, open, which no opening has given one since. The check value that was taken out of it.
     */
    const ownVaultNoCheck = async (): Promise<VaultRecord["check"]> => {
        await ownVault();
        const { check, ...lies } = record()!;
        rows.set(ID, lies);
        return check;
    };

    it("THE SAME CHANGE, WITH THE TWO RECORDS AS THEY CAN ALSO LIE: the first vault keeps no check value (its record is from before a making wrote one), or the vault is made again and nothing more is written yet (the record as the making's own write leaves it, not open), or both. NOTHING SEALED UNDER THE SECRET OF THE VAULT THAT IS GONE IS WRITTEN TO THE NEW ONE, at whichever read the new one is there: its record stays byte for byte as it was made, but where the change read that vault's own secret and is its own", async () => {
        const at = `notes\n${ERASABLE}one`;
        const make = () => session.createErasable("alice", "notes", `${ERASABLE}one`);
        /** Whether the record of the first vault keeps a check value. */
        const KEEPS = ["the first vault keeps its check value", "the first vault keeps no check value"] as const;
        const firstOpen = (keeps: (typeof KEEPS)[number]): Promise<unknown> => (keeps === KEEPS[0] ? ownVault() : ownVaultNoCheck());
        /** How many of the change's reads of the record come before its write is made: the one that reads the vault's secret, the one that reads the state, and the one inside the transaction that writes. */
        const UP_TO_ITS_WRITE = 3;
        const said: unknown[] = [];
        const expected: unknown[] = [];
        for (const keeps of KEEPS)
            for (const done of AGAIN) {
                // (Both records as a making that went through leaves them: the row above.)
                if (keeps === KEEPS[0] && done === AGAIN[1]) continue;
                const n = await readsOf(() => firstOpen(keeps), make);
                expect(n).toBeGreaterThan(UP_TO_ITS_WRITE);
                for (let nth = 1; nth <= n; ++nth) {
                    await firstOpen(keeps);
                    const theirs = await madeAgain(done);
                    let seen = 0;
                    reads = (id) => {
                        if (id === ID && ++seen === nth) rows.set(ID, theirs);
                    };
                    const ended = await ending(make());
                    reads = undefined;
                    const row = { keeps, done, nth };
                    said.push({ ...row, ended: ended === undefined ? "done" : ended, written: writtenTo(theirs), holds: await heldByTheirs() });
                    // (Made again before the change read any secret: it reads the new vault's, which is the new vault's
                    // own change where that vault is open, and where it is not yet there is no secret to read.)
                    if (nth === 1) expected.push(done === AGAIN[1] ? { ...row, ended: "done", written: "revision, state", holds: at } : { ...row, ended: "the vault is locked", written: "nothing", holds: "no sub-seed" });
                    else expected.push({ ...row, ended: nth <= UP_TO_ITS_WRITE ? LOCKED_MEANWHILE : "done", written: "nothing", holds: "no sub-seed" });
                }
            }
        expect(said).toEqual(expected);
    });

    it("A RECORD FROM BEFORE, WITH NO CHECK VALUE, IS GIVEN ONE BY ANOTHER TAB'S OPENING OF THE SAME VAULT right before each read that a change to its state makes of it (a sub-seed is made: `createErasable`). Where that came between the change's reading of the state and its write, THE CHANGE IS REFUSED ONCE with the sentence a lock has and nothing of it is written, and ASKED AGAIN IT IS MADE; at every other read it is made at once. The vault's own secret opens the state afterwards, and the sub-seed is in it", async () => {
        const at = `notes\n${ERASABLE}one`;
        const make = () => session.createErasable("alice", "notes", `${ERASABLE}one`);
        /** The sub-seeds alice's state holds, read with the secret of her vault, which is open. */
        const heldByOwn = async () => {
            const v = (await store.recall(ID))!;
            return Object.keys((await store.readContents(ID, stateKey(v, { chainId: CHAIN, account: "alice" }))).erasable ?? {});
        };
        /** Which of the change's reads of the record is the one inside the transaction that writes: after the one that reads the vault's secret and the one that reads the state. */
        const INSIDE_ITS_WRITE = 3;
        const n = await readsOf(ownVaultNoCheck, make);
        expect(n).toBeGreaterThan(INSIDE_ITS_WRITE);
        const said: unknown[] = [];
        for (let nth = 1; nth <= n; ++nth) {
            const check = await ownVaultNoCheck();
            let seen = 0;
            // (The other tab's write: the record as it is then, and the check value beside it.)
            reads = (id) => {
                if (id === ID && ++seen === nth) rows.set(ID, { ...record()!, check });
            };
            const first = await ending(make());
            reads = undefined;
            const written = record()!.state !== undefined;
            const again = first === undefined ? "not asked" : ((await ending(make())) ?? "done");
            said.push({ nth, first: first ?? "done", written, again, held: await heldByOwn() });
        }
        expect(said).toEqual(
            said.map((_, i) => (i + 1 === INSIDE_ITS_WRITE ? { nth: i + 1, first: LOCKED_MEANWHILE, written: false, again: "done", held: [at] } : { nth: i + 1, first: "done", written: true, again: "not asked", held: [at] })),
        );
    });
});

describe("THE UNLOCK BEGINS WHERE THE PERSON IS ASKED FOR THE PASSKEY (passkey/ops.ts `unlockBegins`; for the vault's passkey page `beginUnlock`, which it calls before it asks): what is read there is what the writes hold themselves to", () => {
    /**
     * AN UNLOCK OF ALICE'S VAULT, BEGUN: what it holds itself to is read here (`unlockBegins`, which is what
     * `beginUnlock` reads for the vault's passkey page), and `open` is the opening held to it, with what the passkey
     * unlocked (`openVaultWith`, which asks nobody whose the passkey is: it is told here that the passkey was found to
     * be hers, so where she has no vault one is made).
     */
    const unlockBegun = async () => {
        const begun = await ops.unlockBegins("alice");
        return { open: (kept: Awaited<ReturnType<typeof used>>, fresh: boolean) => ops.openVaultWith(kept, "alice", fresh, begun, false, false, false, true) };
    };
    /** Alice's vault made by her passkey (an unlock begun, then its opening), then locked by a sign-out of hers. */
    const vaultThenSignedOut = async () => {
        expect(await (await unlockBegun()).open(await used(OWN), false)).toBe("created");
        await keystore.signedOutHere("alice");
        expect(await isOpen()).toBe(false);
    };

    it("THE PASSKEY QUESTION IS OPEN AND THE ACCOUNT IS SIGNED OUT IN ANOTHER TAB, then the passkey is answered: the unlock fails with the sentence and the vault stays locked. Asked again, the passkey opens it", async () => {
        await vaultThenSignedOut();
        // (The record as the page is given it where its unlock begins, by which it names the passkey to ask for.)
        expect((await ops.beginUnlock("alice")).record?.id).toBe(ID);
        const opening = await unlockBegun();
        // (While the person looks at the passkey sheet.)
        await keystore.signedOutHere("alice");
        const ended = await ending(opening.open(await used(OWN), true));
        expect({ ended, open: await isOpen() }).toEqual({ ended: LOCKED_MEANWHILE, open: false });
        expect(await (await unlockBegun()).open(await used(OWN), true)).toBe("unlocked");
        expect(await isOpen()).toBe(true);
    });

    it("THE SAME ON THE PAGE'S OWN ROAD (`beginUnlock` where the passkey is asked for, its `openOwn` once it is answered): signed out in another tab meanwhile, the answer opens nothing and fails with the sentence, the vault stays locked, and the chain is not asked", async () => {
        await vaultThenSignedOut();
        const opening = await ops.beginUnlock("alice");
        // (While the person looks at the passkey sheet.)
        await keystore.signedOutHere("alice");
        let asked = 0;
        const ended = await ending(opening.openOwn(await used(OWN), true, async () => void ++asked));
        expect({ ended, asked, open: await isOpen() }).toEqual({ ended: LOCKED_MEANWHILE, asked: 0, open: false });
    });

    /** A key file's key is brought in for alice at the sign-in page (`pk/keep-brought`): a key of hers is kept here, and she has no vault. */
    const keyFileBroughtIn = (key = randomBytes(32)) => ops.passkeyOp({ op: "pk/keep-brought", account: "alice", privateKey: exportedKeyPem(key) });
    const keysKept = () => [...rows.keys()].filter((id) => id.startsWith("key:")).length;

    it("AN ACCOUNT THAT HAS A KEY HERE AND NO VAULT (signed in with a key file), the passkey question open, and it is signed out in another tab: NO VAULT IS MADE by the answer, which fails with the sentence. Also where its key was brought in again since. Not signed out, the vault is made; and a key brought in only AFTER the question does not stop the making", async () => {
        const said: unknown[] = [];
        for (const meanwhile of ["signed out", "signed out, and the key file brought in again", "nothing", "a key file brought in"] as const) {
            reads = undefined;
            rows.clear();
            const key = randomBytes(32);
            if (meanwhile !== "a key file brought in") await keyFileBroughtIn(key);
            const before = keysKept();
            expect((await ops.beginUnlock("alice")).record).toBeUndefined();
            const opening = await unlockBegun();
            if (meanwhile.startsWith("signed out")) await keystore.signedOutHere("alice");
            if (meanwhile.endsWith("brought in again") || meanwhile === "a key file brought in") await keyFileBroughtIn(key);
            const ended = await ending(opening.open(await used(OWN), true));
            said.push({ meanwhile, keysBefore: before, ended, vault: record() ? "made" : "none" });
        }
        expect(said).toEqual([
            { meanwhile: "signed out", keysBefore: 1, ended: LOCKED_MEANWHILE, vault: "none" },
            { meanwhile: "signed out, and the key file brought in again", keysBefore: 1, ended: LOCKED_MEANWHILE, vault: "none" },
            { meanwhile: "nothing", keysBefore: 1, ended: "created", vault: "made" },
            { meanwhile: "a key file brought in", keysBefore: 0, ended: "created", vault: "made" },
        ]);
    });
});

describe("WHERE THE PASSKEY WAS ANSWERED ON ANOTHER PAGE and what it unlocked is held (the sign-in page's `pk/adopt` and `pk/open-vault`): what the unlock holds itself to is read BEFORE what is held is read, so a lock that lands right after that reading is seen", () => {
    /** Alice's vault, made by her passkey, locked; and what a later use of that passkey unlocked, held under a handle. */
    const lockedAndHeld = async () => {
        const k = passkey(OWN);
        await throughDoor(k, { derived: k.p, foundOwn: true });
        await store.lock(ID, false);
        return held.hold(await used(OWN));
    };
    for (const op of ["pk/open-vault", "pk/adopt"] as const)
        it(`\`${op}\`: the vault's lock lands as soon as what the passkey unlocked was read; the opening fails with the sentence, the vault stays locked${op === "pk/adopt" ? ", and no signing key is kept for the account" : ""}. With no lock it opens`, async () => {
            const ask = (handle: string) => ops.passkeyOp({ op, handle, account: "alice", ...(op === "pk/adopt" ? { ownerSeq: "0", activeSeq: "0" } : {}) } as never);
            const handle = await lockedAndHeld();
            afterTake = () => store.lock(ID, false);
            const ended = await ending(ask(handle));
            afterTake = undefined;
            expect({ ended, open: await isOpen(), keys: [...rows.keys()].filter((id) => id.startsWith("key:")).length }).toEqual({ ended: LOCKED_MEANWHILE, open: false, keys: 0 });
            await ask(handle);
            expect(await isOpen()).toBe(true);
        });
});

describe("A STATE THAT ANOTHER WRITER KEEPS REPLACING (store.ts `editContents`): the change is made again on what is really there, a few times, and then fails in words with nothing written", () => {
    it("the state is another each time the change comes to write: the change fails in words, and the state is one of the other writer's two, never a mix", async () => {
        await ownVault();
        // Two states of alice's vault, each sealed as the vault seals one: the other writer's.
        await session.createErasable("alice", "notes", `${ERASABLE}one`);
        const one = record()!.state!;
        await session.createErasable("alice", "notes", `${ERASABLE}two`);
        const two = record()!.state!;
        const v = (await store.recall(ID))!;
        const key = stateKey(v, { chainId: CHAIN, account: "alice" });
        // (A change reads the record, seals, then reads it again inside its write: at every second read the other writer has been.)
        let seen = 0;
        let edits = 0;
        reads = (id) => {
            if (id === ID && ++seen % 2 === 0) rows.set(ID, { ...record()!, state: record()!.state === one ? two : one });
        };
        const ended = await ending(
            store.editContents(ID, key, (contents) => {
                ++edits;
                contents.imported.x = "y";
            }),
        );
        reads = undefined;
        expect({ ended, edits: edits > 1, state: record()!.state === one || record()!.state === two }).toEqual({
            ended: "The vault's contents kept changing while they were being written. Try again.",
            edits: true,
            state: true,
        });
    });
});

// The account's epoch an open vault is held to (store.ts `Cache.epoch`) is never carried across a wait, to be written
// back or to lock by.
describe("AN OPENING'S STAMP IS READ INSIDE THE RECORD'S OWN TRANSACTION, where it is judged and where it is written again (gofractally/psibase#3475)", () => {
    /** Alice's vault in storage that is emptied first: made by her passkey and open, its opening stamped with the epoch `at`. `fresh`: the passkey was just used for the vault's page. */
    const openedAt = async (at: number, fresh = false) => {
        reads = undefined;
        rows.clear();
        const k = passkey(OWN);
        await throughDoor(k, { fresh, derived: k.p, stamp: at, foundOwn: true });
    };
    /** The stamp of the opening as the storage keeps it; none for a vault that is locked. */
    const stamp = () => {
        const { cache } = record()!;
        return cache?.epoch;
    };
    /** ANOTHER TAB OPENED THE VAULT ANEW AT THE EPOCH `at` by the time alice's record is read for the `nth` time from now: the record is stamped so as that read is about to be made. How often it was read, asked afterwards. */
    const openedAnewBy = (nth: number, at: number) => {
        let seen = 0;
        reads = (id) => {
            if (id !== ID || ++seen !== nth) return;
            const { cache, ...rest } = record()!;
            rows.set(ID, { ...rest, cache: Object.assign({}, cache, { epoch: at }) });
        };
        return () => {
            reads = undefined;
            return seen;
        };
    };
    /** A page's sweep, alice's epoch being `now` (store.ts `lockOpenedBefore`, with the rule its caller hands it: keystore.ts `keptStands`). */
    const sweep = (now: number) => store.lockOpenedBefore((_account, at) => keystore.keptStands(at, now));

    it("A PAGE'S SWEEP (`lockOpenedBefore`) looks at the record with no write, then again inside the write that locks. THE VAULT WAS OPENED ANEW IN ANOTHER TAB BETWEEN THE TWO, at the present epoch: it is judged by that opening, not locked for the one read before it, and nobody is named. With no other tab the opening that fell is locked", async () => {
        await openedAt(3);
        const read = openedAnewBy(2, 4);
        const named = await sweep(4);
        expect({ named, read: read(), open: await isOpen(), stamp: stamp() }).toEqual({ named: [], read: 2, open: true, stamp: 4 });
        await openedAt(3);
        expect({ named: await sweep(4), open: await isOpen() }).toEqual({ named: ["alice"], open: false });
    });

    it("A PHRASE IS BROUGHT IN, which keeps the same opening again (`importPhrase`, `rememberAgain`). THE VAULT WAS OPENED ANEW IN ANOTHER TAB, at a later epoch, BY THE TIME THAT KEEPING WRITES: the opening keeps the stamp it has then, and none that was read before the sealing is written back over it. With no other tab it keeps its own", async () => {
        const bring = () => session.importPhrase("alice", "notes", `${IMPORTED}one`, PHRASE);
        // (The keeping's write is the last reading the import makes of the record.)
        const last = await readsOf(() => openedAt(3, true), bring);
        expect(last).toBeGreaterThan(2);
        await openedAt(3, true);
        const read = openedAnewBy(last, 4);
        await bring();
        expect({ read: read(), open: await isOpen(), stamp: stamp() }).toEqual({ read: last, open: true, stamp: 4 });
        await openedAt(3, true);
        await bring();
        expect({ open: await isOpen(), stamp: stamp() }).toEqual({ open: true, stamp: 3 });
    });
});

describe("AN OPENING IS WRITTEN WITH A STAMP OR NOT AT ALL (store.ts `remember`; gofractally/psibase#3475)", () => {
    it("THE WRITE OF AN OPENING IS HANDED NO STAMP (no caller's type allows that: the hand is forced here): NOTHING IS WRITTEN. The vault stays locked, its record as it was, and the passkey is not said to have been just used. Handed a stamp, the same write opens the vault with it", async () => {
        const k = passkey(OWN);
        await throughDoor(k, { derived: k.p, foundOwn: true });
        await store.lock(ID, false);
        const before = structuredClone(record());
        const v = () => new Uint8Array(32).fill(9);
        expect(await ending(store.remember(ID, v(), locks(), true, undefined as never))).toBeUndefined();
        expect({ open: await isOpen(), proved: await store.isProved(ID), record: record() }).toEqual({ open: false, proved: false, record: before });
        expect(await ending(store.remember(ID, v(), locks(), true, 4))).toBeUndefined();
        expect({ open: await isOpen(), proved: await store.isProved(ID), stamp: record()!.cache?.epoch }).toEqual({ open: true, proved: true, stamp: 4 });
    });
});

describe("A RECORD THAT CARRIES THE MARK OF A NEW ACCOUNT'S MAKING IS WRITTEN NO STATE (store.ts `editContents`, `create`): a vault with the mark is not the account's own yet, and a state is kept only in a vault that is", () => {
    const at = `notes\n${ERASABLE}one`;
    /** A sign-up's vault as its making leaves it, in storage that is emptied first: made for a new account by its passkey (its secret is the passkey's own), open, the mark standing. */
    const leftOpen = async () => {
        reads = undefined;
        rows.clear();
        const k = passkey(OWN);
        await throughDoor(k, { forNewAccount: true, derived: k.p });
    };
    /** The state key of that vault's own secret. */
    const key = () => stateKey(passkey(OWN).p, { chainId: CHAIN, account: "alice" });
    /** A change to the state with that key in hand: a sub-seed is put in. */
    const change = () =>
        store.editContents(ID, key(), (contents) => {
            contents.erasable = { ...contents.erasable, [at]: "00" };
        });
    /** The sub-seeds the state holds, read with the vault's own secret. */
    const subSeeds = async () => Object.keys((await store.readContents(ID, key())).erasable ?? {});

    it("THE VAULT IS OPEN, ITS OWN SECRET IS IN HAND, AND THE MARK STANDS: the change is refused with the sentence a lock has, and the record is the very row it was. ONCE THE VAULT IS THE ACCOUNT'S OWN (`confirm`) the same change is written", async () => {
        await leftOpen();
        const before = record()!;
        expect({ mark: before.provisional, open: await isOpen() }).toEqual({ mark: true, open: true });
        expect({ ended: await ending(change()), written: record() !== before }).toEqual({ ended: LOCKED_MEANWHILE, written: false });
        await store.confirm(ID, locks());
        expect({ ended: await ending(change()), held: await subSeeds(), mark: record()!.provisional }).toEqual({ ended: undefined, held: [at], mark: undefined });
    });

    /**
     * THE MARK IS TAKEN OFF WHILE THE CHANGE IS AT WORK (`confirm`, started at each read the change makes of the
     * record: `meanwhile`), AND THE CHANGE IS STARTED AS THE MARK IS TAKEN OFF (at each read that makes: `after`). How
     * each ended and what the record holds then; and every write of alice's record in all of it, as the storage is
     * handed it.
     */
    const raced = async () => {
        const confirm = () => store.confirm(ID, 0);
        const written: VaultRecord[] = [];
        const set = rows.set.bind(rows);
        rows.set = (id, row) => {
            if (id === ID) written.push(row as VaultRecord);
            return set(id, row);
        };
        const now = () => ({ state: record()!.state !== undefined, mark: record()!.provisional ?? "none" });
        const during: unknown[] = [];
        const n = await readsOf(leftOpen, change);
        for (let nth = 1; nth <= n; ++nth) {
            await leftOpen();
            const other = asItIsRead(nth, confirm);
            const ended = await ending(change());
            during.push({ nth, ended: ended ?? "made", confirm: (await other()) ?? "done", ...now() });
        }
        const after: unknown[] = [];
        const m = await readsOf(leftOpen, confirm);
        for (let nth = 1; nth <= m; ++nth) {
            await leftOpen();
            const other = asItIsRead(nth, change);
            await confirm();
            after.push({ nth, ended: (await other()) ?? "made", ...now() });
        }
        return { meanwhile: during, after, written };
    };

    it("THE MARK IS TAKEN OFF WHILE THE CHANGE IS AT WORK, and the change is started as the mark is taken off: THE CHANGE IS MADE, on the record without the mark, OR REFUSED with the sentence a lock has and nothing of it written. The mark is looked at inside the write: a change that read the record with the mark and writes once it is gone is made", async () => {
        const ended = await raced();
        // (The change reads the record twice up to its write: before it seals, and inside the write. The mark gone
        // between the two: made. Still there inside the write: refused, and the mark goes right after. And a change
        // that comes after the write that takes the mark off is made.)
        expect({ meanwhile: ended.meanwhile, after: ended.after }).toEqual({
            meanwhile: [
                { nth: 1, ended: "made", confirm: "done", state: true, mark: "none" },
                { nth: 2, ended: LOCKED_MEANWHILE, confirm: "done", state: false, mark: "none" },
            ],
            after: [{ nth: 1, ended: "made", state: true, mark: "none" }],
        });
    });

    it("NO WRITE OF THE RECORD HAS A STATE BESIDE THE MARK, at whichever read of the one the other was started", async () => {
        const { written } = await raced();
        expect({ writes: written.length > 0, stateBesideTheMark: written.filter((r) => r.provisional && r.state).length }).toEqual({ writes: true, stateBesideTheMark: 0 });
    });

    it("THE MAKING MAKES NO RECORD THAT CARRIES THE MARK WITH A STATE (`create`, whoever calls it; the vault's own opening never hands it both): handed both, it is refused in words and nothing is written, where there is no vault and over a vault a sign-up left. With the mark and no state, and with a state and no mark, the record is made", async () => {
        const NOT_WITH_A_STATE = "A vault for a new account is made with nothing in it.";
        // (A sealed state as a backup file brings one: the making does not open it.)
        const state = { nonce: new Uint8Array(12).fill(1), data: new Uint8Array(24).fill(2) };
        const make = async (withState: boolean, mark: boolean) => ending(store.create(ID, wrapper(LATER), await checkOf(LATER), withState ? state : undefined, mark));
        const made = () => (record() ? { mark: record()!.provisional ?? "none", state: record()!.state !== undefined } : "nothing");

        rows.clear();
        expect({ ended: await make(true, true), made: made() }).toEqual({ ended: NOT_WITH_A_STATE, made: "nothing" });
        await leftOpen();
        const before = record();
        expect({ ended: await make(true, true), written: record() !== before }).toEqual({ ended: NOT_WITH_A_STATE, written: false });

        rows.clear();
        expect({ ended: await make(false, true), made: made() }).toEqual({ ended: 0, made: { mark: true, state: false } });
        rows.clear();
        expect({ ended: await make(true, false), made: made() }).toEqual({ ended: 0, made: { mark: "none", state: true } });
    });
});

describe("A RECORD KEPT BESIDE THE VAULTS IS READ AND WRITTEN IN ONE TRANSACTION WHERE ITS WRITE DEPENDS ON WHAT IS THERE (store.ts `changeRecord`)", () => {
    /** A record of a made-up kind, under an id no vault has. */
    const AT = "made-up:one";
    type Row = { id: string; said: string };

    it("ANOTHER WRITER THAT IS STARTED AS THE RECORD IS READ HAS ITS TURN AFTER THE WRITE: each change is made on the record that is really there, and neither is lost", async () => {
        await store.putRecord<Row>({ id: AT, said: "first" });
        let other: Promise<unknown> | undefined;
        reads = (id) => {
            if (id === AT) other ??= store.changeRecord<Row>(AT, (now) => ({ put: { id: AT, said: `${now?.said}, the other's` } }));
        };
        const changed = await store.changeRecord<Row>(AT, (now) => ({ put: { id: AT, said: `${now?.said}, this one's` } }));
        await other;
        reads = undefined;
        expect({ changed, row: rows.get(AT) }).toEqual({ changed: true, row: { id: AT, said: "first, this one's, the other's" } });
    });

    it("A CHANGE THAT ANSWERS NOTHING LEAVES THE VERY ROW, `remove` TAKES THE RECORD OUT, AND WHERE NOTHING IS UNDER THE ID THE CHANGE IS HANDED NOTHING and what it puts is kept; each says whether it wrote", async () => {
        await store.putRecord<Row>({ id: AT, said: "first" });
        const row = rows.get(AT);
        const left = { changed: await store.changeRecord<Row>(AT, () => undefined), same: rows.get(AT) === row };
        const removed = { changed: await store.changeRecord<Row>(AT, (now) => (now ? { remove: true } : undefined)), kept: rows.has(AT) };
        const handed: unknown[] = [];
        const made = { changed: await store.changeRecord<Row>(AT, (now) => (handed.push(now), { put: { id: AT, said: "anew" } })), row: rows.get(AT) };
        expect({ left, removed, handed, made }).toEqual({ left: { changed: false, same: true }, removed: { changed: true, kept: false }, handed: [undefined], made: { changed: true, row: { id: AT, said: "anew" } } });
    });

    it("THE RECORD IS REMOVED ONLY WHERE THE CHANGE SAYS `remove: true`: an answer with no `put` that says another `remove`, an empty answer, and a promise (a change somebody made wait) each leave the very row and say that nothing was written, as a change that answers nothing does", async () => {
        await store.putRecord<Row>({ id: AT, said: "first" });
        const row = rows.get(AT);
        const said: unknown[] = [];
        for (const answered of [{ remove: false }, { remove: 1 }, {}, Promise.resolve({ remove: true })]) said.push({ changed: await store.changeRecord<Row>(AT, () => answered as never), same: rows.get(AT) === row });
        expect(said).toEqual([0, 1, 2, 3].map(() => ({ changed: false, same: true })));
    });

    it("A CHANGE THAT THROWS WRITES NOTHING, and what it threw is the call's own failure", async () => {
        await store.putRecord<Row>({ id: AT, said: "first" });
        const row = rows.get(AT);
        const fault = new Error("the change's own failure");
        const thrown = await store
            .changeRecord<Row>(AT, () => {
                throw fault;
            })
            .then(
                () => undefined,
                (e: unknown) => e,
            );
        expect({ wentUp: thrown === fault, same: rows.get(AT) === row }).toEqual({ wentUp: true, same: true });
    });
});
