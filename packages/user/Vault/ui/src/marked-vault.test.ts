// @vitest-environment node
// A VAULT THAT CARRIES THE MARK OF A NEW ACCOUNT'S MAKING SERVES NO APP (store.ts `recallOwn`, `ownState`).
//
// A vault's record carries the mark from its making for a new account until the vault is the account's own
// (store.ts `VaultRecord.provisional`). Until then it is nobody's: whoever asks the vault about the name for an app
// is answered what is answered where the name has no vault in this browser, whether the marked vault is open or
// locked, and nothing is written.
//
// AND IT BECOMES THE ACCOUNT'S OWN ONLY WHERE THE PASSKEY IS FOUND TO BE THE ACCOUNT'S BY THE KEY THE CHAIN NAMES
// (session.ts `openWith`, `foundOwn`; passkey/ops.ts `openOwnWith`, `adopt`), or where the sign-up that made it says
// its account came to be (`confirm`). A marked vault is opened for the new account it was made for, or together with
// the mark going, and by no other opening: that its own passkey opens a wrapper says whose the vault's passkey is,
// and not whose the account is.
//
// AND WHERE A PASSKEY THAT IS FOUND SO OPENS NONE OF ITS WRAPPERS, THE VAULT IS STARTED AGAIN (session.ts `openWith`;
// store.ts `create`). A vault's secret is the account's own passkey's, and a vault that carries the mark holds
// nothing: its record is replaced by a vault made as a first one is made, with that passkey's own secret, the check
// value of it, its one wrapper, and the count of the vault it replaces and one more. Open or locked alike. A vault
// without the mark is never replaced (open-vault-own-passkey.test.ts; record-writers.test.ts).
//
// THE STORE IS THE REAL ONE over the stand-in the vault's tests share (browser.testkit.ts), and the door is the real
// one (answer.ts), asked as Supervisor asks it: as an app, and as its `host` for an app's plugin and for the plugins'
// key store.
import { bytesToHex, randomBytes } from "@noble/hashes/utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { fakeIndexedDBOver, fakeJar } from "./browser.testkit";
import { ERASABLE, IMPORTED } from "./core";
import { accountNumber, stateKey } from "./derive";
import { ownUnlockSays } from "./opened-with-words";
import { activeSecret, exportedKeyPem, ownerSecret, publicKeyHex, rootOfSeed, seedOf, vaultSecretOf, vaultWrapKey } from "./passkey/account-keys";
import { userIdFor } from "./passkey/labels";
import type { VaultRecord } from "./store";
import { openVault } from "./vault.testkit";
import { overWire } from "./wire.testkit";

const CHAIN = new Uint8Array(32).fill(7);
const idOf = (account: string) => `${bytesToHex(CHAIN)}:${account}`;

/** Everything this browser keeps for the vault's origin, as its storage keeps it. */
let rows: Map<string, unknown>;
let session: typeof import("./session");
let store: typeof import("./store");
let ops: typeof import("./passkey/ops");
let passkeys: typeof import("./passkey/passkey");
let answer: typeof import("./answer").answer;
/** How many times the vault's own unlock asked for the chain's record of alice (`ownUnlock`). */
let chainAsked: number;

beforeEach(async () => {
    vi.resetModules();
    chainAsked = 0;
    rows = new Map();
    vi.stubGlobal("indexedDB", fakeIndexedDBOver(rows));
    // (The vault's own storage: its window is the top one.)
    const window: Record<string, unknown> = {};
    window.top = window;
    vi.stubGlobal("window", window);
    vi.stubGlobal("document", fakeJar().document());
    vi.stubGlobal("fetch", async (url: string) => (url === "/common/chainid" ? new Response(JSON.stringify(bytesToHex(CHAIN))) : new Response("", { status: 404 })));
    session = await import("./session");
    store = await import("./store");
    ops = await import("./passkey/ops");
    passkeys = await import("./passkey/passkey");
    answer = (await import("./answer")).answer;
});
afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
});

/** What a passkey makes for `account`: its vault's wrap key and P, as passkey/ops.ts `openVaultWith` makes them. */
const passkey = (secret: number, account: string) => {
    const root = rootOfSeed(CHAIN, seedOf(CHAIN, new Uint8Array(32).fill(secret)));
    const n = accountNumber(account);
    return { key: vaultWrapKey(CHAIN, root, n), p: vaultSecretOf(CHAIN, root, n), credentialId: new Uint8Array(16).fill(secret) };
};
/** The passkey a sign-up of a name made, and another passkey: the account's as the chain names it. */
const SIGN_UP = 0x2a;
const OTHER = 0x2b;

const record = (account = "alice") => rows.get(idOf(account)) as VaultRecord | undefined;
/** A key file's key is brought in for `account` at the sign-in page (`pk/keep-brought`): the account is signed in here by a key of its own, and that makes no vault. */
const signedInByKeyFile = (account = "alice") => ops.passkeyOp({ op: "pk/keep-brought", account, privateKey: exportedKeyPem(randomBytes(32)) });
/** A VAULT UNDER THE NAME AS A SIGN-UP'S MAKING LEAVES IT: made for a new account by that sign-up's passkey, open, the mark standing. */
const markedOpen = async (account = "alice") => {
    const k = passkey(SIGN_UP, account);
    expect(await openVault(session, store, account, k.key, k.credentialId, { forNewAccount: true, derived: k.p })).toBe("created");
    expect(record(account)).toMatchObject({ provisional: true });
};
/** The same, locked since. */
const markedLocked = async (account = "alice") => {
    await markedOpen(account);
    await store.lock(idOf(account), false);
};
/** A vault that is the account's own from its making (by a passkey that was found to be the account's), open. */
const ownOpen = async (account = "alice") => {
    const k = passkey(OTHER, account);
    expect(await openVault(session, store, account, k.key, k.credentialId, { derived: k.p, foundOwn: true })).toBe("created");
};

/** How a request ended: what was answered, or what it was refused with. */
const ending = (run: Promise<unknown>): Promise<unknown> =>
    run.then(
        (answered) => ({ answered }),
        (e: unknown) => {
            const refused = e as { code?: unknown; message?: unknown; detail?: unknown };
            return { code: refused.code ?? "NOT A REFUSAL OF THE VAULT'S", message: refused.message, ...(refused.detail === undefined ? {} : { detail: refused.detail }) };
        },
    );
/** The ids of the rows that were written, added or removed since `before` was taken (the storage copies a row as it is written, so any write leaves another). */
const writtenSince = (before: Map<string, unknown>): string[] => [...new Set([...rows.keys(), ...before.keys()])].filter((id) => rows.get(id) !== before.get(id)).sort();

const H = 0x80000000;
/** A wallet's account path (m/84'/1'/0') and a receiving key under it (…/0/5), in a seed of the app's. */
const ACCOUNT_PATH = [(H | 84) >>> 0, (H | 1) >>> 0, H >>> 0];
const ref = (path: number[]) => ({ seed: "bitcoin", suite: "bip39-bip32-k1-v1", path });
const CHILD = ref([...ACCOUNT_PATH, 0, 5]);
const DIGEST = "11".repeat(32);
/** The same digest as a wallet's request carries it: bytes. */
const DIGEST_BYTES = new Uint8Array(32).fill(0x11);

/** One request, as Supervisor passes it on, and what it is answered where the name has no vault here. */
interface Leaf {
    name: string;
    ask: () => Promise<unknown>;
    none: Record<string, unknown>;
}
/** "This account has no vault here", as each kind of request is told it. */
const NO_STATE = { answered: { state: "none" } };
const LOCKED = { code: "locked", message: "the vault is locked" };
const NO_VAULT_YET = { code: "locked", message: "this account has no vault yet" };
/** Asked by the app `notes` itself, of alice's keys in it. */
const asApp = (request: Record<string, unknown>, none: Leaf["none"]): Leaf => ({ name: `\`${String(request.op)}\`, asked by the app`, ask: () => answer("notes", "alice", request as never), none });
/** Asked by Supervisor's host for the app's own plugin (`ks/own`). */
const forPlugin = (request: Record<string, unknown>, none: Leaf["none"]): Leaf => ({
    name: `\`${String(request.op)}\`, asked by the host for the app's plugin (\`ks/own\`)`,
    ask: () => answer("host", "host", { op: "ks/own", account: "alice", app: "notes", request } as never),
    none,
});
/** The plugins' key store, asked as Supervisor's host asks it. (The message carries bytes; what is written and compared here is their hex: wire.testkit.ts.) */
const host = (request: Record<string, unknown>) => overWire((sent) => answer("host", "host", sent as never))({ account: "alice", ...request });
/** Asked by Supervisor's host of the plugins' key store. */
const ofKeyStore = (request: Record<string, unknown>): Leaf => ({ name: `\`${String(request.op)}\`, asked by the host`, ask: () => host(request), none: LOCKED });

const LEAVES: Leaf[] = [
    asApp({ op: "status" }, NO_STATE),
    asApp({ op: "public-key", key: CHILD }, LOCKED),
    asApp({ op: "extended-public", key: ref(ACCOUNT_PATH) }, LOCKED),
    asApp({ op: "sign", items: [{ kind: "ecdsa", key: CHILD, digest: DIGEST_BYTES }] }, LOCKED),
    asApp({ op: "derive-secret", seed: "bitcoin", label: "x", length: 32 }, LOCKED),
    asApp({ op: "list-imported" }, LOCKED),
    asApp({ op: "list-erasable" }, LOCKED),
    asApp({ op: "create-erasable", seed: `${ERASABLE}one` }, LOCKED),
    asApp({ op: "export-ticket", seed: "bitcoin" }, NO_VAULT_YET),
    asApp({ op: "import-ticket", seed: `${IMPORTED}one` }, NO_VAULT_YET),
    asApp({ op: "destroy-ticket", seed: `${ERASABLE}one` }, NO_VAULT_YET),
    forPlugin({ op: "status" }, NO_STATE),
    forPlugin({ op: "extended-public", key: ref(ACCOUNT_PATH) }, LOCKED),
    forPlugin({ op: "sign", items: [{ kind: "ecdsa", key: CHILD, digest: DIGEST_BYTES }] }, LOCKED),
    forPlugin({ op: "list-imported" }, LOCKED),
    forPlugin({ op: "export-ticket", seed: "bitcoin" }, NO_VAULT_YET),
    forPlugin({ op: "import-ticket", seed: `${IMPORTED}one` }, NO_VAULT_YET),
    ofKeyStore({ op: "ks/seal", app: "notes", name: "settings", data: "00" }),
    ofKeyStore({ op: "ks/open", app: "notes", name: "settings", sealed: "00" }),
    ofKeyStore({ op: "ks/roots" }),
    ofKeyStore({ op: "ks/account-keys" }),
    ofKeyStore({ op: "ks/app-pub", app: "notes", label: "enc" }),
    ofKeyStore({ op: "ks/app-sign", app: "notes", items: [{ digest: DIGEST, context: "00" }] }),
    ofKeyStore({ op: "ks/key-ask", app: "notes", to: "bob", firstContact: "00".repeat(65), nonce: "00".repeat(16) }),
];

/** What lies under alice's name in this browser when the request is made. */
const UNDER = {
    "no vault": async () => undefined,
    "a marked vault, open": () => markedOpen(),
    "a marked vault, locked": () => markedLocked(),
} as const;

describe("AN ACCOUNT SIGNED IN HERE BY A KEY FILE, AND UNDER ITS NAME A VAULT THAT CARRIES THE MARK (a sign-up of the name made it and was given up): each request about the name is answered as where the name has no vault here, the marked vault open or locked, and nothing in the storage is written", () => {
    for (const leaf of LEAVES)
        it(`${leaf.name}: ${"answered" in leaf.none ? "the state is none" : `refused, "${String(leaf.none.message)}"`}`, async () => {
            const said: Record<string, { ended: unknown; written: string[] }> = {};
            for (const [under, setUp] of Object.entries(UNDER)) {
                rows.clear();
                await signedInByKeyFile();
                await setUp();
                const before = new Map(rows);
                const ended = await ending(leaf.ask());
                said[under] = { ended, written: writtenSince(before) };
            }
            const none = said["no vault"].ended;
            expect(none).toMatchObject(leaf.none);
            expect(said).toEqual({
                "no vault": { ended: none, written: [] },
                "a marked vault, open": { ended: none, written: [] },
                "a marked vault, locked": { ended: none, written: [] },
            });
        });
});

/** What alice's vault answers a handful of the requests above, once each: the state, and for each of the others whether it was answered. */
const served = async () => {
    const answered = async (run: Promise<unknown>) => {
        const ended = (await ending(run)) as { answered?: unknown; code?: unknown };
        return "answered" in ended ? "answered" : `refused: ${String(ended.code)}`;
    };
    const app = (request: Record<string, unknown>) => answer("notes", "alice", request as never);
    const sealed = (await ending(host({ op: "ks/seal", app: "notes", name: "settings", data: "c0ffee" }))) as { answered?: { sealed: string } };
    return {
        state: ((await ending(app({ op: "status" }))) as { answered?: { state: string } }).answered?.state,
        publicKey: await answered(app({ op: "public-key", key: CHILD })),
        sign: await answered(app({ op: "sign", items: [{ kind: "ecdsa", key: CHILD, digest: DIGEST_BYTES }] })),
        createErasable: await answered(app({ op: "create-erasable", seed: `${ERASABLE}one` })),
        listErasable: ((await ending(app({ op: "list-erasable" }))) as { answered?: { names: string[] } }).answered?.names,
        exportTicket: await answered(app({ op: "export-ticket", seed: "bitcoin" })),
        forPlugin: await answered(answer("host", "host", { op: "ks/own", account: "alice", app: "notes", request: { op: "extended-public", key: ref(ACCOUNT_PATH) } } as never)),
        opened: sealed.answered ? ((await ending(host({ op: "ks/open", app: "notes", name: "settings", sealed: sealed.answered.sealed }))) as { answered?: { data: string } }).answered?.data : "not sealed",
        roots: await answered(host({ op: "ks/roots" })),
        appPub: await answered(host({ op: "ks/app-pub", app: "notes", label: "enc" })),
    };
};
const SERVED = {
    state: "unlocked",
    publicKey: "answered",
    sign: "answered",
    createErasable: "answered",
    listErasable: [`${ERASABLE}one`],
    exportTicket: "answered",
    forPlugin: "answered",
    opened: "c0ffee",
    roots: "answered",
    appPub: "answered",
};

/** What alice's app is told of her vault's state. */
const told = async () => ((await ending(answer("notes", "alice", { op: "status" } as never))) as { answered?: { state: string } }).answered?.state;
/** Alice's record as the storage keeps it now: a copy, to compare with later. */
const copied = () => structuredClone(record());
/** The signing keys the vault's key store keeps. */
const keysKept = () => [...rows.keys()].filter((id) => id.startsWith("key:"));
/** Of each of them, whether it carries the mark that the vault here was not opened by the passkey it is from (keystore.ts `apart`). */
const keysApart = () => [...rows.entries()].filter(([id]) => id.startsWith("key:")).map(([, row]) => (row as { apart?: boolean }).apart === true);
/** The passkeys alice's record has a wrapper for, each named by the number its secret is made of here. */
const madeFor = () => record()!.wrappers.map((wrapper) => wrapper.credentialId[0]);
/** Whether alice's vault is open here with the secret the passkey `secret` makes for her by itself (what is read to tell is wiped). */
const openWithSecretOf = async (secret: number) => {
    const v = await store.recall(idOf("alice"));
    const own = v !== undefined && bytesToHex(v) === bytesToHex(passkey(secret, "alice").p);
    v?.fill(0);
    return own;
};
/** Whether the check value alice's record keeps is of the secret the passkey `secret` makes for her (store.ts `opensCheck`). */
const checkIsOf = (secret: number) => store.opensCheck(idOf("alice"), stateKey(passkey(secret, "alice").p, { chainId: CHAIN, account: "alice" }), record()!.check);
/** How an opening ended: what it answered, or the words it failed with. */
const openingEnded = (run: Promise<unknown>): Promise<unknown> =>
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
type ChainSays = ReturnType<typeof chainNaming> | typeof UNREAD | typeof REFUSED | typeof NO_ACCOUNT;
/** The network the pages are of, as they name it to a person. */
const NET = "net.test";
/**
 * THE VAULT'S OWN UNLOCK with what the passkey `secret` unlocked (passkey/ops.ts `beginUnlock`): what became of it.
 * `chain`: alice's record as the chain has it, `UNREAD`, `REFUSED` or `NO_ACCOUNT`. `says`: the account the passkey
 * says it is for.
 */
const ownUnlock = async (secret: number, chain: ChainSays, says?: string) => {
    const begun = await ops.beginUnlock("alice");
    const kept = await used(secret, says);
    // (The refusal as the read itself throws it, of the modules this test loaded.)
    const { NotSignedIn } = await import("./cli-login/chain-record");
    try {
        return await begun.openOwn(kept, false, async () => {
            ++chainAsked;
            if (chain === REFUSED) throw new NotSignedIn();
            if (chain === UNREAD) throw new Error("the node did not answer");
            return chain === NO_ACCOUNT ? undefined : chain;
        });
    } finally {
        kept.wipe();
    }
};

describe("ONCE THE VAULT IS THE ACCOUNT'S OWN IT SERVES, by each road that takes the mark off: the rule is of the mark, and of nothing else of the record", () => {
    it.each([
        ["OPEN", markedOpen],
        ["LOCKED", markedLocked],
    ])("THE SIGN-UP'S OWN PASSKEY, FOUND TO BE THE ACCOUNT'S BY THE KEY, at the marked vault %s (an opening that is not for a new account): the vault opens, the mark is gone, and the requests are answered", async (_what, kept) => {
        await kept();
        const k = passkey(SIGN_UP, "alice");
        expect(await openVault(session, store, "alice", k.key, k.credentialId, { derived: k.p, foundOwn: true })).toBe("unlocked");
        expect({ mark: record()!.provisional, wrappers: record()!.wrappers.length, served: await served() }).toEqual({ mark: undefined, wrappers: 1, served: SERVED });
    });

    it("THE SIGN-UP'S PAGE SAYS THAT ITS ACCOUNT CAME TO BE (`confirm`, held to the vault's count): the mark is gone, and the requests are answered", async () => {
        await markedOpen();
        await store.confirm(idOf("alice"), store.locksOf(record()));
        expect({ mark: record()!.provisional, served: await served() }).toEqual({ mark: undefined, served: SERVED });
    });

    it("THE ACCOUNT'S OWN PASSKEY, FOUND TO BE THE ACCOUNT'S, AT THE OPEN VAULT A GIVEN-UP SIGN-UP LEFT, of which it opens no wrapper: THE VAULT IS STARTED AGAIN with that passkey's own secret and its one wrapper, the mark is gone, and the requests are answered", async () => {
        await signedInByKeyFile();
        await markedOpen();
        const k = passkey(OTHER, "alice");
        expect(await openVault(session, store, "alice", k.key, k.credentialId, { derived: k.p, foundOwn: true })).toBe("created");
        expect({ mark: record()!.provisional, madeFor: madeFor(), ownSecret: await openWithSecretOf(OTHER), served: await served() }).toEqual({ mark: undefined, madeFor: [OTHER], ownSecret: true, served: SERVED });
    });

    it("AN OWN VAULT THAT IS LOCKED IS TOLD AS LOCKED, not as none, and a ticket for its own page is given: only the mark makes a vault none to an app", async () => {
        await ownOpen();
        await store.lock(idOf("alice"), false);
        const app = (request: Record<string, unknown>) => ending(answer("notes", "alice", request as never));
        expect({ state: await app({ op: "status" }), key: await app({ op: "public-key", key: CHILD }), ticket: Object.keys(((await app({ op: "export-ticket", seed: "bitcoin" })) as { answered?: object }).answered ?? {}) }).toEqual({
            state: { answered: { state: "locked" } },
            key: LOCKED,
            ticket: ["ticket"],
        });
    });

    it("EACH NAME IS ANSWERED BY ITS OWN RECORD: alice's vault carries the mark and bob's is his own, both open in this browser, and the other way round. The one with the mark is none and the other is served", async () => {
        const state = async (account: string) => ((await ending(answer("notes", account, { op: "status" } as never))) as { answered?: { state: string } }).answered?.state;
        const key = async (account: string) => ("answered" in ((await ending(answer("notes", account, { op: "public-key", key: CHILD } as never))) as object) ? "answered" : "refused");
        const seen: unknown[] = [];
        for (const [marked, own] of [
            ["alice", "bob"],
            ["bob", "alice"],
        ]) {
            rows.clear();
            await markedOpen(marked);
            await ownOpen(own);
            seen.push({ marked: [await state(marked), await key(marked)], own: [await state(own), await key(own)] });
        }
        expect(seen).toEqual([
            { marked: ["none", "refused"], own: ["unlocked", "answered"] },
            { marked: ["none", "refused"], own: ["unlocked", "answered"] },
        ]);
    });
});

/** The marked vault as a request finds it. */
const MARKED: [string, () => Promise<void>][] = [
    ["OPEN", () => markedOpen()],
    ["LOCKED", () => markedLocked()],
];

describe("A MARKED VAULT IS OPENED FOR THE NEW ACCOUNT IT WAS MADE FOR, OR TOGETHER WITH THE MARK GOING, AND BY NO OTHER OPENING (session.ts `openWith`)", () => {
    it.each(MARKED)(
        "THE PASSKEY THE VAULT WAS MADE WITH, WHICH OPENS A WRAPPER, AT AN OPENING THAT IS NOT FOR A NEW ACCOUNT AND SAYS NOTHING OF WHOSE THE PASSKEY IS, the marked vault %s: NOTHING IS OPENED. The key opens nothing, the record is byte for byte as it was, nothing is written, and the app is told none",
        async (_what, kept) => {
            await kept();
            const before = new Map(rows);
            const was = copied();
            const k = passkey(SIGN_UP, "alice");
            const ended = await openingEnded(openVault(session, store, "alice", k.key, k.credentialId, { derived: k.p, fresh: true }));
            expect([ended, record(), writtenSince(before), await told()]).toEqual(["wrong-passkey", was, [], "none"]);
        },
    );

    it.each(MARKED)(
        "THE PAGE ON THE WAY INTO AN APP WITH THAT PASSKEY, told that nobody found it to be the account's (passkey/ops.ts `adopt`), the marked vault %s: the vault answers that it opens nothing, NO KEY IS KEPT, nothing is written, and the mark stands",
        async (_what, kept) => {
            await kept();
            const before = new Map(rows);
            const begun = await ops.unlockBegins("alice");
            const unlocked = await used(SIGN_UP, "alice");
            const adopted = await ops.adopt(unlocked, "alice", 0n, 0n, begun, false).finally(() => unlocked.wipe());
            expect([adopted.vault, keysKept(), writtenSince(before), record()!.provisional]).toEqual(["wrong-passkey", [], [], true]);
        },
    );

    it("AN OPENING FOR THE NEW ACCOUNT THE VAULT WAS MADE FOR, which does not start the vault again (passkey/page.ts `create`): its own passkey opens it, the mark stands, and the app is told none", async () => {
        await markedLocked();
        const k = passkey(SIGN_UP, "alice");
        expect(await openVault(session, store, "alice", k.key, k.credentialId, { forNewAccount: true, startAgain: false, derived: k.p })).toBe("unlocked");
        const open = await store.recall(idOf("alice"));
        expect([record()!.provisional, open !== undefined, await told()]).toEqual([true, true, "none"]);
    });
});

describe("THE VAULT'S OWN UNLOCK AT A VAULT THAT CARRIES THE MARK ASKS THE CHAIN BEFORE IT OPENS ANYTHING (passkey/ops.ts `openOwnWith`): the vault is opened only together with the mark going", () => {
    it.each(MARKED)(
        "THE CHAIN'S RECORD OF ALICE CANNOT BE READ, the passkey the vault was made with, the marked vault %s: nothing is opened, the record is as it was, nothing is written, and the page says that the passkey could not be checked",
        async (_what, kept) => {
            await kept();
            const before = new Map(rows);
            const was = copied();
            const outcome = await ownUnlock(SIGN_UP, UNREAD, "alice");
            expect([outcome, chainAsked, record(), writtenSince(before), await told()]).toEqual([{ outcome: "not-checked" }, 1, was, [], "none"]);
            expect(ownUnlockSays(outcome, false, "alice", store.hasCheck(record()), false, NET)).toEqual({
                title: "This passkey could not be checked",
                detail: "alice's keys could not be read from the network just now, so the vault was not opened.",
                again: true,
                file: false,
            });
        },
    );

    it.each(MARKED)(
        "THE NODE REFUSES THE READ OF ALICE'S RECORD (it does not know this browser), the passkey the vault was made with, the marked vault %s: nothing is opened, the record is as it was, nothing is written, and THE ANSWER SAYS THAT IT WAS REFUSED: the page says that this browser is not signed in, and offers signing in and no other try",
        async (_what, kept) => {
            await kept();
            const before = new Map(rows);
            const was = copied();
            const outcome = await ownUnlock(SIGN_UP, REFUSED, "alice");
            expect([outcome, chainAsked, record(), writtenSince(before), await told()]).toEqual([{ outcome: "refused" }, 1, was, [], "none"]);
            expect(ownUnlockSays(outcome, false, "alice", store.hasCheck(record()), false, NET)).toEqual({
                title: "This passkey could not be checked",
                detail: "This browser is not signed in to net.test, so alice cannot be checked with the network. Sign in to alice first.",
                again: false,
                file: false,
                signIn: true,
            });
        },
    );

    it.each(MARKED)("THE CHAIN NAMES THE KEY THE PASSKEY MAKES, the marked vault %s: the chain is asked once, the vault opens, the mark is gone, and the requests are answered", async (_what, kept) => {
        await kept();
        expect([await ownUnlock(SIGN_UP, chainNaming(SIGN_UP), "alice"), chainAsked]).toEqual([{ outcome: "unlocked" }, 1]);
        expect({ mark: record()!.provisional, served: await served() }).toEqual({ mark: undefined, served: SERVED });
    });

    /** What the vault's own unlock answers, and what the page then says, where the chain names a signing key the passkey does not make; and where it names no key for the name. */
    const ANOTHER_KEY = {
        outcome: { outcome: "not-its-passkey", read: true },
        said: { title: "Not a key this passkey makes", detail: "The signing key alice has on the network is not one this passkey makes. Sign in to alice the way it was set up.", again: true, file: false },
    };
    const NO_KEY_RECORD = {
        outcome: { outcome: "not-its-passkey", read: true, none: true },
        said: { title: "No key controls alice", detail: "There is no account named alice that a key controls.", again: false, file: false },
    };
    it.each(
        MARKED.flatMap(([state, kept]): [string, string, () => ChainSays, () => Promise<void>, typeof ANOTHER_KEY | typeof NO_KEY_RECORD][] => [
            [state, "THE CHAIN NAMES ANOTHER KEY: the page says that the account's signing key is not one this passkey makes", () => chainNaming(OTHER), kept, ANOTHER_KEY],
            [state, "THE CHAIN ANSWERS THAT IT HAS NO ACCOUNT ALICE: the answer says that the record was read and names no key, and the page says that, with no other try", () => NO_ACCOUNT, kept, NO_KEY_RECORD],
        ]),
    )("the marked vault %s, and the passkey the vault was made with says alice. Nothing is opened, the record is as it was, and nothing is written. %s", async (_state, _what, chain, kept, answered) => {
        await kept();
        const before = new Map(rows);
        const was = copied();
        const outcome = await ownUnlock(SIGN_UP, chain(), "alice");
        expect([outcome, chainAsked, record(), writtenSince(before), await told()]).toEqual([answered.outcome, 1, was, [], "none"]);
        expect(ownUnlockSays(outcome, false, "alice", store.hasCheck(record()), false, NET)).toEqual(answered.said);
    });

});

describe("A VAULT THAT CARRIES THE MARK IS STARTED AGAIN BY A PASSKEY THAT IS FOUND TO BE THE ACCOUNT'S BY THE KEY THE CHAIN NAMES AND OPENS NONE OF ITS WRAPPERS (session.ts `openWith`): a vault's secret is the account's own passkey's, and a vault that carries the mark holds nothing", () => {
    it.each(MARKED)(
        "THE VAULT'S OWN UNLOCK, THE CHAIN NAMES THE KEY THE PASSKEY MAKES, the marked vault %s: the chain is asked once and THE VAULT IS STARTED AGAIN. Its record is a vault made with that passkey's own secret: the check value of it, its one wrapper and no other, the count of the vault it replaces and one more, no mark; and the requests are answered",
        async (_what, kept) => {
            await kept();
            const count = store.locksOf(record());
            expect([await ownUnlock(OTHER, chainNaming(OTHER)), chainAsked]).toEqual([{ outcome: "created" }, 1]);
            expect({ mark: record()!.provisional, madeFor: madeFor(), ownSecret: await openWithSecretOf(OTHER), check: await checkIsOf(OTHER), count: store.locksOf(record()), served: await served() }).toEqual({
                mark: undefined,
                madeFor: [OTHER],
                ownSecret: true,
                check: true,
                count: count + 1,
                served: SERVED,
            });
        },
    );

    it.each(
        MARKED.flatMap(([state, kept]): [string, string, () => ChainSays, unknown, () => Promise<void>][] => [
            [state, "THE CHAIN'S RECORD OF ALICE CANNOT BE READ", () => UNREAD, { outcome: "not-checked" }, kept],
            [state, "THE CHAIN NAMES THE KEY OF ANOTHER PASSKEY", () => chainNaming(SIGN_UP), { outcome: "not-its-passkey", read: true }, kept],
            [state, "THE CHAIN ANSWERS THAT IT HAS NO ACCOUNT ALICE", () => NO_ACCOUNT, { outcome: "not-its-passkey", read: true, none: true }, kept],
        ]),
    )(
        "THE VAULT'S OWN UNLOCK, the marked vault %s, %s, and a passkey that opens none of its wrappers and says alice: THE VAULT IS NOT STARTED AGAIN. Nothing is opened, the record is as it was, and nothing is written",
        async (_state, _what, chain, ended, kept) => {
            await kept();
            const before = new Map(rows);
            const was = copied();
            expect([await ownUnlock(OTHER, chain(), "alice"), chainAsked, record(), writtenSince(before), await told()]).toEqual([ended, 1, was, [], "none"]);
        },
    );

    it.each(MARKED)(
        "THE OPENING OF A PAGE THAT FOUND THE PASSKEY TO BE THE ACCOUNT'S BY THE KEY (passkey/ops.ts `adopt`, as the page on the way into an app and the terminal's sign-in page of the vault call it), a passkey that opens none of its wrappers, the marked vault %s: THE VAULT IS STARTED AGAIN with that passkey's own secret, and the account's key is kept as one whose passkey opened the vault here",
        async (_what, kept) => {
            await kept();
            const begun = await ops.unlockBegins("alice");
            const unlocked = await used(OTHER);
            const adopted = await ops.adopt(unlocked, "alice", 0n, 0n, begun, true).finally(() => unlocked.wipe());
            expect({ vault: adopted.vault, apart: keysApart(), mark: record()!.provisional, madeFor: madeFor(), ownSecret: await openWithSecretOf(OTHER), told: await told() }).toEqual({
                vault: "created",
                apart: [false],
                mark: undefined,
                madeFor: [OTHER],
                ownSecret: true,
                told: "unlocked",
            });
        },
    );

    it.each(MARKED)(
        "THE SAME OPENING, TOLD THAT NOBODY FOUND THE PASSKEY TO BE THE ACCOUNT'S, a passkey that opens none of its wrappers and says alice, the marked vault %s: THE VAULT IS NOT STARTED AGAIN. The vault answers that it opens nothing, no key is kept, nothing is written, and the mark stands",
        async (_what, kept) => {
            await kept();
            const before = new Map(rows);
            const begun = await ops.unlockBegins("alice");
            const unlocked = await used(OTHER, "alice");
            const adopted = await ops.adopt(unlocked, "alice", 0n, 0n, begun, false).finally(() => unlocked.wipe());
            expect([adopted.vault, keysKept(), writtenSince(before), record()!.provisional]).toEqual(["wrong-passkey", [], [], true]);
        },
    );

    it.each(MARKED.flatMap(([state, kept]) => (["pk/adopt", "pk/open-vault"] as const).map((op): [string, string, () => Promise<void>] => [op, state, kept])))(
        "THE FRAME'S REQUEST %s, which the sign-in page makes once it found the passkey to make the account's key, a passkey that opens none of its wrappers, the marked vault %s: THE VAULT IS STARTED AGAIN with that passkey's own secret",
        async (op, _state, kept) => {
            await kept();
            const { handle } = await ops.holdAndDescribe(await used(OTHER));
            const answered = await ops.passkeyOp(op === "pk/adopt" ? { op, handle, account: "alice", ownerSeq: "0", activeSeq: "0" } : { op: "pk/open-vault", handle, account: "alice" });
            expect([answered, record()!.provisional, madeFor(), await openWithSecretOf(OTHER)]).toEqual([expect.objectContaining(op === "pk/adopt" ? { vault: "created" } : { outcome: "created" }), undefined, [OTHER], true]);
        },
    );
});
