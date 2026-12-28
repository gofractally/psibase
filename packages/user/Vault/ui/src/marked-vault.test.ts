// @vitest-environment node
// A VAULT THAT CARRIES THE MARK OF A NEW ACCOUNT'S MAKING SERVES NO APP (store.ts `recallOwn`, `ownState`).
//
// A vault's record carries the mark from its making for a new account until the vault is the account's own
// (store.ts `VaultRecord.provisional`). Until then it is nobody's: whoever asks the vault about the name for an app
// is answered what is answered where the name has no vault in this browser, whether the marked vault is open or
// locked, and nothing is written.
//
// THE STORE IS THE REAL ONE over the stand-in the vault's tests share (browser.testkit.ts), and the door is the real
// one (answer.ts), asked as Supervisor asks it: as an app, and as its `host` for an app's plugin and for the plugins'
// key store.
import { bytesToHex, randomBytes } from "@noble/hashes/utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { fakeIndexedDBOver, fakeJar } from "./browser.testkit";
import { ERASABLE, IMPORTED } from "./core";
import { accountNumber } from "./derive";
import { exportedKeyPem, rootFrom, vaultSecretOf, vaultWrapKey } from "./passkey/account-keys";
import type { VaultRecord } from "./store";
import { openVault } from "./vault.testkit";

const CHAIN = new Uint8Array(32).fill(7);
const idOf = (account: string) => `${bytesToHex(CHAIN)}:${account}`;

/** Everything this browser keeps for the vault's origin, as its storage keeps it. */
let rows: Map<string, unknown>;
let session: typeof import("./session");
let store: typeof import("./store");
let ops: typeof import("./passkey/ops");
let answer: typeof import("./answer").answer;

beforeEach(async () => {
    vi.resetModules();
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
    answer = (await import("./answer")).answer;
});
afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
});

/** What a passkey makes for `account`: its vault's wrap key and P, as passkey/ops.ts `openVaultWith` makes them. */
const passkey = (secret: number, account: string) => {
    const root = rootFrom(CHAIN, new Uint8Array(64).fill(secret));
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
/** A vault that is the account's own from its making, open. */
const ownOpen = async (account = "alice") => {
    const k = passkey(OTHER, account);
    expect(await openVault(session, store, account, k.key, k.credentialId, { derived: k.p })).toBe("created");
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
/** Asked by Supervisor's host of the plugins' key store. */
const ofKeyStore = (request: Record<string, unknown>): Leaf => ({ name: `\`${String(request.op)}\`, asked by the host`, ask: () => answer("host", "host", { account: "alice", ...request } as never), none: LOCKED });

const LEAVES: Leaf[] = [
    asApp({ op: "status" }, NO_STATE),
    asApp({ op: "public-key", key: CHILD }, LOCKED),
    asApp({ op: "extended-public", key: ref(ACCOUNT_PATH) }, LOCKED),
    asApp({ op: "sign", items: [{ kind: "ecdsa", key: CHILD, digest: DIGEST }] }, LOCKED),
    asApp({ op: "derive-secret", seed: "bitcoin", label: "x", length: 32 }, LOCKED),
    asApp({ op: "list-imported" }, LOCKED),
    asApp({ op: "list-erasable" }, LOCKED),
    asApp({ op: "create-erasable", seed: `${ERASABLE}one` }, LOCKED),
    asApp({ op: "export-ticket", seed: "bitcoin" }, NO_VAULT_YET),
    asApp({ op: "import-ticket", seed: `${IMPORTED}one` }, NO_VAULT_YET),
    asApp({ op: "destroy-ticket", seed: `${ERASABLE}one` }, NO_VAULT_YET),
    forPlugin({ op: "status" }, NO_STATE),
    forPlugin({ op: "extended-public", key: ref(ACCOUNT_PATH) }, LOCKED),
    forPlugin({ op: "sign", items: [{ kind: "ecdsa", key: CHILD, digest: DIGEST }] }, LOCKED),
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
    const host = (request: Record<string, unknown>) => answer("host", "host", { account: "alice", ...request } as never);
    const sealed = (await ending(host({ op: "ks/seal", app: "notes", name: "settings", data: "c0ffee" }))) as { answered?: { sealed: string } };
    return {
        state: ((await ending(app({ op: "status" }))) as { answered?: { state: string } }).answered?.state,
        publicKey: await answered(app({ op: "public-key", key: CHILD })),
        sign: await answered(app({ op: "sign", items: [{ kind: "ecdsa", key: CHILD, digest: DIGEST }] })),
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

describe("ONCE THE VAULT IS THE ACCOUNT'S OWN IT SERVES, by each road that takes the mark off: the rule is of the mark, and of nothing else of the record", () => {
    it("THE SIGN-UP'S OWN PASSKEY OPENS THE VAULT ONCE ITS ACCOUNT EXISTS (an opening that is not for a new account): the mark is gone, and the requests are answered", async () => {
        await markedOpen();
        const k = passkey(SIGN_UP, "alice");
        expect(await openVault(session, store, "alice", k.key, k.credentialId, { derived: k.p })).toBe("unlocked");
        expect({ mark: record()!.provisional, served: await served() }).toEqual({ mark: undefined, served: SERVED });
    });

    it("THE SIGN-UP'S PAGE SAYS THAT ITS ACCOUNT CAME TO BE (`confirm`, held to the vault's count): the mark is gone, and the requests are answered", async () => {
        await markedOpen();
        await store.confirm(idOf("alice"), store.locksOf(record()));
        expect({ mark: record()!.provisional, served: await served() }).toEqual({ mark: undefined, served: SERVED });
    });

    it("THE ACCOUNT'S OWN PASSKEY, FOUND TO BE THE ACCOUNT'S, AT THE OPEN VAULT A GIVEN-UP SIGN-UP LEFT: it is given a wrapper, the mark is gone, and the requests are answered", async () => {
        await signedInByKeyFile();
        await markedOpen();
        const k = passkey(OTHER, "alice");
        expect(await openVault(session, store, "alice", k.key, k.credentialId, { derived: k.p, foundOwn: true })).toBe("unlocked");
        expect({ mark: record()!.provisional, wrappers: record()!.wrappers.length, served: await served() }).toEqual({ mark: undefined, wrappers: 2, served: SERVED });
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
