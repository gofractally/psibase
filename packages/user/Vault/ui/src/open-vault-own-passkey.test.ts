// @vitest-environment node
// AN OPEN VAULT TAKES AS THE ACCOUNT'S PASSKEY ONLY ONE WHOSE KEY THE CHAIN NAMES (session.ts `openWith`, `foundOwn`).
//
// A vault that is open has its secret at hand, and gives a passkey that opens none of its wrappers one of its own:
// the account's passkey was replaced, and from then on the new one opens the vault (gofractally/psibase#2334, section
// 10). The use of a passkey for the vault's own page is also the proof that its holder asks for what that page then
// does. So a passkey that opens no wrapper is given one, and the proof, only where it was FOUND TO BE THE ACCOUNT'S BY
// THE KEY: it makes the signing key the chain names for the account, at the numbers the chain has (passkey/whose.ts
// `whoseIs`), the chain's record having been read. What the passkey says of itself decides nothing here. Where the
// record cannot be read, nothing is added and nothing is proved. A passkey that opens a wrapper is the vault's own and
// needs no such test.
//
// WHO SAYS THAT IT WAS FOUND. The vault's own unlock reads the chain itself (passkey/ops.ts `openOwnWith`). The page
// on the way into an app says whether it read the chain (enter/page.ts; `adopt`). The frame's two requests (`pk/adopt`,
// `pk/open-vault`) are made by the sign-in page once it found the passkey to make the account's key, and the frame
// takes them from that origin alone. No other opening says it: a sign-up's passkey is never the account's.
//
// AND A KEY IS KEPT AS THE ACCOUNT'S ONLY WHERE THE PASSKEY WAS FOUND TO BE THE ACCOUNT'S OR IT OPENED THE VAULT HERE
// (`adopt`). A passkey nobody tested leaves nothing behind, at an open vault and at a locked one.
//
// AND WHERE THIS BROWSER KEEPS NO VAULT OF THE ACCOUNT, ONE IS MADE ONLY WITH A PASSKEY THAT WAS FOUND TO BE THE
// ACCOUNT'S (session.ts `openWith`): by the same word of the same callers. The vault's own unlock asks the chain before
// it makes anything, and says which answer it had; before the passkey is asked for it asks once, and stops where the
// node refuses (passkey/ops.ts `openOwnWith`, `beginUnlock`). The last three groups.
//
// THE STORE IS THE REAL ONE over the stand-in the vault's tests share (browser.testkit.ts); the test keeps the vault's
// rows itself.
import { bytesToHex } from "@noble/hashes/utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { fakeIndexedDBOver, fakeJar } from "./browser.testkit";
import { accountNumber } from "./derive";
import { enterNotOpened, ownUnlockSays } from "./opened-with-words";
import { activeSecret, ownerSecret, publicKeyHex, rootOfSeed, seedOf, vaultSecretOf, vaultWrapKey } from "./passkey/account-keys";
import { userIdFor } from "./passkey/labels";
import type { VaultRecord } from "./store";
import { type OpenedHow, openVault } from "./vault.testkit";

const CHAIN = new Uint8Array(32).fill(7);
const ID = `${bytesToHex(CHAIN)}:alice`;

/** The vault's rows, as its storage keeps them. */
let rows: Map<string, unknown>;
/** Told the id of each of the vault's rows as it is about to be read. */
let reads: ((id: string) => void) | undefined;
/** How many times the vault's own unlock asked for the chain's record of alice (`ownUnlock`). */
let chainAsked: number;
let session: typeof import("./session");
let store: typeof import("./store");
let ops: typeof import("./passkey/ops");
let passkeys: typeof import("./passkey/passkey");
let epoch: typeof import("./enter/epoch");

beforeEach(async () => {
    // (The vault's own page: its window is the top one.)
    const window: Record<string, unknown> = {};
    window.top = window;
    vi.stubGlobal("window", window);
    vi.stubGlobal("document", fakeJar().document());
    vi.stubGlobal("fetch", async (url: string) => (url === "/common/chainid" ? new Response(JSON.stringify(bytesToHex(CHAIN))) : new Response("", { status: 404 })));
    vi.resetModules();
    rows = new Map();
    reads = undefined;
    chainAsked = 0;
    vi.stubGlobal(
        "indexedDB",
        fakeIndexedDBOver(rows, (id) => reads?.(id)),
    );
    session = await import("./session");
    store = await import("./store");
    ops = await import("./passkey/ops");
    passkeys = await import("./passkey/passkey");
    epoch = await import("./enter/epoch");
});
afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
});

/** What a passkey makes for alice: her vault's wrap key and P, as passkey/ops.ts `openVaultWith` makes them. */
const passkey = (secret: number) => {
    const root = rootOfSeed(CHAIN, seedOf(CHAIN, new Uint8Array(32).fill(secret)));
    const n = accountNumber("alice");
    return { key: vaultWrapKey(CHAIN, root, n), p: vaultSecretOf(CHAIN, root, n), credentialId: new Uint8Array(16).fill(secret) };
};
/** The passkey alice's vault is made with; the one her account was given later; and a passkey that is not hers. */
const OWN = 0x2a;
const LATER = 0x2b;
const STRANGER = 0x3d;

const record = () => rows.get(ID) as VaultRecord | undefined;
/** Alice's record as the storage keeps it now: a copy, to compare with later. */
const copied = () => structuredClone(record());
/**
 * Alice's vault is made or opened with what the passkey `secret` makes, through the door the vault's tests share. (A
 * first vault is made only where the opening is told the passkey was found to be hers: each setup says so.)
 */
const opened = (secret: number, how: OpenedHow = {}) => {
    const k = passkey(secret);
    return openVault(session, store, "alice", k.key, k.credentialId, { derived: k.p, ...how });
};
/** Whether the passkey was just used for the vault's own page, as that page asks before it shows or destroys anything. */
const proved = () => session.isProved("alice");
/** How `run` ended: what it answered, or the words it failed with. */
const ending = (run: Promise<unknown>): Promise<unknown> =>
    run.then(
        (answered) => answered,
        (e: unknown) => (e instanceof Error ? e.message : String(e)),
    );
/**
 * What a use of the passkey `secret` unlocks, as the vault's pages have it after the passkey's answer. `says`: the
 * account the passkey says it is for (its user id); it says nothing where none is given.
 */
const used = (secret: number, says?: string) =>
    passkeys.unlockWith({
        credentialId: new Uint8Array(16).fill(secret),
        secret: new Uint8Array(32).fill(secret),
        secretIs: "answer",
        ...(says ? { userId: userIdFor(says, bytesToHex(CHAIN)) } : {}),
    });
/** The chain's record of alice, her keys being those the passkey `secret` makes (passkey/whose.ts reads it). */
const chainNaming = (secret: number) => {
    const root = rootOfSeed(CHAIN, seedOf(CHAIN, new Uint8Array(32).fill(secret)));
    const n = accountNumber("alice");
    return { owner: { key: publicKeyHex(ownerSecret(CHAIN, root, n, 0n)), seq: 0n }, active: { key: publicKeyHex(activeSecret(CHAIN, root, n, 0n, 0n)), seq: 0n } };
};
/**
 * The chain's record of alice cannot be read (the node does not answer); the node refuses the read (it does not know
 * this browser); and the chain answers that it has no account alice.
 */
const UNREAD = "unread";
const REFUSED = "refused";
const NO_ACCOUNT = "no such account";
/** The network the pages are of, as they name it to a person. */
const NET = "net.test";
/** What the chain says of alice: her record, or one of the three words above. */
type ChainSays = ReturnType<typeof chainNaming> | typeof UNREAD | typeof REFUSED | typeof NO_ACCOUNT;
/** The read of alice's record as the vault's own unlock is handed it: each ask is counted, and answered as `chain` says. */
const reading = async (chain: ChainSays) => {
    // (The refusal as the read itself throws it, of the modules this test loaded.)
    const { NotSignedIn } = await import("./cli-login/chain-record");
    return async () => {
        ++chainAsked;
        if (chain === REFUSED) throw new NotSignedIn();
        if (chain === UNREAD) throw new Error("the node did not answer");
        return chain === NO_ACCOUNT ? undefined : chain;
    };
};
/**
 * THE VAULT'S OWN UNLOCK, THE PASSKEY USED FOR THE VAULT'S OWN PAGE, with what the passkey `secret` unlocked
 * (passkey/ops.ts `beginUnlock`): what became of it. `chain`: alice's record as the chain has it, `UNREAD`, `REFUSED`
 * or `NO_ACCOUNT`. `says`: the account the passkey says it is for.
 */
const ownUnlock = async (secret: number, chain: ChainSays, says?: string) => {
    const begun = await ops.beginUnlock("alice");
    const kept = await used(secret, says);
    try {
        return await begun.openOwn(kept, true, await reading(chain));
    } finally {
        kept.wipe();
    }
};
/**
 * THE LOOK BEFORE THE PASSKEY IS ASKED FOR (passkey/ops.ts `beginUnlock`, `refusedFirst`): whether the vault's own
 * unlock stops there, the node having refused the read of alice's record.
 */
const refusedFirst = async (chain: ChainSays) => (await ops.beginUnlock("alice")).refusedFirst(await reading(chain));
/**
 * THE OPENING OF A SIGN-IN, AND OF THE PAGE ON THE WAY INTO AN APP (passkey/ops.ts `adopt`), with what the passkey
 * `secret` unlocked: what the vault says became of alice's vault. `foundOwn`: what the caller says it found.
 */
const signedIn = async (secret: number, foundOwn: boolean, says?: string) => {
    const begun = await ops.unlockBegins("alice");
    const kept = await used(secret, says);
    return (await ops.adopt(kept, "alice", 0n, 0n, begun, foundOwn).finally(() => kept.wipe())).vault;
};
/**
 * WHAT THE VAULT KEEPS OF ALICE'S SIGNING KEYS: whether it answers that it keeps one that stands, as the sign-in
 * page asks it (`pk/keeps-account-key`), and the keys in its store, each with its mark that the vault here was not
 * opened by the passkey it is from (keystore.ts `apart`).
 */
const keys = async () => ({
    keeps: ((await ops.passkeyOp({ op: "pk/keeps-account-key", account: "alice" })) as { kept: boolean }).kept,
    kept: [...rows.entries()].filter(([id]) => id.startsWith("key:")).map(([, row]) => ({ apart: (row as { apart?: boolean }).apart === true })),
});
const NO_KEY = { keeps: false, kept: [] };
const LOCKED_MEANWHILE = "The vault was locked while it was being opened. Use the passkey again.";

/** What the page says where the chain's record of alice was read and names a signing key the passkey does not make; and where it names no key for the name. */
const NOT_ITS_KEY = { title: "Not a key this passkey makes", detail: "The signing key alice has on the network is not one this passkey makes. Sign in to alice the way it was set up.", again: true, file: false };
const NO_KEY_RECORD = { title: "No key controls alice", detail: "There is no account named alice that a key controls.", again: false, file: false };
/** Whether alice's vault here has what a backup file is checked against, as the pages ask before they offer the file. */
const checkable = () => store.hasCheck(record());
/** Whether alice's vault is open here now, as the pages look after the vault's answer. */
const openNow = async () => (await session.ownStateOf("alice")) === "unlocked";

describe("THE VAULT'S OWN UNLOCK AT AN OPEN VAULT, the passkey used for the vault's own page (passkey/ops.ts `openOwnWith`)", () => {
    it("A PASSKEY THAT OPENS NO WRAPPER AND DOES NOT MAKE THE KEY THE CHAIN NAMES FOR ALICE: nothing is added, nothing is proved, the record is as it was, and the page says that her signing key is not one this passkey makes", async () => {
        await opened(OWN, { foundOwn: true });
        const before = copied();
        const outcome = await ownUnlock(STRANGER, chainNaming(OWN));
        expect([outcome, record(), await proved()]).toEqual([{ outcome: "not-its-passkey", read: true }, before, false]);
        expect(ownUnlockSays(outcome, false, "alice", checkable(), await openNow(), NET)).toEqual(NOT_ITS_KEY);
    });

    it.each(["alice", "bob"])("WHAT THE PASSKEY SAYS OF ITSELF DECIDES NOTHING HERE: one that says %s and does not make the key the chain names is given nothing, and the page says that her signing key is not one this passkey makes", async (says) => {
        await opened(OWN, { foundOwn: true });
        const before = copied();
        const outcome = await ownUnlock(LATER, chainNaming(OWN), says);
        expect([outcome, record(), await proved()]).toEqual([{ outcome: "not-its-passkey", read: true }, before, false]);
        expect(ownUnlockSays(outcome, false, "alice", checkable(), await openNow(), NET)).toEqual(NOT_ITS_KEY);
    });

    it("THE CHAIN ANSWERS THAT IT HAS NO ACCOUNT ALICE: a passkey that says alice is given nothing, for no key is named that it could make. THE ANSWER SAYS THAT THE RECORD WAS READ AND NAMES NO KEY, and the page says that, with no other try", async () => {
        await opened(OWN, { foundOwn: true });
        const before = copied();
        const outcome = await ownUnlock(LATER, NO_ACCOUNT, "alice");
        expect([outcome, record(), await proved()]).toEqual([{ outcome: "not-its-passkey", read: true, none: true }, before, false]);
        expect(ownUnlockSays(outcome, false, "alice", checkable(), await openNow(), NET)).toEqual(NO_KEY_RECORD);
    });

    it.each([undefined, "alice"])("THE CHAIN'S RECORD OF ALICE CANNOT BE READ: nothing is added and nothing is proved (the passkey says %s), and the page says that the passkey could not be checked, not that it is another's", async (says) => {
        await opened(OWN, { foundOwn: true });
        const before = copied();
        const outcome = await ownUnlock(LATER, UNREAD, says);
        expect([outcome, record(), await proved()]).toEqual([{ outcome: "not-checked" }, before, false]);
        expect(ownUnlockSays(outcome, false, "alice", checkable(), await openNow(), NET)).toEqual({
            title: "This passkey could not be checked",
            detail: "alice's keys could not be read from the network just now, so the vault was not opened.",
            again: true,
            file: false,
        });
    });

    it.each([undefined, "alice"])("THE NODE REFUSES THE READ OF ALICE'S RECORD (it does not know this browser): nothing is added and nothing is proved (the passkey says %s), and THE ANSWER SAYS THAT IT WAS REFUSED, apart from a read that could not be made: the page says that this browser is not signed in, and offers signing in and no other try", async (says) => {
        await opened(OWN, { foundOwn: true });
        const before = copied();
        const outcome = await ownUnlock(LATER, REFUSED, says);
        expect([outcome, chainAsked, record(), await proved()]).toEqual([{ outcome: "refused" }, 1, before, false]);
        expect(ownUnlockSays(outcome, false, "alice", checkable(), await openNow(), NET)).toEqual({
            title: "This passkey could not be checked",
            detail: "This browser is not signed in to net.test, so alice cannot be checked with the network. Sign in to alice first.",
            again: false,
            file: false,
            signIn: true,
        });
    });

    it("ALICE'S PASSKEY WAS REPLACED AND THE CHAIN NAMES THE NEW PASSKEY'S KEY: the open vault gives it its wrapper beside the old one, and its use is the proof. Locked again, each of the two opens the vault by itself, the chain unread", async () => {
        await opened(OWN, { foundOwn: true });
        expect([await ownUnlock(LATER, chainNaming(LATER)), record()!.wrappers.length, await proved()]).toEqual([{ outcome: "unlocked" }, 2, true]);
        await store.lock(ID);
        const later = await ownUnlock(LATER, UNREAD);
        await store.lock(ID);
        expect([later, await ownUnlock(OWN, UNREAD), record()!.wrappers.length]).toEqual([{ outcome: "unlocked" }, { outcome: "unlocked" }, 2]);
    });

    it("THE PASSKEY THAT OPENS A WRAPPER IS THE VAULT'S OWN: it needs no word of the chain, the chain is not asked, and its use is the proof", async () => {
        await opened(OWN, { foundOwn: true });
        expect([await ownUnlock(OWN, UNREAD), record()!.wrappers.length, await proved(), chainAsked]).toEqual([{ outcome: "unlocked" }, 1, true, 0]);
    });
});

describe("THE OPENING OF A SIGN-IN AND OF THE PAGE ON THE WAY INTO AN APP TAKES ITS CALLER'S WORD (passkey/ops.ts `adopt`)", () => {
    it("THE CALLER DID NOT READ THE CHAIN (enter/page.ts, a vault kept here): at an OPEN vault a passkey that opens no wrapper is given none, and NO KEY IS KEPT of it. The vault answers that it opens nothing, the record is as it was, and the page says the account could not be checked", async () => {
        await opened(OWN, { foundOwn: true });
        const before = copied();
        expect([await signedIn(LATER, false), record(), await keys()]).toEqual(["wrong-passkey", before, NO_KEY]);
        expect(enterNotOpened("alice", "unread", await openNow(), checkable(), NET, record() !== undefined)).toEqual({
            title: "Could not check the account",
            detail: "Could not ask the network which keys alice has now. Try again.",
            again: true,
            file: false,
        });
    });

    it("THE CALLER DID NOT READ THE CHAIN, A LOCKED VAULT KEPT HERE, AND THE PASSKEY OPENS NO WRAPPER: NO KEY IS KEPT of a passkey nobody tested. The record is as it was, and the page says what it says of an earlier passkey's vault, and offers the vault's backup file, which opens it here", async () => {
        await opened(OWN, { foundOwn: true });
        await store.lock(ID);
        const before = copied();
        expect([await signedIn(LATER, false), record(), await keys()]).toEqual(["wrong-passkey", before, NO_KEY]);
        expect(enterNotOpened("alice", "unread", await openNow(), checkable(), NET, record() !== undefined)).toEqual({
            title: "The vault was not opened",
            detail: "alice's vault in this browser was made with an earlier passkey of the account. Its backup file opens it.",
            again: false,
            file: true,
        });
    });

    it("THE CALLER FOUND THE PASSKEY TO BE ALICE'S, A LOCKED VAULT KEPT HERE THAT IT DOES NOT OPEN (her passkey was replaced): her key is kept, marked as one whose passkey did not open the vault here, and the record is as it was", async () => {
        await opened(OWN, { foundOwn: true });
        await store.lock(ID);
        const before = copied();
        expect([await signedIn(LATER, true), record(), await keys()]).toEqual(["wrong-passkey", before, { keeps: true, kept: [{ apart: true }] }]);
    });

    it("THE CALLER DID NOT READ THE CHAIN, AND THE PASSKEY OPENS A WRAPPER: the vault's own passkey opens it, as ever, and her key is kept", async () => {
        await opened(OWN, { foundOwn: true });
        await store.lock(ID);
        expect([await signedIn(OWN, false), record()!.wrappers.length, await session.ownStateOf("alice"), await keys()]).toEqual(["unlocked", 1, "unlocked", { keeps: true, kept: [{ apart: false }] }]);
    });

    it("THE CALLER DID NOT FIND THE PASSKEY TO BE ALICE'S, AND THERE IS NO VAULT HERE (enter/page.ts, the chain's record not read or naming no key): NO VAULT IS MADE, whatever the passkey says of itself, and NO KEY IS KEPT. The page says the account could not be checked, and nothing of a vault made with an earlier passkey", async () => {
        expect([await signedIn(OWN, false, "alice"), record(), await keys()]).toEqual(["wrong-passkey", undefined, NO_KEY]);
        expect(enterNotOpened("alice", "unread", await openNow(), checkable(), NET, record() !== undefined)).toEqual({
            title: "Could not check the account",
            detail: "Could not ask the network which keys alice has now. Try again.",
            again: true,
            file: false,
        });
    });

    it("THE CALLER FOUND THE PASSKEY TO MAKE THE KEY THE CHAIN NAMES, AND THERE IS NO VAULT HERE: the vault is made with it, and her key is kept", async () => {
        expect([await signedIn(OWN, true), record()!.wrappers.length, await session.ownStateOf("alice"), await keys()]).toEqual(["created", 1, "unlocked", { keeps: true, kept: [{ apart: false }] }]);
    });

    it("THE CALLER FOUND THE PASSKEY TO MAKE THE KEY THE CHAIN NAMES: the open vault gives it its wrapper, and her key is kept", async () => {
        await opened(OWN, { foundOwn: true });
        expect([await signedIn(LATER, true), record()!.wrappers.length, await keys()]).toEqual(["unlocked", 2, { keeps: true, kept: [{ apart: false }] }]);
    });

    it("ALICE IS SIGNED OUT IN ANOTHER PLACE WHILE A PASSKEY NOBODY TESTED IS TRIED AT HER OPEN VAULT (her epoch moves as the opening first reads her record): the opening gives up with the sentence a lock has, her vault here is locked, and no key is kept", async () => {
        await opened(OWN, { foundOwn: true });
        const begun = await ops.unlockBegins("alice");
        const kept = await used(LATER);
        let seen = 0;
        reads = (id) => void (id === ID && ++seen === 1 && epoch.raiseEpoch("alice"));
        const ended = await ending(ops.adopt(kept, "alice", 0n, 0n, begun, false).finally(() => kept.wipe()));
        reads = undefined;
        expect([seen > 0, ended, await session.ownStateOf("alice"), await keys()]).toEqual([true, LOCKED_MEANWHILE, "locked", NO_KEY]);
    });

    it.each(["pk/adopt", "pk/open-vault"] as const)("THE FRAME'S REQUEST %s, which the sign-in page makes once it found the passkey to make the account's key: the open vault gives a replaced passkey its wrapper", async (op) => {
        await opened(OWN, { foundOwn: true });
        const { handle } = await ops.holdAndDescribe(await used(LATER));
        const answered = await ops.passkeyOp(op === "pk/adopt" ? { op, handle, account: "alice", ownerSeq: "0", activeSeq: "0" } : { op, handle, account: "alice" });
        expect([answered, record()!.wrappers.length]).toEqual([expect.objectContaining(op === "pk/adopt" ? { vault: "unlocked" } : { outcome: "unlocked" }), 2]);
    });
});

describe("NO OTHER OPENING SAYS THE PASSKEY WAS FOUND TO BE THE ACCOUNT'S: at an open vault, one that opens no wrapper is given none", () => {
    it.each([
        ["an account's own", { foundOwn: true }],
        ["one a sign-up left, which is not started again", { forNewAccount: true }],
    ])("A SIGN-UP'S PASSKEY, JUST MADE (passkey/page.ts `create`, `signUp`), where the vault kept here is %s: the making fails as where the vault is locked, and the record is as it was", async (_kind, how) => {
        await opened(OWN, how);
        const before = copied();
        const begun = await ops.unlockBegins("alice");
        const kept = await used(LATER, "alice");
        expect([await ending(ops.openVaultWith(kept, "alice", false, begun, true, false).finally(() => kept.wipe())), record()]).toEqual(["wrong-passkey", before]);
    });

    it("THE DOOR ITSELF (session.ts `openWith`): with nothing said the key opens nothing and nothing is proved; said to be found, it is given its wrapper", async () => {
        await opened(OWN, { foundOwn: true });
        const before = copied();
        expect([await ending(opened(LATER, { fresh: true })), record(), await proved()]).toEqual(["wrong-passkey", before, false]);
        expect([await opened(LATER, { foundOwn: true }), record()!.wrappers.length]).toEqual(["unlocked", 2]);
    });
});

describe("WHERE THIS BROWSER KEEPS NO VAULT OF THE ACCOUNT, THE OPENING MAKES ONE ONLY WHERE IT IS TOLD THAT THE PASSKEY WAS FOUND TO BE THE ACCOUNT'S (session.ts `openWith`)", () => {
    it("TOLD NOTHING: the key opens nothing, and no record is made", async () => {
        expect([await ending(opened(OWN)), record()]).toEqual(["wrong-passkey", undefined]);
    });

    it("TOLD THAT THE PASSKEY WAS FOUND TO BE ALICE'S: the vault is made, with its one wrapper and no mark, and it is open", async () => {
        expect([await opened(OWN, { foundOwn: true }), record()!.wrappers.length, record()!.provisional, await openNow()]).toEqual(["created", 1, undefined, true]);
    });

    it("THE VAULT'S OWN UNLOCK, WHICH TAKES WHAT IS HELD FROM THE VAULT'S BACKUP FILE, AND NOTHING IS HELD: the key opens nothing, and no record is made", async () => {
        expect([await ending(opened(OWN, { takesHeld: true })), record()]).toEqual(["wrong-passkey", undefined]);
    });

    it("FOR A NEW ACCOUNT: the vault is made with the mark, as before", async () => {
        expect([await opened(OWN, { forNewAccount: true }), record()!.provisional, record()!.wrappers.length]).toEqual(["created", true, 1]);
    });
});

describe("THE VAULT'S OWN UNLOCK WHERE THIS BROWSER KEEPS NO VAULT OF THE ACCOUNT (passkey/ops.ts `openOwnWith`): the chain is asked before anything is made, and the vault is made only with a passkey that makes the key the chain names", () => {
    /** What the passkey says of itself: that it is alice's, or nothing. */
    const SAYS = ["alice", undefined];

    it.each(SAYS)("THE CHAIN NAMES THE KEY THE PASSKEY MAKES (the passkey says %s): the chain is asked once, the vault is made, and it is open", async (says) => {
        expect([await ownUnlock(OWN, chainNaming(OWN), says), chainAsked, record()?.wrappers.length, await openNow()]).toEqual([{ outcome: "created" }, 1, 1, true]);
    });

    it.each(SAYS)("THE CHAIN NAMES ANOTHER KEY (the passkey says %s): no vault is made, and the page says that her signing key is not one this passkey makes; another passkey may be used", async (says) => {
        const outcome = await ownUnlock(LATER, chainNaming(OWN), says);
        expect([outcome, chainAsked, record()]).toEqual([{ outcome: "not-its-passkey", read: true }, 1, undefined]);
        expect(ownUnlockSays(outcome, false, "alice", checkable(), await openNow(), NET)).toEqual(NOT_ITS_KEY);
    });

    it.each(SAYS)("THE CHAIN ANSWERS THAT IT HAS NO ACCOUNT ALICE (the passkey says %s): no vault is made for a name that no key controls. The answer says that the record was read and names no key, and the page says that, with no other try", async (says) => {
        const outcome = await ownUnlock(OWN, NO_ACCOUNT, says);
        expect([outcome, chainAsked, record()]).toEqual([{ outcome: "not-its-passkey", read: true, none: true }, 1, undefined]);
        expect(ownUnlockSays(outcome, false, "alice", checkable(), await openNow(), NET)).toEqual(NO_KEY_RECORD);
    });

    it.each(SAYS)("THE NODE REFUSES THE READ OF ALICE'S RECORD (the passkey says %s): no vault is made, and THE ANSWER SAYS THAT THE READ WAS REFUSED: the page says that this browser is not signed in, and offers signing in and no other try", async (says) => {
        const outcome = await ownUnlock(OWN, REFUSED, says);
        expect([outcome, chainAsked, record()]).toEqual([{ outcome: "refused" }, 1, undefined]);
        expect(ownUnlockSays(outcome, false, "alice", checkable(), await openNow(), NET)).toEqual({
            title: "This passkey could not be checked",
            detail: "This browser is not signed in to net.test, so alice cannot be checked with the network. Sign in to alice first.",
            again: false,
            file: false,
            signIn: true,
        });
    });

    it.each(SAYS)("THE CHAIN'S RECORD OF ALICE CANNOT BE READ (the passkey says %s): no vault is made, and the answer says that the passkey could not be checked, apart from a read that was refused: the passkey may be used again", async (says) => {
        const outcome = await ownUnlock(OWN, UNREAD, says);
        expect([outcome, chainAsked, record()]).toEqual([{ outcome: "not-checked" }, 1, undefined]);
        expect(ownUnlockSays(outcome, false, "alice", checkable(), await openNow(), NET)).toEqual({
            title: "This passkey could not be checked",
            detail: "alice's keys could not be read from the network just now, so the vault was not opened.",
            again: true,
            file: false,
        });
    });
});

describe("BEFORE THE PASSKEY IS ASKED FOR, THE VAULT'S OWN UNLOCK ASKS THE NODE ONCE WHERE THIS BROWSER KEEPS NOTHING A PASSKEY COULD OPEN OR TAKE (passkey/ops.ts `beginUnlock`, `refusedFirst`): where the node refuses, it stops there", () => {
    it("NO VAULT IS KEPT AND NOTHING IS HELD FROM A BACKUP FILE, AND THE NODE REFUSES THE READ: the unlock stops, the node asked once", async () => {
        expect([await refusedFirst(REFUSED), chainAsked]).toEqual([true, 1]);
    });

    it.each<[string, () => ChainSays]>([
        ["the record cannot be read", () => UNREAD],
        ["the chain has no account alice", () => NO_ACCOUNT],
        ["the chain names her keys", () => chainNaming(OWN)],
    ])("no vault is kept and nothing is held, and %s: the unlock goes on to the passkey, whatever was answered", async (_what, chain) => {
        expect([await refusedFirst(chain()), chainAsked]).toEqual([false, 1]);
    });

    it.each([
        ["OPEN", false],
        ["LOCKED", true],
    ])("A VAULT IS KEPT, %s: the node is not asked first, and the unlock goes on to the passkey, which may open the vault whatever the node would say", async (_what, locked) => {
        await opened(OWN, { foundOwn: true });
        if (locked) await store.lock(ID);
        expect([await refusedFirst(REFUSED), chainAsked]).toEqual([false, 0]);
    });

    it("NO VAULT IS KEPT AND A SECRET IS HELD FROM THE VAULT'S BACKUP FILE: the node is not asked first, and the unlock goes on to the passkey, which may take what is held whatever the node would say", async () => {
        await store.holdRestore(ID, new Uint8Array(32).fill(5));
        expect([await refusedFirst(REFUSED), chainAsked]).toEqual([false, 0]);
    });
});
