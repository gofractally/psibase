// @vitest-environment node
// AN UNLOCK THAT BEGAN BEFORE A SIGN-OUT DOES NOT LAND AFTER IT, ALSO WHERE THE SIGN-OUT DOES NOT REACH THE STORAGE
// THE UNLOCK WRITES (gofractally/psibase#3462).
//
// Both sign-outs run in a frame of the vault (the dock's `ks/left`, the sign-in page's `pk/forget-account`). Where
// the browser keeps a frame's storage apart from the vault's own page and from every other page's frame (place.ts),
// such a sign-out locks no vault and takes away no key in the storage an unlock under way is writing: the count of
// locks in the vault's record (store.ts; record-writers.test.ts) never moves there. WHAT CROSSES IS THE ACCOUNT'S
// EPOCH (enter/epoch.ts: a cookie of the host, which every document of the vault reads), and every sign-out raises
// it. So an unlock reads the epoch where it begins and asks whether it moved: right before it opens or makes the
// vault and right after, and before it keeps the account's signing key and right after (passkey/ops.ts).
//
// THE DOCUMENTS run the vault's own code, each with modules of its own, over the stand-ins the vault's tests share
// (browser.testkit.ts): the vault's own page, and frames under other pages, each with storage of its own unless the
// test hands it another's. ONE COOKIE JAR for all of them.
//
// A SIGN-OUT IN THE MIDDLE OF AN UNLOCK is the sign-in page's sign-out, WHOLE (`pk/forget-account`), run to its end
// in its own document RIGHT BEFORE A STEP OF THE STORE THAT THE UNLOCK TAKES (`meanwhile`: the store's functions are
// the real ones, and each of those named in `STEPS` waits for it first), for every such step of an opening; or right
// after what a passkey unlocked was read from where it is held (`afterTake`).
//
// AND THE OTHER WAY ROUND, WHERE THE STORAGE IS SHARED (the last section): the sign-in page's sign-out is under way in
// a frame that sees the vault's own storage, and the passkey's answer of an unlock that began before it arrives, and
// that unlock runs to its end, RIGHT BEFORE A STEP OF THE STORE THAT THE SIGN-OUT TAKES, for every such step. A
// sign-out does two things: it raises the account's epoch, and it takes away what this storage holds of the account.
// An unlock that lands between the two must not leave a key behind that still signs.
import { bytesToHex, hexToBytes, randomBytes } from "@noble/hashes/utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { CLOCK_MS, FIRST_EPOCH, type Jar, RAISED_FIRST, fakeIndexedDBOver, fakeJar } from "./browser.testkit";
import { accountNumber } from "./derive";
import { type PrivateKey, publicSpki, signedBy } from "./keystore-codec";
import { activeSecret, exportedKeyPem, rootOfSeed, seedOf } from "./passkey/account-keys";
import type { VaultRecord } from "./store";

const CHAIN = new Uint8Array(32).fill(7);
const ID = `${bytesToHex(CHAIN)}:alice`;
/** What an unlock that began before a sign-out ends with: the sentence a lock in the same storage has (store.ts). */
const LOCKED_MEANWHILE = "The vault was locked while it was being opened. Use the passkey again.";
/** The cookie alice's epoch is kept in. */
const EPOCH = "__Host-VE-alice";

type Rows = Map<string, unknown>;
/** One document of the vault's host: the rows of its vault store, its window, and its own modules. */
interface Place {
    rows: Rows;
    window: Record<string, unknown>;
    store: typeof import("./store");
    keystore: typeof import("./keystore");
    ops: typeof import("./passkey/ops");
    passkeys: typeof import("./passkey/passkey");
    held: typeof import("./passkey/held");
    epoch: typeof import("./enter/epoch");
}

/**
 * The steps of the store that wait for `meanwhile` before they are taken: every one an unlock takes to open or make a
 * vault, the four that read a row beside the vaults, write one, read and write one in one transaction, or take one
 * out (a signing key is such a row: its keep writes it by `changeRecord`, and by that step it is taken out), and the three more that a sign-out
 * takes: what is kept under a kind's word, the vaults under a name, a vault's lock.
 */
const STEPS = ["load", "takeRestore", "create", "recall", "addWrapper", "markRooted", "keepPortable", "confirm", "noteOpenedBy", "remember", "getRecord", "putRecord", "changeRecord", "deleteRecord", "idsWith", "vaultIdsOf", "lock"] as const;
type Step = (typeof STEPS)[number];
/** What is done, to its end, right before `place` takes the step `step` of its store for the row `id`. */
let meanwhile: ((place: Place, step: Step, id: string) => Promise<unknown>) | undefined;
/** What is done, to its end, right after what a passkey unlocked was read from where it is held. */
let afterTake: (() => Promise<unknown>) | undefined;

let jar: Jar;
/** The document that runs now. */
let now: Place;
/** The vault's own page; a frame under another page, in which alice is signed out; the frame under the sign-in page. Each with storage of its own. */
let own: Place;
let elsewhere: Place;
let signIn: Place;

/** Everything that follows runs in `place`: its window and its database are the ones found. */
const at = (place: Place): Place => {
    now = place;
    vi.stubGlobal("indexedDB", fakeIndexedDBOver(place.rows));
    vi.stubGlobal("window", place.window);
    return place;
};
/** `run` is done in `place`, to its end; the document that ran before runs again after. (Whatever it interrupts is waiting for it: no two documents run at once.) */
const inPlace = async <T>(place: Place, run: () => Promise<T>): Promise<T> => {
    const back = now;
    at(place);
    try {
        return await run();
    } finally {
        at(back);
    }
};

/** The row a step of the store is for: its id, as the step is handed it or in the record it is handed. */
const rowOf = (first: unknown): string => (typeof first === "string" ? first : String((first as { id?: unknown } | undefined)?.id));

/**
 * The two modules of a document that wait for the test, said anew for EACH document (what is said once is made once,
 * and every document would then have the first one's store).
 */
const waitingModules = (place: Place) => {
    // (The store is the real one, this document's own: a step named in `STEPS` waits for `meanwhile` and is then taken as ever.)
    vi.doMock("./store", async () => {
        const real = await vi.importActual<typeof import("./store")>("./store");
        const waiting = Object.fromEntries(
            STEPS.map((step) => [
                step,
                async (...args: unknown[]) => {
                    await meanwhile?.(place, step, rowOf(args[0]));
                    return (real[step] as (...args: unknown[]) => unknown)(...args);
                },
            ]),
        );
        return { ...real, ...waiting };
    });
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
};

/** A document of the vault's host, its modules loaded anew: the vault's own page, or a frame under another host's page. `rows`: the storage it is handed (none: its own). */
const open = async (kind: "own" | "frame", rows: Rows = new Map()): Promise<Place> => {
    const window: Record<string, unknown> = {};
    window.top = kind === "own" ? window : {};
    vi.resetModules();
    const place = { rows, window } as Place;
    waitingModules(place);
    at(place);
    place.store = await import("./store");
    place.keystore = await import("./keystore");
    place.ops = await import("./passkey/ops");
    place.passkeys = await import("./passkey/passkey");
    place.held = await import("./passkey/held");
    place.epoch = await import("./enter/epoch");
    // (Where this document is, as its code finds it once and keeps: place.ts.)
    await place.store.seesOwnPage();
    return place;
};

beforeEach(async () => {
    meanwhile = undefined;
    afterTake = undefined;
    jar = fakeJar();
    vi.stubGlobal("document", jar.document());
    // (The device's clock: an epoch that is begun where alice has none is `FIRST_EPOCH` by it, and a sign-out of her
    // after that leaves `RAISED_FIRST`.)
    vi.spyOn(Date, "now").mockReturnValue(CLOCK_MS);
    vi.stubGlobal("fetch", async (url: string) => (url === "/common/chainid" ? new Response(JSON.stringify(bytesToHex(CHAIN))) : new Response("", { status: 404 })));
    own = await open("own");
    elsewhere = await open("frame");
    signIn = await open("frame");
    // (Each has modules of its own: only the first is the vault's own page, and the frames do not see its storage.)
    expect([await at(own).store.seesOwnPage(), await at(elsewhere).store.seesOwnPage(), await at(signIn).store.seesOwnPage()]).toEqual([true, false, false]);
    at(own);
});
afterEach(() => {
    vi.doUnmock("./store");
    vi.doUnmock("./passkey/held");
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
});

/** A browser nobody used for the vault yet: every document's storage is empty, and so is the jar. */
const fresh = () => {
    meanwhile = undefined;
    afterTake = undefined;
    for (const place of [own, elsewhere, signIn]) place.rows.clear();
    jar = fakeJar();
    vi.stubGlobal("document", jar.document());
    at(own);
};

/** What a use of alice's passkey unlocks, as a page of the vault has it after the passkey's answer. */
const used = (place: Place) => place.passkeys.unlockWith({ credentialId: new Uint8Array(16).fill(0x2a), secret: new Uint8Array(32).fill(0x2a), secretIs: "answer" });
/** Alice's signing key as that passkey makes it, her keys' numbers being an account's first: the key a sign-in with her passkey keeps. */
const signingKey = (): PrivateKey => ({ curve: "k1", secret: activeSecret(CHAIN, rootOfSeed(CHAIN, seedOf(CHAIN, new Uint8Array(32).fill(0x2a))), accountNumber("alice"), 0n, 0n) });
/** How `run` ended: what it answered, or the words it failed with. */
const ending = (run: Promise<unknown>): Promise<unknown> =>
    run.then(
        (answered) => answered,
        (e: unknown) => (e instanceof Error ? e.message : String(e)),
    );

/** Alice's vault in the vault's own storage, as that storage keeps it. */
const vault = () => own.rows.get(ID) as VaultRecord | undefined;
/** Its count of locks (none: 0): what a lock in this storage raises. */
const locks = () => vault()?.locks ?? 0;
/** Whether alice's vault is open in the vault's own storage, asked as its pages ask. */
const isOpen = () =>
    inPlace(own, async () => {
        const v = await own.store.recall(ID);
        v?.fill(0);
        return v !== undefined;
    });
/** How many signing keys `place` keeps. */
const keysIn = (place: Place) => [...place.rows.keys()].filter((id) => id.startsWith("key:")).length;
/** Whether `place` keeps a signing key of alice's that stands by her epoch as it reads now. */
const stands = (place: Place) => inPlace(place, () => place.keystore.keepsAccountKey("alice", place.epoch.epochs()));

/** `account` IS SIGNED OUT IN `place`: the sign-in page's sign-out, whole and to its end. */
const signOut = (place: Place, account = "alice") => inPlace(place, () => place.ops.passkeyOp({ op: "pk/forget-account", account }));

/** `other` is done, to its end, right before the `nth` step of its store that `place` takes from now. Asked afterwards: whether it was. */
const rightBefore = (place: Place, nth: number, other: () => Promise<unknown>) => {
    let seen = 0;
    let done = false;
    meanwhile = async (who) => {
        if (who !== place || ++seen !== nth) return;
        meanwhile = undefined;
        await other();
        done = true;
    };
    return () => {
        meanwhile = undefined;
        return done;
    };
};
/** The steps of its store that `place` takes while `run` runs, in order. */
const stepsOf = async (place: Place, run: () => Promise<unknown>): Promise<Step[]> => {
    const taken: Step[] = [];
    meanwhile = async (who, step) => void (who === place && taken.push(step));
    await ending(run());
    meanwhile = undefined;
    return taken;
};

/**
 * AN UNLOCK OF ALICE'S VAULT, BEGUN ON THE VAULT'S OWN PAGE: what it holds itself to is read here (passkey/ops.ts
 * `unlockBegins`, which is what `beginUnlock` reads for the vault's passkey page), and `open` is the opening held to
 * it, with what the passkey unlocked (`openVaultWith`, which asks nobody whose the passkey is: it is told here that the
 * passkey was found to be hers, so where she has no vault one is made).
 */
const unlockBegun = async () => {
    const { ops } = own;
    const begun = await ops.unlockBegins("alice");
    return { open: (kept: Awaited<ReturnType<typeof used>>, fresh: boolean) => ops.openVaultWith(kept, "alice", fresh, begun, false, false, false, true) };
};

/** Alice's vault in the vault's own storage, made by her passkey on the vault's page and then locked. */
const vaultLocked = async () => {
    expect(await (await unlockBegun()).open(await used(own), false)).toBe("created");
    await own.store.lock(ID, false);
    expect(await isOpen()).toBe(false);
};

describe("THE VAULT'S OWN PAGE OPENS ALICE'S VAULT (passkey/ops.ts `unlockBegins`, then `openVaultWith`), and she is signed out in another page's frame, whose storage the browser keeps apart", () => {
    it("THE PASSKEY QUESTION IS OPEN AND SHE IS SIGNED OUT THERE, then the passkey is answered: NOTHING IS OPENED, and the answer fails with the sentence. The sign-out touched nothing in this storage (the vault's count of locks is as it was): her epoch is what told. Asked again, the passkey opens the vault", async () => {
        await vaultLocked();
        const opening = await unlockBegun();
        const before = { locks: locks(), epoch: jar.value(EPOCH) };
        // (While the person looks at the passkey sheet.)
        await signOut(elsewhere);
        expect({ locksMoved: locks() - before.locks, epochMoved: jar.value(EPOCH) !== before.epoch }).toEqual({ locksMoved: 0, epochMoved: true });
        const ended = await ending(opening.open(await used(own), true));
        // (Nothing was opened and then locked again: the vault's record was not written.)
        expect({ ended, open: await isOpen(), locksMoved: locks() - before.locks }).toEqual({ ended: LOCKED_MEANWHILE, open: false, locksMoved: 0 });
        expect(await (await unlockBegun()).open(await used(own), true)).toBe("unlocked");
        expect(await isOpen()).toBe(true);
    });

    it("THE SIGN-OUT LANDS WHILE THE UNLOCK IS READING WHAT IT HOLDS ITSELF TO (right before the first step of the store that it takes as it begins): it is seen, and the passkey's answer opens nothing", async () => {
        await vaultLocked();
        const landed = rightBefore(own, 1, () => signOut(elsewhere));
        const opening = await unlockBegun();
        expect(landed()).toBe(true);
        const ended = await ending(opening.open(await used(own), true));
        expect({ ended, open: await isOpen() }).toEqual({ ended: LOCKED_MEANWHILE, open: false });
    });

    it("HER EPOCH WAS THERE WHEN THE QUESTION OPENED AND CANNOT BE READ WHEN IT IS ANSWERED (its cookie is gone): nothing is opened, and the answer fails with the sentence. Missing counts as behind, as it does for a kept key", async () => {
        await vaultLocked();
        expect(own.epoch.presentEpoch("alice")).toBe(FIRST_EPOCH);
        const opening = await unlockBegun();
        jar.remove(EPOCH);
        const ended = await ending(opening.open(await used(own), true));
        expect({ ended, open: await isOpen() }).toEqual({ ended: LOCKED_MEANWHILE, open: false });
    });

    it("THE SIGN-OUT LANDS INSIDE THE OPENING, right before each step of the store that the opening takes: WHAT WAS OPENED IS LOCKED AGAIN, and the opening fails with the sentence", async () => {
        await vaultLocked();
        const dry = await unlockBegun();
        const answer = await used(own);
        const steps = await stepsOf(own, () => dry.open(answer, true));
        expect(steps.length).toBeGreaterThan(1);
        const said: unknown[] = [];
        for (let nth = 1; nth <= steps.length; ++nth) {
            fresh();
            await vaultLocked();
            const opening = await unlockBegun();
            const kept = await used(own);
            const landed = rightBefore(own, nth, () => signOut(elsewhere));
            const ended = await ending(opening.open(kept, true));
            said.push({ before: steps[nth - 1], landed: landed(), ended, open: await isOpen() });
        }
        expect(said).toEqual(steps.map((before) => ({ before, landed: true, ended: LOCKED_MEANWHILE, open: false })));
    });
});

describe("THE VAULT'S OWN PAGE MAKES ALICE'S VAULT (she has none in this browser), and she is signed out in another page's frame, whose storage the browser keeps apart", () => {
    /** What alice has in the vault's own storage as the making begins. */
    const HAS = ["a key of hers from a key file", "neither a key nor a vault"] as const;
    const given = async (has: (typeof HAS)[number]) => {
        fresh();
        // (A key file's key, brought in at the sign-in page by a frame that shares the vault's own storage: `pk/keep-brought`.)
        if (has === HAS[0]) await own.ops.passkeyOp({ op: "pk/keep-brought", account: "alice", privateKey: exportedKeyPem(randomBytes(32)) });
        expect({ keys: keysIn(own), vault: vault() }).toEqual({ keys: has === HAS[0] ? 1 : 0, vault: undefined });
    };

    for (const has of HAS) {
        it(`she has ${has} here, THE PASSKEY QUESTION IS OPEN AND SHE IS SIGNED OUT THERE, then the passkey is answered: NO VAULT IS MADE, and the answer fails with the sentence`, async () => {
            await given(has);
            expect((await own.ops.beginUnlock("alice")).record).toBeUndefined();
            const opening = await unlockBegun();
            await signOut(elsewhere);
            const ended = await ending(opening.open(await used(own), true));
            expect({ ended, vault: vault() }).toEqual({ ended: LOCKED_MEANWHILE, vault: undefined });
        });

        it(`she has ${has} here, and THE SIGN-OUT LANDS INSIDE THE MAKING, right before each step of the store that the making takes: THE VAULT THAT WAS MADE IS LOCKED (a vault that was made is not taken back: its record lies here with its one wrapper and nothing that opens it), the making fails with the sentence, and no key of hers is kept here`, async () => {
            await given(has);
            const dry = await unlockBegun();
            const answer = await used(own);
            const steps = await stepsOf(own, () => dry.open(answer, true));
            expect(steps).toContain("create");
            const said: unknown[] = [];
            for (let nth = 1; nth <= steps.length; ++nth) {
                await given(has);
                const opening = await unlockBegun();
                const kept = await used(own);
                const landed = rightBefore(own, nth, () => signOut(elsewhere));
                const ended = await ending(opening.open(kept, true));
                // (What lies here of the vault that was made: its wrappers, and whether anything is kept that opens it.)
                const lies: Partial<VaultRecord> = vault() ?? {};
                const { wrappers, cache: opener } = lies;
                said.push({ before: steps[nth - 1], landed: landed(), ended, wrappers: wrappers?.length, opens: opener !== undefined, open: await isOpen(), keys: keysIn(own) });
            }
            expect(said).toEqual(steps.map((before) => ({ before, landed: true, ended: LOCKED_MEANWHILE, wrappers: 1, opens: false, open: false, keys: 0 })));
        });
    }
});

describe("NO SIGN-OUT OF ALICE: her unlock lands as ever (it is not the look at her epoch that refuses)", () => {
    it("THE FIRST UNLOCK IN A BROWSER THAT HAS NO EPOCH OF HERS YET makes her vault and leaves it open; locked, it opens again", async () => {
        expect(jar.names()).toEqual([]);
        expect(await (await unlockBegun()).open(await used(own), false)).toBe("created");
        expect(await isOpen()).toBe(true);
        await own.store.lock(ID, false);
        expect(await (await unlockBegun()).open(await used(own), true)).toBe("unlocked");
        expect(await isOpen()).toBe(true);
    });

    it("HER EPOCH IS FIRST WRITTEN WHILE HER PASSKEY QUESTION IS OPEN (she had none, and an asking of her present epoch begins it at the clock, an even number: enter/epoch.ts `presentEpoch`): that is no sign-out, and her vault opens", async () => {
        await vaultLocked();
        // (She has none: the cookie that the making of her vault left is gone. An unlock that opens or makes a vault
        // writes it, passkey/ops.ts `stampOf`.)
        jar.remove(EPOCH);
        const opening = await unlockBegun();
        expect(jar.value(EPOCH)).toBeUndefined();
        expect(own.epoch.presentEpoch("alice")).toBe(FIRST_EPOCH);
        expect(await opening.open(await used(own), true)).toBe("unlocked");
        expect(await isOpen()).toBe(true);
    });

    it("ANOTHER ACCOUNT IS SIGNED OUT while her passkey question is open (bob, in another page's frame): her vault opens", async () => {
        await vaultLocked();
        const opening = await unlockBegun();
        await signOut(elsewhere, "bob");
        expect(jar.value("__Host-VE-bob")).toBe(String(RAISED_FIRST));
        expect(await opening.open(await used(own), true)).toBe("unlocked");
        expect(await isOpen()).toBe(true);
    });

    it("A BROWSER THAT KEEPS NO COOKIE OF THE VAULT'S has no epoch to go by, and it is still not the look at her epoch that refuses (that would say she was signed out): her unlock ends with the sentence that says what the browser did not keep, where her vault is made and where it is there. Nothing is opened, and no cookie is there", async () => {
        const NOT_OPENED = "This browser did not keep what the vault has to remember about alice, so the vault was not opened here.";
        jar.refuses = "writes";
        expect(await ending((await unlockBegun()).open(await used(own), false))).toBe(NOT_OPENED);
        expect(await ending((await unlockBegun()).open(await used(own), true))).toBe(NOT_OPENED);
        expect({ made: vault() !== undefined, open: await isOpen(), cookies: jar.names() }).toEqual({ made: true, open: false, cookies: [] });
    });

    it("SHE SIGNS IN ON THE VAULT'S OWN PAGE (`adopt`), the first time in this browser: her vault is open, and her signing key is kept and STANDS by her epoch", async () => {
        await own.ops.adopt(await used(own), "alice", 0n, 0n, await own.ops.unlockBegins("alice"), true);
        expect({ open: await isOpen(), keys: keysIn(own), stands: await stands(own) }).toEqual({ open: true, keys: 1, stands: true });
    });

    it("WHAT THAT FIRST SIGN-IN LEAVES IS STAMPED WITH THE EPOCH IT BEGAN HER AT, the clock's number: her key's record and her vault's opening both say it, and a page of the vault that starts takes nothing and leaves the vault open", async () => {
        await own.ops.adopt(await used(own), "alice", 0n, 0n, await own.ops.unlockBegins("alice"), true);
        const key = [...own.rows].filter(([id]) => id.startsWith("key:")).map(([, row]) => (row as { epoch?: number }).epoch);
        const stamped = { epoch: jar.value(EPOCH), key, opening: vault()?.cache?.epoch };
        const took = await inPlace(own, () => own.keystore.forgetStaleKeys(own.epoch.epochs()));
        expect({ stamped, took, open: await isOpen(), keys: keysIn(own) }).toEqual({
            stamped: { epoch: String(FIRST_EPOCH), key: [FIRST_EPOCH], opening: FIRST_EPOCH },
            took: [],
            open: true,
            keys: 1,
        });
    });
});

describe("AN UNLOCK KEEPS ALICE'S SIGNING KEY ONLY WHERE SHE WAS NOT SIGNED OUT SINCE IT BEGAN (passkey/ops.ts `adopt`, `keepActiveKey`)", () => {
    it("`pk/adopt` IN A FRAME WHOSE STORAGE IS KEPT APART (under the sign-in page: no vault is opened there, a key is kept), and she is signed out in another page's frame RIGHT AFTER WHAT HER PASSKEY UNLOCKED WAS READ: NO KEY IS KEPT (none is written, not even for a moment), and the request fails with the sentence. With no sign-out her key is kept and stands", async () => {
        const ask = (handle: string) => signIn.ops.passkeyOp({ op: "pk/adopt", handle, account: "alice", ownerSeq: "0", activeSeq: "0" } as never);
        at(signIn);
        const handle = await signIn.held.hold(await used(signIn));
        afterTake = () => signOut(elsewhere);
        let written = 0;
        meanwhile = async (who, step, id) => void (who === signIn && step === "changeRecord" && id.startsWith("key:") && ++written);
        const ended = await ending(ask(handle));
        afterTake = undefined;
        expect({ ended, written, keys: keysIn(signIn), stands: await stands(signIn) }).toEqual({ ended: LOCKED_MEANWHILE, written: 0, keys: 0, stands: false });
        await ask(await signIn.held.hold(await used(signIn)));
        meanwhile = undefined;
        expect({ written, keys: keysIn(signIn), stands: await stands(signIn) }).toEqual({ written: 1, keys: 1, stands: true });
    });

    /**
     * Alice's sign-in is under way in `place` (`adopt`, with what her passkey unlocked), and she is signed out in `where`
     * BETWEEN THE KEEP'S OWN LOOK AT HER EPOCH AND ITS WRITE OF HER SIGNING KEY in `place`: right before the keep's one
     * step that reads the key's own row and writes it (store.ts `changeRecord`). How the sign-in ended; and the key
     * as it lay in `place` once it was written (seen where it is taken out again, or where it still lies at the end):
     * the epoch it was stamped with, and whether it stood by her epoch as it read then. `fails`: the store fails,
     * with these words, where the key is to be taken out again.
     */
    const signedOutBeforeTheKeysWrite = async (place: Place, where: Place, fails?: string) => {
        at(place);
        // (She was in this browser before: she has an epoch.)
        const then = place.epoch.presentEpoch("alice");
        const begun = await place.ops.unlockBegins("alice");
        const kept = await used(place);
        let landed = false;
        let lay: { stamp: unknown; stood: boolean } | undefined;
        const look = (id: string) => {
            const row = place.rows.get(id) as { epoch?: number } | undefined;
            if (row) lay = { stamp: row.epoch, stood: place.keystore.keptStands(row.epoch, place.epoch.epochs().alice) };
        };
        // (The key's row is read and written, and read and taken out again, by the same step of the store: the first
        // is the keep's write, and the next is where the key is taken out.)
        meanwhile = async (who, step, id) => {
            if (who !== place || step !== "changeRecord" || !id.startsWith("key:")) return;
            if (!landed) {
                landed = true;
                await signOut(where);
                return;
            }
            look(id);
            if (fails !== undefined) throw new Error(fails);
        };
        const ended = await ending(place.ops.adopt(kept, "alice", 0n, 0n, begun, true));
        meanwhile = undefined;
        for (const id of place.rows.keys()) if (id.startsWith("key:")) look(id);
        return { landed, ended, then, lay };
    };

    it("THE KEY THAT IS WRITTEN IS NOT STAMPED WITH HER EPOCH AS IT READS AT THE WRITE INSIDE THE KEEP: signed out between the keep's look and its write, the key that was written carries her epoch from before the sign-out and does not stand (keystore.ts `keptStands`)", async () => {
        const { landed, then, lay } = await signedOutBeforeTheKeysWrite(signIn, elsewhere);
        expect({ landed, lay, epochNow: jar.value(EPOCH) }).toEqual({ landed: true, lay: { stamp: then, stood: false }, epochNow: String(then + 1) });
    });

    it("THE STORE FAILS WHERE THE KEY JUST WRITTEN IS TO BE TAKEN OUT AGAIN: the unlock still ends with the sentence, not with the store's words; and the key that still lies there does not stand, its stamp being her epoch as it read where the unlock began", async () => {
        vi.spyOn(console, "warn").mockImplementation(() => undefined);
        const { landed, ended, then, lay } = await signedOutBeforeTheKeysWrite(signIn, elsewhere, "the store failed");
        expect({ landed, ended, keys: keysIn(signIn), lay, stands: await stands(signIn) }).toEqual({ landed: true, ended: LOCKED_MEANWHILE, keys: 1, lay: { stamp: then, stood: false }, stands: false });
    });

    it("SHE HAD NO EPOCH WHERE THE UNLOCK BEGAN, AND HER EPOCH IS RAISED ELSEWHERE BETWEEN THE KEEP'S LOOK AT IT AND THE STAMPING OF HER KEY (two statements of the keep, one after the other): the key is written with the even number under the epoch the raise left, never with that epoch, and the store fails where it is to be taken out again. The unlock ends with the sentence, and the key that still lies there does not stand", async () => {
        vi.spyOn(console, "warn").mockImplementation(() => undefined);
        at(signIn);
        const begun = await signIn.ops.unlockBegins("alice");
        const kept = await used(signIn);
        const cookiesBegun = jar.names();
        // (The keep reads her cookie where it looks at her epoch, and next where it stamps: the raise lands right
        // before that second read.)
        let reads = 0;
        jar.reads = () => {
            if (++reads !== 2) return;
            jar.reads = undefined;
            elsewhere.epoch.raiseEpoch("alice");
        };
        // (The key's row is written, and taken out again, by the same step of the store: at the second, the key as it
        // lay once written, and the store fails.)
        let steps = 0;
        let lay: { stamp: unknown; stood: boolean } | undefined;
        meanwhile = async (who, step, id) => {
            if (who !== signIn || step !== "changeRecord" || !id.startsWith("key:") || ++steps < 2) return;
            const row = signIn.rows.get(id) as { epoch?: number } | undefined;
            if (row) lay = { stamp: row.epoch, stood: signIn.keystore.keptStands(row.epoch, signIn.epoch.epochs().alice) };
            throw new Error("the store failed");
        };
        const ended = await ending(signIn.ops.adopt(kept, "alice", 0n, 0n, begun, true));
        meanwhile = undefined;
        jar.reads = undefined;
        expect({ cookiesBegun, landed: reads >= 2, ended, keys: keysIn(signIn), lay, stands: await stands(signIn), epochNow: jar.value(EPOCH) }).toEqual({
            cookiesBegun: [],
            landed: true,
            ended: LOCKED_MEANWHILE,
            keys: 1,
            lay: { stamp: FIRST_EPOCH, stood: false },
            stands: false,
            epochNow: String(RAISED_FIRST),
        });
    });

    it("SIGNED OUT BETWEEN THE KEEP'S LOOK AT HER EPOCH AND ITS WRITE: when the unlock has ended NO KEY OF HERS IS KEPT, and it ended with the sentence. In a frame whose storage is kept apart; on the vault's own page, signed out in a frame kept apart (the vault this unlock opened is locked again); and on the vault's own page, signed out in a frame that shares its storage", async () => {
        const said: unknown[] = [];
        {
            const { landed, ended } = await signedOutBeforeTheKeysWrite(signIn, elsewhere);
            said.push({ where: "a frame kept apart", landed, ended, keys: keysIn(signIn) });
        }
        {
            fresh();
            const { landed, ended } = await signedOutBeforeTheKeysWrite(own, elsewhere);
            said.push({ where: "the vault's own page, signed out apart", landed, ended, keys: keysIn(own), open: await isOpen() });
        }
        {
            fresh();
            // (A frame that is handed the vault's own storage, and finds the page's mark in it: store.ts `seesOwnPage`.)
            own.rows.set("own-page", { id: "own-page", at: 1 });
            const sharing = await open("frame", own.rows);
            expect(await sharing.store.seesOwnPage()).toBe(true);
            const { landed, ended } = await signedOutBeforeTheKeysWrite(own, sharing);
            said.push({ where: "the vault's own page, signed out in shared storage", landed, ended, keys: keysIn(own), open: await isOpen() });
        }
        expect(said).toEqual([
            { where: "a frame kept apart", landed: true, ended: LOCKED_MEANWHILE, keys: 0 },
            { where: "the vault's own page, signed out apart", landed: true, ended: LOCKED_MEANWHILE, keys: 0, open: false },
            { where: "the vault's own page, signed out in shared storage", landed: true, ended: LOCKED_MEANWHILE, keys: 0, open: false },
        ]);
    });
});

describe("THE OPENING OF ALICE'S VAULT IS STAMPED BY THE RULE HER KEY IS STAMPED BY (passkey/ops.ts `stampOf`; gofractally/psibase#3475)", () => {
    it("THE OPENING THAT IS WRITTEN IS STAMPED WITH HER EPOCH AS IT READ WHERE THE UNLOCK BEGAN, never as it reads at the write: she is signed out in a frame kept apart right before the opening is written, and the store fails where the vault just opened is to be locked again. The unlock ends with the sentence; the vault that still lies open does not stand, and the first page of the vault that starts locks it", async () => {
        vi.spyOn(console, "warn").mockImplementation(() => undefined);
        await vaultLocked();
        const then = own.epoch.presentEpoch("alice");
        const opening = await unlockBegun();
        const kept = await used(own);
        let landed = false;
        meanwhile = async (who, step, id) => {
            if (who !== own || id !== ID) return;
            // (The last step the opening takes before it writes: its look at her epoch is behind it.)
            if (step === "noteOpenedBy" && !landed) {
                landed = true;
                await signOut(elsewhere);
            }
            if (step === "lock" && landed) throw new Error("the store failed");
        };
        const ended = await ending(opening.open(kept, true));
        meanwhile = undefined;
        const { cache: lies } = vault()!;
        expect({ landed, ended, open: await isOpen(), stamp: lies?.epoch, epochNow: jar.value(EPOCH) }).toEqual({ landed: true, ended: LOCKED_MEANWHILE, open: true, stamp: then, epochNow: String(then + 1) });
        expect(await inPlace(own, () => own.keystore.forgetStaleKeys(own.epoch.epochs()))).toEqual(["alice"]);
        expect(await isOpen()).toBe(false);
    });

    it("SHE HAD NO EPOCH WHERE THE UNLOCK BEGAN (its cookie was gone), AND SHE IS SIGNED OUT in a frame kept apart right before the opening is written: the opening is stamped with the even number under the epoch the sign-out left, never with that epoch, and the store fails where the vault just opened is to be locked again. The unlock ends with the sentence; the vault that still lies open does not stand, and the first page of the vault that starts locks it", async () => {
        vi.spyOn(console, "warn").mockImplementation(() => undefined);
        await vaultLocked();
        jar.remove(EPOCH);
        // (The clock has moved on a hundred seconds since her vault was made: an epoch that is begun now is not the
        // one her vault was made at.)
        vi.spyOn(Date, "now").mockReturnValue(CLOCK_MS + 100_000);
        const opening = await unlockBegun();
        const kept = await used(own);
        let landed = false;
        meanwhile = async (who, step, id) => {
            if (who !== own || id !== ID) return;
            // (The last step the opening takes before it writes: its look at her epoch is behind it.)
            if (step === "noteOpenedBy" && !landed) {
                landed = true;
                await signOut(elsewhere);
            }
            if (step === "lock" && landed) throw new Error("the store failed");
        };
        const ended = await ending(opening.open(kept, true));
        meanwhile = undefined;
        const { cache: lies } = vault()!;
        const ends = { landed, ended, open: await isOpen(), stamp: lies?.epoch, epochNow: jar.value(EPOCH) };
        const took = await inPlace(own, () => own.keystore.forgetStaleKeys(own.epoch.epochs()));
        expect({ ends, took, openAfter: await isOpen() }).toEqual({
            ends: { landed: true, ended: LOCKED_MEANWHILE, open: true, stamp: FIRST_EPOCH + 100, epochNow: String(FIRST_EPOCH + 101) },
            took: ["alice"],
            openAfter: false,
        });
    });
});

describe("THE SIGN-IN PAGE'S SIGN-OUT IS UNDER WAY IN A FRAME THAT SHARES THE VAULT'S OWN STORAGE (`pk/forget-account`), and the passkey's answer of an unlock that BEGAN BEFORE IT on the vault's own page arrives inside it", () => {
    const DIGEST = "11".repeat(32);
    /** Whether the key store on the vault's own page signs with her key, asked as the plugins ask it (`ks/sign`): true, or the code it refuses with. */
    const signs = () =>
        inPlace(own, async () => {
            const key = signingKey();
            return own.keystore.keyStoreOp({ op: "ks/sign", digest: hexToBytes(DIGEST), publicKey: publicSpki(key) }, own.epoch.epochs()).then(
                (said) => signedBy(key, hexToBytes(DIGEST), (said as { signature: Uint8Array }).signature),
                (e: unknown) => String((e as { code?: unknown }).code),
            );
        });

    /** The frame under the sign-in page: it is handed the vault's own storage and finds the page's mark in it (store.ts `seesOwnPage`). */
    let sharing: Place;
    /** What alice has in that storage as her unlock begins. */
    const HAS = ["neither a key nor a vault, and no epoch (she was never in this browser)", "her vault, locked, and an epoch (she was signed in here before)"] as const;
    const given = async (has: (typeof HAS)[number]) => {
        fresh();
        own.rows.set("own-page", { id: "own-page", at: 1 });
        if (has === HAS[1]) {
            await vaultLocked();
            expect(own.epoch.presentEpoch("alice")).toBe(FIRST_EPOCH);
        }
        expect(await inPlace(sharing, () => sharing.store.seesOwnPage())).toBe(true);
    };
    beforeEach(async () => {
        sharing = await open("frame", own.rows);
        at(own);
    });

    /** A step of the store as the rows below name it: the step, and what it was asked for. */
    const named = (step: Step, id: string) => `${step} ${id === ID ? "her vault" : id}`;

    for (const has of HAS) {
        it(`she has ${has}. WHEREVER IN THE SIGN-OUT THE ANSWER ARRIVES (right before each step of the store that the sign-out takes, the last of them after all that this storage held of her was taken away), her sign-in ends with the sentence; and when the sign-out has ended NO KEY OF HERS IS KEPT HERE, THE KEY STORE SIGNS NOTHING WITH IT, and her vault is not open. With no sign-out her key is kept and signs, and her vault is open`, async () => {
            await given(has);
            await own.ops.adopt(await used(own), "alice", 0n, 0n, await own.ops.unlockBegins("alice"), true);
            expect({ keys: keysIn(own), open: await isOpen(), signs: await signs() }).toEqual({ keys: 1, open: true, signs: true });

            // (The steps of its store that the sign-out takes where she has this, in order.)
            await given(has);
            const steps: string[] = [];
            meanwhile = async (who, step, id) => void (who === sharing && steps.push(named(step, id)));
            await signOut(sharing);
            meanwhile = undefined;
            // (More than one: steps inside the taking away are among them. And the one step that reads the waiting
            // request and takes it out is the last: all else that this storage held of her was taken away before it.)
            expect(steps.length).toBeGreaterThan(1);
            expect(steps.at(-1)).toBe("changeRecord signer-key");

            const said: unknown[] = [];
            for (let nth = 1; nth <= steps.length; ++nth) {
                await given(has);
                // (She is asked for her passkey: the unlock begins. Then the sign-out starts, in the frame.)
                const begun = await own.ops.unlockBegins("alice");
                const kept = await used(own);
                let ended: unknown;
                const landed = rightBefore(sharing, nth, async () => {
                    ended = await inPlace(own, () => ending(own.ops.adopt(kept, "alice", 0n, 0n, begun, true)));
                });
                await signOut(sharing);
                said.push({ before: steps[nth - 1], landed: landed(), ended, keys: keysIn(own), open: await isOpen(), signs: await signs() });
            }
            expect(said).toEqual(steps.map((before) => ({ before, landed: true, ended: LOCKED_MEANWHILE, keys: 0, open: false, signs: "no-key" })));
        });
    }
});

describe("A KEY FILE'S KEY IS KEPT FOR ALICE ONLY WHERE SHE WAS NOT SIGNED OUT WHILE IT WAS BEING KEPT (passkey/ops.ts `pk/keep-brought`). No unlock is behind that keep: it reads her epoch, keeps the key, and ASKS HER EPOCH AGAIN RIGHT AFTER ITS WRITE", () => {
    /** What a keep ends with where what this browser keeps changed while the key was being kept, and nothing of that keep's is left (keystore.ts `KEPT_MEANWHILE`). */
    const KEPT_MEANWHILE = "What this browser keeps changed while the key was being kept, and the key was not kept this time. Try again.";
    /** The same state, where the key that was written is read to be there still; and where that could not be read. */
    const KEPT_MEANWHILE_STILL = "What this browser keeps changed while the key was being kept, and the key could not be taken out of this browser again: it is still kept here. Try again.";
    const KEPT_MEANWHILE_MAYBE = "What this browser keeps changed while the key was being kept, and it could not be read whether the key was taken out of this browser again: it may still be kept here. Try again.";
    /** What a keep ends with where her epoch cannot be read RIGHT AFTER ITS WRITE, the key taken out again; and the same two for that state. Each ends "Try again." */
    const NOT_KEPT = "This browser did not keep what the vault has to remember about alice, so the key was not kept here. Try again.";
    const NOT_KEPT_STILL = "This browser did not keep what the vault has to remember about alice, and the key could not be taken out of this browser again: it is still kept here. Try again.";
    const NOT_KEPT_MAYBE = "This browser did not keep what the vault has to remember about alice, and it could not be read whether the key was taken out of this browser again: it may still be kept here. Try again.";
    /** What a keep ends with where her epoch cannot be read back AS THE KEEP BEGINS: nothing was written, and it does not end "Try again." */
    const NOT_KEPT_BEGINS = "This browser did not keep what the vault has to remember about alice, so the key was not kept here. It cannot be kept here until this browser does.";
    /** What the store fails with where a test has it fail as the place is closed; and where the key's row is read after that. */
    const STORE_FAILED = "the store failed";
    const READ_FAILED = "the store failed again";
    /** What is warned of where not all of the place could be closed: the account, the first failure, and no key. */
    const WARNED = ["vault: alice was signed out while a key was being kept for it, and not all of it could be closed here:", new Error(STORE_FAILED)];
    /** And what is warned of after that where the key's row could not be read then: the account, that failure, and no key. */
    const READ_WARNED = ["vault: it could not be read whether the key that was being kept for alice is still kept here:", new Error(READ_FAILED)];
    /** What one keep warns of, in its order: where a part of the close failed; and where the read after it failed too. */
    const CLOSE = [WARNED];
    const CLOSE_AND_READ = [WARNED, READ_WARNED];
    const DIGEST = hexToBytes("11".repeat(32));
    /** A signing key as a person holds it in a key file: made up here. */
    const brought = (): PrivateKey => ({ curve: "k1", secret: randomBytes(32) });
    /** Whether the key store in `place` signs with `key`, asked as the plugins ask it (`ks/sign`): true, or the code it refuses with. */
    const signsWith = (place: Place, key: PrivateKey) =>
        inPlace(place, () =>
            place.keystore.keyStoreOp({ op: "ks/sign", digest: DIGEST, publicKey: publicSpki(key) }, place.epoch.epochs()).then(
                (said) => signedBy(key, DIGEST, (said as { signature: Uint8Array }).signature),
                (e: unknown) => String((e as { code?: unknown }).code),
            ),
        );
    /** A frame under the sign-in page that is handed the vault's own storage, and finds the page's mark in it (store.ts `seesOwnPage`). */
    const sharingFrame = async () => {
        own.rows.set("own-page", { id: "own-page", at: 1 });
        const frame = await open("frame", own.rows);
        expect(await frame.store.seesOwnPage()).toBe(true);
        return frame;
    };
    /** `key` is brought in for `account` in `place` (`pk/keep-brought`), with nothing in its way: "kept" where the keep answered the name the key is kept under (which is not shown), else what it ended with. */
    const keeps = (place: Place, key: PrivateKey, account = "alice") =>
        ending(inPlace(place, () => place.ops.passkeyOp({ op: "pk/keep-brought", account, privateKey: exportedKeyPem(key.secret) }))).then((ended) =>
            typeof (ended as { publicKey?: unknown } | undefined)?.publicKey === "string" ? "kept" : ended,
        );

    /** Where the store fails as a place is closed after a keep's write (`broughtWith`). */
    interface Fails {
        /** Where the key's record is to be taken out again (`STORE_FAILED`). */
        removal?: true;
        /** Where ANOTHER key record is to be taken out, the one of this id, and at no other (`STORE_FAILED`). */
        removalAt?: string;
        /** At another part of the close, where the vaults under her name are asked for (`STORE_FAILED`). A function: done there first, to its end. */
        vaults?: true | (() => Promise<unknown>);
        /** And where the key's row is read once more after one of those failed (`READ_FAILED`). */
        read?: true;
    }

    /**
     * `key` is brought in for alice in `place` (`pk/keep-brought`), NOTHING BEING KEPT UNDER THE KEY'S ID, and `between`
     * is done, to its end, BETWEEN THE KEEP'S READING OF HER EPOCH AND ITS WRITE: right before the keep's one step that
     * writes the key's row (store.ts `changeRecord`). How the keep ended; and the key's record as it lay in `place` once
     * it was written (seen where it is taken out again, or where it still lies at the end): the epoch it names alice at,
     * and whether that stood by her epoch as it read then. `fails`: where the store fails as the place is closed after
     * the write.
     */
    const broughtWith = async (place: Place, key: PrivateKey, between: () => Promise<unknown> | void, fails: Fails = {}) => {
        at(place);
        // (She was in this browser before: she has an epoch.)
        const then = place.epoch.presentEpoch("alice");
        let landed = false;
        let failed = false;
        let lay: { stamp: unknown; stood: boolean } | undefined;
        const look = (id: string) => {
            const row = place.rows.get(id) as { broughtFor?: { account: string; epoch?: number }[] } | undefined;
            const named = row?.broughtFor?.find((b) => b.account === "alice");
            if (named) lay = { stamp: named.epoch, stood: place.keystore.keptStands(named.epoch, place.epoch.epochs().alice) };
        };
        const fail = (): never => {
            failed = true;
            throw new Error(STORE_FAILED);
        };
        // (The key's row is read and written, and read and taken out again, by the same step of the store: the first
        // is the keep's write, and the next is where the key is taken out.)
        meanwhile = async (who, step, id) => {
            if (who !== place) return;
            if (step === "vaultIdsOf" && landed && fails.vaults) {
                if (typeof fails.vaults === "function") await fails.vaults();
                fail();
            }
            if (!id.startsWith("key:")) return;
            if (step === "getRecord" && failed && fails.read) throw new Error(READ_FAILED);
            if (step !== "changeRecord") return;
            if (!landed) {
                landed = true;
                await between();
                return;
            }
            look(id);
            if (fails.removal || fails.removalAt === id) fail();
        };
        const ended = await ending(inPlace(place, () => place.ops.passkeyOp({ op: "pk/keep-brought", account: "alice", privateKey: exportedKeyPem(key.secret) })));
        meanwhile = undefined;
        for (const id of place.rows.keys()) if (id.startsWith("key:")) look(id);
        return { landed, ended, then, lay };
    };

    it("SIGNED OUT BETWEEN THE KEEP'S READING OF HER EPOCH AND ITS WRITE: the keep fails with the sentence a keep has where what is kept changed under it, NO RECORD IS UNDER THE KEY'S ID, and the key store signs nothing with the key. In a frame whose storage is kept apart; in a frame that shares the vault's own storage, signed out in a frame kept apart; and there, signed out in another frame that shares that storage", async () => {
        const said: unknown[] = [];
        {
            const key = brought();
            const { landed, ended } = await broughtWith(signIn, key, () => signOut(elsewhere));
            said.push({ where: "a frame kept apart", landed, ended, keys: keysIn(signIn), signs: await signsWith(signIn, key) });
        }
        {
            fresh();
            const frame = await sharingFrame();
            const key = brought();
            const { landed, ended } = await broughtWith(frame, key, () => signOut(elsewhere));
            said.push({ where: "the vault's own storage, signed out apart", landed, ended, keys: keysIn(own), signs: await signsWith(frame, key) });
        }
        {
            fresh();
            const frame = await sharingFrame();
            const other = await sharingFrame();
            const key = brought();
            const { landed, ended } = await broughtWith(frame, key, () => signOut(other));
            said.push({ where: "the vault's own storage, signed out in that storage", landed, ended, keys: keysIn(own), signs: await signsWith(frame, key) });
        }
        expect(said).toEqual([
            { where: "a frame kept apart", landed: true, ended: KEPT_MEANWHILE, keys: 0, signs: "no-key" },
            { where: "the vault's own storage, signed out apart", landed: true, ended: KEPT_MEANWHILE, keys: 0, signs: "no-key" },
            { where: "the vault's own storage, signed out in that storage", landed: true, ended: KEPT_MEANWHILE, keys: 0, signs: "no-key" },
        ]);
    });

    it("THE KEY WAS WRITTEN AND TAKEN OUT AGAIN: she was signed out after the keep had read her epoch and before it wrote, and all of this place was closed. THE RECORD LAY UNDER THE KEY'S ID once the keep had written it, naming her at her epoch as it read before the keep, which her epoch had moved past, and is there no longer. The keep ends with the words THE KEY WAS NOT KEPT THIS TIME, which are so of that keep: the very sentence a keep has where it wrote nothing at all (what is kept under the key's id changed while the key was being sealed: kept-key-record.test.ts)", async () => {
        const key = brought();
        const { landed, ended, then, lay } = await broughtWith(signIn, key, () => signOut(elsewhere));
        expect({ landed, then, lay, epochNow: jar.value(EPOCH), keys: keysIn(signIn), ended }).toEqual({
            landed: true,
            then: FIRST_EPOCH,
            lay: { stamp: FIRST_EPOCH, stood: false },
            epochNow: String(RAISED_FIRST),
            keys: 0,
            ended: KEPT_MEANWHILE,
        });
    });

    it("WHAT LIES UNDER THE KEY'S ID CHANGED WHILE THE KEY WAS BEING SEALED: the same key was kept for bob, to its end, after this keep had read that nothing lay under the key's id and before it wrote. THIS KEEP WRITES NOTHING: the record under the key's id is the one bob's keep wrote and names bob alone, her epoch is as it was, and the keep ends with the sentence it has where the key was written and taken out again (the case above). What changed here is a record that another account's keep wrote, and there it was her own epoch: the sentence's opening says WHAT THIS BROWSER KEEPS, and names neither a key nor an account", async () => {
        const key = brought();
        let bobs: unknown;
        const { landed, ended, then } = await broughtWith(signIn, key, async () => {
            bobs = await keeps(signIn, key, "bob");
        });
        const names = [...signIn.rows].filter(([id]) => id.startsWith("key:")).map(([, row]) => (row as { broughtFor?: unknown }).broughtFor);
        expect({ landed, then, bobs, names, epochNow: jar.value(EPOCH), ended }).toEqual({
            landed: true,
            then: FIRST_EPOCH,
            bobs: "kept",
            names: [[{ account: "bob", epoch: FIRST_EPOCH }]],
            epochNow: String(FIRST_EPOCH),
            ended: KEPT_MEANWHILE,
        });
    });

    it('HER EPOCH WAS READ BEFORE THE KEEP AND CANNOT BE READ RIGHT AFTER ITS WRITE (its cookie is gone): missing counts as behind, as it does for a kept key. NO RECORD IS UNDER THE KEY\'S ID, the key store signs nothing with the key, and the keep fails with the sentence that look has, WHICH ENDS "Try again." THE SAME KEY FILE, BROUGHT IN AGAIN IN A BROWSER THAT KEEPS NO COOKIE OF THE VAULT\'S BY THEN, ends as the keep begins, with that look\'s own sentence, which ends "It cannot be kept here until this browser does.": EACH ENDING IS SAID AT ITS OWN LOOK AND NOT AT THE OTHER, and nothing is kept', async () => {
        const frame = await sharingFrame();
        const key = brought();
        const { landed, ended } = await broughtWith(frame, key, () => jar.remove(EPOCH));
        const after = { landed, ended, keys: keysIn(own), signs: await signsWith(frame, key) };
        jar.refuses = "writes";
        const again = await keeps(frame, key);
        expect({ after, again, keys: keysIn(own) }).toEqual({ after: { landed: true, ended: NOT_KEPT, keys: 0, signs: "no-key" }, again: NOT_KEPT_BEGINS, keys: 0 });
    });

    it('IN A BROWSER THAT KEEPS NO COOKIE OF THE VAULT\'S, A KEY FILE\'S KEEP ENDS AS IT BEGINS: "..., so the key was not kept here. It cannot be kept here until this browser does." Nothing is written under the key\'s id. THE SAME KEY FILE BROUGHT IN AGAIN THERE ENDS WITH THE SAME SENTENCE: "Try again." is not said at that look. Where the browser drops the cookie\'s write, and where it refuses it with an error; in a frame whose storage is kept apart, and in a frame that shares the vault\'s own storage', async () => {
        const said: unknown[] = [];
        for (const refuses of ["writes", "throws"] as const) {
            for (const shared of [false, true]) {
                fresh();
                const frame = shared ? await sharingFrame() : await open("frame");
                jar.refuses = refuses;
                const key = brought();
                said.push({ refuses, shared, first: await keeps(frame, key), again: await keeps(frame, key), keys: keysIn(frame) });
            }
        }
        const NOTHING_KEPT = { first: NOT_KEPT_BEGINS, again: NOT_KEPT_BEGINS, keys: 0 };
        expect(said).toEqual([
            { refuses: "writes", shared: false, ...NOTHING_KEPT },
            { refuses: "writes", shared: true, ...NOTHING_KEPT },
            { refuses: "throws", shared: false, ...NOTHING_KEPT },
            { refuses: "throws", shared: true, ...NOTHING_KEPT },
        ]);
    });

    it('"Try again." WHERE HER EPOCH COULD NOT BE READ RIGHT AFTER THE WRITE AND ITS COOKIE HAD ONLY GONE: THE SAME KEY FILE BROUGHT IN AGAIN IS KEPT. Her epoch was 5 as the first keep began; the cookie went after that keep had read it and before it wrote. The keep asked again begins her epoch anew, at the clock (enter/epoch.ts `presentEpoch`); the record under the key\'s id then NAMES HER ONCE, AT THAT EPOCH, and the key store signs with the key. After each of the three sentences that look has: the key was not kept here; it is still kept here (the record that lay there named her at 5); it could not be read whether it is. In a frame whose storage is kept apart, and in a frame that shares the vault\'s own storage', async () => {
        vi.spyOn(console, "warn").mockImplementation(() => undefined);
        const said: unknown[] = [];
        for (const shared of [false, true]) {
            for (const fails of [{}, { removal: true }, { removal: true, read: true }] as const) {
                fresh();
                const frame = shared ? await sharingFrame() : await open("frame");
                jar.rewrite(EPOCH, "5");
                const key = brought();
                const { ended, then, lay } = await broughtWith(frame, key, () => void jar.remove(EPOCH), fails);
                const again = await keeps(frame, key);
                const names = [...frame.rows].filter(([id]) => id.startsWith("key:")).map(([, row]) => (row as { broughtFor?: unknown }).broughtFor);
                said.push({ shared, ended, then, lay, again, epochNow: jar.value(EPOCH), names, signs: await signsWith(frame, key) });
            }
        }
        const KEPT_AT_THE_CLOCK = { then: 5, lay: { stamp: 5, stood: false }, again: "kept", epochNow: String(FIRST_EPOCH), names: [[{ account: "alice", epoch: FIRST_EPOCH }]], signs: true };
        expect(said).toEqual([
            { shared: false, ended: NOT_KEPT, ...KEPT_AT_THE_CLOCK },
            { shared: false, ended: NOT_KEPT_STILL, ...KEPT_AT_THE_CLOCK },
            { shared: false, ended: NOT_KEPT_MAYBE, ...KEPT_AT_THE_CLOCK },
            { shared: true, ended: NOT_KEPT, ...KEPT_AT_THE_CLOCK },
            { shared: true, ended: NOT_KEPT_STILL, ...KEPT_AT_THE_CLOCK },
            { shared: true, ended: NOT_KEPT_MAYBE, ...KEPT_AT_THE_CLOCK },
        ]);
    });

    it("HER EPOCH READS A LOWER NUMBER RIGHT AFTER THE WRITE THAN IT READ BEFORE THE KEEP (its cookie was written anew meanwhile): it is not the epoch that was read, and the keep ends as where she was signed out meanwhile: with the sentence a keep has where what is kept changed under it, no record under the key's id, and nothing signed with the key", async () => {
        const frame = await sharingFrame();
        jar.rewrite(EPOCH, "5");
        const key = brought();
        const { landed, ended, then } = await broughtWith(frame, key, () => jar.rewrite(EPOCH, "2"));
        expect({ landed, then, ended, keys: keysIn(own), signs: await signsWith(frame, key) }).toEqual({ landed: true, then: 5, ended: KEPT_MEANWHILE, keys: 0, signs: "no-key" });
    });

    it("THE STORE FAILS WHERE THE KEY JUST WRITTEN IS TO BE TAKEN OUT AGAIN: the keep ends with a sentence that begins as where she was signed out meanwhile and SAYS THAT THE KEY IS STILL KEPT HERE, not with the store's words and not with \"the key was not kept this time\", and what is warned of names the account and no key; the record that still lies there names her at her epoch as it read before the keep, which her epoch has moved past (keystore.ts `keptStands`). ASKED TO SIGN WITH THAT KEY THEN (`ks/sign`): IN A FRAME WHOSE STORAGE IS KEPT APART the key store signs nothing, and the record is there no longer. IN A FRAME THAT SHARES THE VAULT'S OWN STORAGE IT SIGNS, and the record stays; the first page of the vault that starts takes the record away (keystore.ts `forgetStaleKeys`), and nothing is signed with the key after that", async () => {
        const warned = vi.spyOn(console, "warn").mockImplementation(() => undefined);
        const said: unknown[] = [];
        {
            const key = brought();
            const { landed, ended, then, lay } = await broughtWith(signIn, key, () => signOut(elsewhere), { removal: true });
            const lies = { landed, ended, keys: keysIn(signIn), then, lay, epochNow: jar.value(EPOCH) };
            said.push({ where: "a frame kept apart", ...lies, signs: await signsWith(signIn, key), keysThen: keysIn(signIn) });
        }
        {
            fresh();
            const frame = await sharingFrame();
            const key = brought();
            const { landed, ended, then, lay } = await broughtWith(frame, key, () => signOut(elsewhere), { removal: true });
            const lies = { landed, ended, keys: keysIn(own), then, lay, epochNow: jar.value(EPOCH) };
            const signs = await signsWith(frame, key);
            const keysThen = keysIn(own);
            // (What a page of the vault does as it starts: own-page.ts.)
            const gone = await inPlace(own, () => own.keystore.forgetStaleKeys(own.epoch.epochs()));
            said.push({ where: "the vault's own storage", ...lies, signs, keysThen, gone, signsAfter: await signsWith(frame, key), keysAfter: keysIn(own) });
        }
        expect(said).toEqual([
            { where: "a frame kept apart", landed: true, ended: KEPT_MEANWHILE_STILL, keys: 1, then: FIRST_EPOCH, lay: { stamp: FIRST_EPOCH, stood: false }, epochNow: String(RAISED_FIRST), signs: "no-key", keysThen: 0 },
            {
                where: "the vault's own storage",
                landed: true,
                ended: KEPT_MEANWHILE_STILL,
                keys: 1,
                then: FIRST_EPOCH,
                lay: { stamp: FIRST_EPOCH, stood: false },
                epochNow: String(RAISED_FIRST),
                signs: true,
                keysThen: 1,
                gone: ["alice"],
                signsAfter: "no-key",
                keysAfter: 0,
            },
        ]);
        expect(warned.mock.calls).toEqual([WARNED, WARNED]);
    });

    /** THE TWO STATES A KEEP IS IN WHERE HER EPOCH IS NOT THE ONE IT READ, each by what is done between the keep's look at her epoch and its write. */
    const STATES = [
        ["signed out meanwhile", () => signOut(elsewhere)],
        ["her epoch cannot be read", () => void jar.remove(EPOCH)],
    ] as const;
    /**
     * A key file's key, made up here, is brought in for alice IN A BROWSER NOBODY USED BEFORE, in a frame of its own
     * that is kept apart, or in one that shares the vault's own storage (`shared`); `between` and `fails` as
     * `broughtWith` has them. `said`: how the keep ended, and how many keys that storage keeps then.
     */
    const closedWith = async (between: () => Promise<unknown> | void, fails: Fails, shared = false) => {
        fresh();
        const frame = shared ? await sharingFrame() : await open("frame");
        const key = brought();
        const { landed, ended } = await broughtWith(frame, key, between, fails);
        return { frame, key, said: { landed, ended, keys: keysIn(frame) } };
    };

    it('WHERE THE KEY\'S OWN REMOVAL FAILED, WHAT THE KEEP SAYS OF THE KEY IS WHAT THE STORE ANSWERED ONCE THE PLACE WAS CLOSED, in each of its two states (she was signed out meanwhile; her epoch cannot be read any more). ITS RECORD IS READ TO BE THERE: "it is still kept here". THAT READ FAILED TOO: "it may still be kept here"; the read\'s failure is in no sentence, AND IS WARNED OF after the close\'s, naming the account and no key. In a frame whose storage is kept apart; AND, WHERE HER EPOCH CANNOT BE READ, IN A FRAME THAT SHARES THE VAULT\'S OWN STORAGE TOO: the record that still lies there signs, and the first page of the vault that starts takes it away (an epoch that cannot be read counts as behind: keystore.ts `forgetStaleKeys`), after which nothing is signed with the key', async () => {
        const warned = vi.spyOn(console, "warn").mockImplementation(() => undefined);
        const said: Record<string, unknown> = {};
        for (const [state, between] of STATES) {
            said[state] = {
                removal: (await closedWith(between, { removal: true })).said,
                removalAndTheRead: (await closedWith(between, { removal: true, read: true })).said,
            };
        }
        {
            const cannotBeRead = STATES[1][1];
            const { frame, key, said: lies } = await closedWith(cannotBeRead, { removal: true }, true);
            const signs = await signsWith(frame, key);
            // (What a page of the vault does as it starts: own-page.ts.)
            const gone = await inPlace(own, () => own.keystore.forgetStaleKeys(own.epoch.epochs()));
            said["her epoch cannot be read, in the vault's own storage"] = {
                removal: { ...lies, signs, gone, signsAfter: await signsWith(frame, key), keysAfter: keysIn(own) },
                removalAndTheRead: (await closedWith(cannotBeRead, { removal: true, read: true }, true)).said,
            };
        }
        expect(said).toEqual({
            "signed out meanwhile": {
                removal: { landed: true, ended: KEPT_MEANWHILE_STILL, keys: 1 },
                removalAndTheRead: { landed: true, ended: KEPT_MEANWHILE_MAYBE, keys: 1 },
            },
            "her epoch cannot be read": {
                removal: { landed: true, ended: NOT_KEPT_STILL, keys: 1 },
                removalAndTheRead: { landed: true, ended: NOT_KEPT_MAYBE, keys: 1 },
            },
            "her epoch cannot be read, in the vault's own storage": {
                removal: { landed: true, ended: NOT_KEPT_STILL, keys: 1, signs: true, gone: ["alice"], signsAfter: "no-key", keysAfter: 0 },
                removalAndTheRead: { landed: true, ended: NOT_KEPT_MAYBE, keys: 1 },
            },
        });
        expect(warned.mock.calls).toEqual([CLOSE, CLOSE_AND_READ, CLOSE, CLOSE_AND_READ, CLOSE, CLOSE_AND_READ].flat());
    });

    it('WHERE ANOTHER PART OF THE CLOSE FAILED, THE KEEP GOES BY WHAT IS READ UNDER THE KEY\'S ID ONCE THE PLACE WAS CLOSED, NOT BY WHICH PART FAILED, in each of its two states. THE KEY\'S RECORD IS GONE: the words the keep has where all of it was closed. THE SAME WHERE THE PART THAT FAILED WAS ANOTHER KEY RECORD OF HERS, tried before this one: this key\'s record is taken out all the same (keystore.ts `forgetAccountKey`), and the other stays. THE SAME WHERE THE RECORD UNDER THE KEY\'S ID IS ANOTHER ACCOUNT\'S BY THEN (the same key was kept for bob while the place was being closed): it is not hers, and the keep says of her key what it says of one that was taken out. AND WHERE THAT READ FAILED: "it may still be kept here", the record being gone, and the read\'s failure is warned of after the close\'s', async () => {
        const warned = vi.spyOn(console, "warn").mockImplementation(() => undefined);
        /**
         * ANOTHER KEY FILE'S KEY WAS KEPT FOR HER BEFORE, in a frame of its own, kept apart, in a browser nobody used
         * before, and the store fails where THAT record is taken out. It was written first, and the stand-in lists the
         * rows in the order they were written: it is tried before this keep's record. How this keep ended, how many
         * keys the frame keeps then, and whether the other record is one of them.
         */
        const withAnotherKeyOfHers = async (between: () => Promise<unknown> | void) => {
            fresh();
            const frame = await open("frame");
            expect(await keeps(frame, brought()), "the other key is kept for her first").toBe("kept");
            const [others] = [...frame.rows.keys()].filter((id) => id.startsWith("key:"));
            const { landed, ended } = await broughtWith(frame, brought(), between, { removalAt: others });
            return { landed, ended, keys: keysIn(frame), theOtherStays: frame.rows.has(others) };
        };
        /**
         * THE SAME KEY IS KEPT FOR BOB in that frame, to its end, right before the store fails at the other part of the
         * close; `bobs` is how that keep ended (no key's name is shown).
         */
        const keptForBobMeanwhile = async (between: () => Promise<unknown> | void) => {
            fresh();
            const frame = await open("frame");
            const key = brought();
            let bobs: unknown;
            const keepForBob = async () => {
                bobs = await keeps(frame, key, "bob");
            };
            const { landed, ended } = await broughtWith(frame, key, between, { vaults: keepForBob });
            return { landed, ended, keys: keysIn(frame), bobs };
        };
        const said: Record<string, unknown> = {};
        for (const [state, between] of STATES) {
            said[state] = {
                anotherPart: (await closedWith(between, { vaults: true })).said,
                anotherKeyRecordOfHers: await withAnotherKeyOfHers(between),
                anotherPartAndTheKeyIsBobs: await keptForBobMeanwhile(between),
                anotherPartAndTheRead: (await closedWith(between, { vaults: true, read: true })).said,
            };
        }
        expect(said).toEqual({
            "signed out meanwhile": {
                anotherPart: { landed: true, ended: KEPT_MEANWHILE, keys: 0 },
                anotherKeyRecordOfHers: { landed: true, ended: KEPT_MEANWHILE, keys: 1, theOtherStays: true },
                anotherPartAndTheKeyIsBobs: { landed: true, ended: KEPT_MEANWHILE, keys: 1, bobs: "kept" },
                anotherPartAndTheRead: { landed: true, ended: KEPT_MEANWHILE_MAYBE, keys: 0 },
            },
            "her epoch cannot be read": {
                anotherPart: { landed: true, ended: NOT_KEPT, keys: 0 },
                anotherKeyRecordOfHers: { landed: true, ended: NOT_KEPT, keys: 1, theOtherStays: true },
                anotherPartAndTheKeyIsBobs: { landed: true, ended: NOT_KEPT, keys: 1, bobs: "kept" },
                anotherPartAndTheRead: { landed: true, ended: NOT_KEPT_MAYBE, keys: 0 },
            },
        });
        expect(warned.mock.calls).toEqual([CLOSE, CLOSE, CLOSE, CLOSE_AND_READ, CLOSE, CLOSE, CLOSE, CLOSE_AND_READ].flat());
    });

    it('"Try again." WHERE SHE WAS SIGNED OUT MEANWHILE AND THE KEY WAS NOT TAKEN OUT: THE SAME KEY FILE BROUGHT IN AGAIN IS KEPT. The record that lay there named her at her epoch as it read before the first keep, which did not stand; the record under the key\'s id then NAMES HER ONCE, AT HER EPOCH AS IT READS NOW, and the key store signs with the key. After the keep that said the key is still kept here, and after the one that could not read whether it is; in a frame whose storage is kept apart, and in a frame that shares the vault\'s own storage', async () => {
        vi.spyOn(console, "warn").mockImplementation(() => undefined);
        const said: unknown[] = [];
        for (const shared of [false, true]) {
            for (const fails of [{ removal: true }, { removal: true, read: true }] as const) {
                fresh();
                const frame = shared ? await sharingFrame() : await open("frame");
                const key = brought();
                const { ended, lay } = await broughtWith(frame, key, () => signOut(elsewhere), fails);
                const again = await keeps(frame, key);
                const names = [...frame.rows].filter(([id]) => id.startsWith("key:")).map(([, row]) => (row as { broughtFor?: unknown }).broughtFor);
                said.push({ shared, ended, lay, epochNow: jar.value(EPOCH), again, names, signs: await signsWith(frame, key) });
            }
        }
        const NAMED_ONCE_NOW = { lay: { stamp: FIRST_EPOCH, stood: false }, epochNow: String(RAISED_FIRST), again: "kept", names: [[{ account: "alice", epoch: RAISED_FIRST }]], signs: true };
        expect(said).toEqual([
            { shared: false, ended: KEPT_MEANWHILE_STILL, ...NAMED_ONCE_NOW },
            { shared: false, ended: KEPT_MEANWHILE_MAYBE, ...NAMED_ONCE_NOW },
            { shared: true, ended: KEPT_MEANWHILE_STILL, ...NAMED_ONCE_NOW },
            { shared: true, ended: KEPT_MEANWHILE_MAYBE, ...NAMED_ONCE_NOW },
        ]);
    });

    it('WHERE THE KEY FILE\'S KEY IS HER OWN KEY, KEPT HERE ALREADY AS HER PASSKEY MADE IT, THE SAME KEY FILE BROUGHT IN AGAIN LEAVES HER OWN RECORD AS IT WAS. She is signed out while the file is being kept and the key is not taken out: "... it is still kept here. Try again." Brought in again, the keep answers the key\'s name; her own record names nobody it was brought in for and KEEPS THE STAMP IT HAD (keystore.ts `keepBroughtKey`: her own record gains nothing), which her epoch has moved past. So no key of hers stands here, and the key store signs nothing with it. IN A FRAME WHOSE STORAGE IS KEPT APART the record goes at the request to sign. IN A FRAME THAT SHARES THE VAULT\'S OWN STORAGE her vault there was locked as the place was closed, and the request to sign is refused for that; the first page of the vault that starts takes the record away', async () => {
        vi.spyOn(console, "warn").mockImplementation(() => undefined);
        /** She signs in with her passkey in `place`: her own key is kept there, and on the vault's own page her vault is made and opened. */
        const signsIn = (place: Place) => inPlace(place, async () => place.ops.adopt(await used(place), "alice", 0n, 0n, await place.ops.unlockBegins("alice"), true));
        /** Each key record `place` keeps: whose own it is, its stamp, and whom it says it was brought in for. */
        const records = (place: Place) =>
            [...place.rows]
                .filter(([id]) => id.startsWith("key:"))
                .map(([, row]) => row as { account?: string; epoch?: number; broughtFor?: unknown })
                .map((row) => ({ own: row.account, stamp: row.epoch, broughtFor: row.broughtFor ?? "nobody" }));
        const said: unknown[] = [];
        {
            await signsIn(signIn);
            const key = signingKey();
            const { ended } = await broughtWith(signIn, key, () => signOut(elsewhere), { removal: true });
            const again = await keeps(signIn, key);
            said.push({ where: "a frame kept apart", ended, again, records: records(signIn), epochNow: jar.value(EPOCH), stands: await stands(signIn), signs: await signsWith(signIn, key), keysThen: keysIn(signIn) });
        }
        {
            fresh();
            const frame = await sharingFrame();
            await signsIn(own);
            const key = signingKey();
            const { ended } = await broughtWith(frame, key, () => signOut(elsewhere), { removal: true });
            const again = await keeps(frame, key);
            const lies = { ended, again, records: records(own), epochNow: jar.value(EPOCH), stands: await stands(own), vaultOpen: await isOpen(), signs: await signsWith(frame, key), keysThen: keysIn(own) };
            // (What a page of the vault does as it starts: own-page.ts.)
            const gone = await inPlace(own, () => own.keystore.forgetStaleKeys(own.epoch.epochs()));
            said.push({ where: "the vault's own storage", ...lies, gone, signsAfter: await signsWith(frame, key), keysAfter: keysIn(own) });
        }
        const HER_OWN_AS_IT_WAS = { ended: KEPT_MEANWHILE_STILL, again: "kept", records: [{ own: "alice", stamp: FIRST_EPOCH, broughtFor: "nobody" }], epochNow: String(RAISED_FIRST), stands: false };
        expect(said).toEqual([
            { where: "a frame kept apart", ...HER_OWN_AS_IT_WAS, signs: "no-key", keysThen: 0 },
            { where: "the vault's own storage", ...HER_OWN_AS_IT_WAS, vaultOpen: false, signs: "locked", keysThen: 1, gone: ["alice"], signsAfter: "no-key", keysAfter: 0 },
        ]);
    });
});
