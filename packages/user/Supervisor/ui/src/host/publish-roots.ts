// AN ACCOUNT'S KEY ROOTS ARE PUBLISHED WHEN THE PERSON SAYS SO, once
// (packages/user/Vault/README.md, "Key roots"; packages/user/KeyRoots).
//
// Every account has two key roots that its vault makes from the passkey's
// secret; the service `key-roots` holds their PUBLIC halves, from which
// anybody derives the account's public key in any app. An account with no
// row cannot be sealed to.
//
// NOTHING IS SIGNED UNASKED. The row is written by ONE transaction of the
// account's, paid from its fuel, and that transaction is made only on the
// person's own press of "Publish my older key roots" in the dock's account panel
// (packages/user/Home): the dock's page sends this frame one request
// (`key-roots`, `press` true), which `rootsWhose` below takes from the
// dock's own channel and from no other page. No page's load, no timer and
// no app makes it. (THE INTENDED FORM is that the action rides in a
// transaction the person is already sending, as an extra action of it, and
// never in one of its own: that comes with the app-keys change, in the
// consent check. Until then: the press.)
// THE PRESS IS THE DOCK'S WORD: this frame cannot see a press made in the
// page above it. The dock is the platform's own page, at its own origin,
// and sends the request only from a press the browser says the person
// made (Home main.ts, `isTrusted`).
//
// WHAT IS SENT is made HERE, by this origin's own code, from two things
// only: the account (the frame's own knowledge of who is signed in) and
// the roots THE VAULT says are that account's (`ks/roots`). No page, plugin
// or message supplies a byte of it. It has one action,
// `key-roots::set(0, suite, enc, sig)`:
//   - it can only CREATE the row (`expectVersion` 0: the chain refuses it
//     where the account has one), so it never replaces a published root;
//   - what it publishes is public by design and is the account's own;
//   - it moves nothing and grants nothing.
// A root is CHANGED (a new version) by nothing here: that is the account
// owner's decision, on a screen of their own, which this tree does not
// have yet.
//
// EVERY OTHER WAY to send `key-roots::set` stays closed: the service is on
// the denylist of ./consent.ts, so a transaction a page or a plugin asks
// for is never signed with that action in it, under any permission.
//
// IDEMPOTENT. What this device already learnt is read first: an account
// whose row was seen to hold this vault's roots is not asked about again
// here. Otherwise, on a press, the vault is asked (nothing leaves the
// device if it cannot answer), then the chain's row is read: the same
// roots are remembered; other roots (the account's roots were made with
// another passkey) publish NOTHING, and that is remembered for a day; no
// row is the one case that sends. A transaction that lost a race with
// another device's is refused by the chain and the next look finds the row.
//
// WHETHER THEY ARE PUBLISHED (`rootsState`, the dock's row: shown while
// they are not) is one read of the chain's row, when the person opens the
// panel: the vault's frame is not loaded for it and nothing is sent.
import { failure } from "./failure";
import type { AppKeySaid } from "./app-keys";
import { DOCK_APP } from "./origin";
import { accountNumber, packSignedTransaction, packTransaction } from "./transaction";
import * as psio from "../../../../../../external/psio/js/src/index";

/** The service that holds the roots. */
export const KEY_ROOTS = "key-roots";
/** The one suite there is (packages/user/Vault/ui/src/key-roots.ts `SUITE`). */
export const SUITE = 1;
const ROOT_HEX = /^0[23][0-9a-f]{128}$/;

/** `key-roots::set`'s arguments, as the service reads them (packages/user/KeyRoots/service/src/lib.rs). */
const SetArgs = psio.record("set", { expectVersion: psio.u32, suite: psio.u8, encRoot: psio.bytes, sigRoot: psio.bytes });
const fromHex = (hex: string) => Uint8Array.from(hex.match(/../g) ?? [], (b) => parseInt(b, 16));
const toHex = (bytes: Uint8Array) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");

export type Roots = { enc: string; sig: string };

/** The packed arguments of the one action this module sends. */
export const packSet = (roots: Roots): Uint8Array => SetArgs.encodeChecked({ expectVersion: 0, suite: SUITE, encRoot: fromHex(roots.enc), sigRoot: fromHex(roots.sig) });

/** One of the account's own published keys, an app each (`key-roots`' `AppKey` row): 1 a plain key, 2 an extended one. */
/** `kind` 0: NO ROW, and the person's remove holds (the app is not let publish it again from this device until they say). */
/**
 * `other`: THE ROW HOLDS A KEY THIS DEVICE'S PASSKEY DOES NOT MAKE (the host learnt it when it would have published,
 * ./publications.ts): what is sealed to it cannot be opened here. THE ACCOUNT'S OWN ROW is listed only then, as the
 * app `ACCOUNT_ROW` with `kind` `KIND_ACCOUNT`.
 */
export type KeyRow = { app: string; kind: number; other?: true };
/** The account's own row (its first-contact key) among the rows: no app's name. */
export const ACCOUNT_ROW = "";
export const KIND_ACCOUNT = 3;
/** `key-roots::removeAppKey`'s argument, as the service reads it. */
const RemoveArgs = psio.record("removeAppKey", { app: psio.u64 });
/** `key-roots::removeAccount`'s arguments: none. */
const NoArgs = psio.record("removeAccount", {});
export const packRemoveAccount = (): Uint8Array => NoArgs.encodeChecked({});

export type RootsDoors = {
    /** The chain's id, hex. */
    chain: string;
    /** The vault's frame beside this one, asked as Supervisor's own `host` (vault-client.ts). */
    vault(
        request:
            | { op: "ks/roots"; account: string }
            | { op: "ks/sign"; digest: string; publicKey: string }
            | { op: "ks/account-keys"; account: string }
            | { op: "ks/app-pub" | "ks/app-xpub"; account: string; app: string; label: string },
    ): Promise<AppKeySaid>;
    /** The account's OWN published keys, an app each (`key-roots`' `myAppKeys`, asked with the account's token). Throws where they cannot be read. */
    rows(account: string): Promise<KeyRow[]>;
    /** The account's row in `key-roots`: its roots; null: it has none. Throws where that cannot be read (no such service, the node). */
    published(account: string): Promise<Roots | null>;
    /** The key the account signs with, as the chain has it: the verify service and the key (hex DER). */
    activeKey(account: string): Promise<{ verifier: string; der: string }>;
    /** The head block as a signer needs it (`/common/tapos/head`). */
    head(): Promise<{ refBlockIndex: number; refBlockSuffix: number; time: string }>;
    /** Sends the signed transaction and waits for its block. Throws with the node's reason. */
    push(signed: Uint8Array): Promise<void>;
    sha256(bytes: Uint8Array): Promise<Uint8Array>;
    /** Whether the account has its own row (`key-roots`' `Account`: the first-contact key). Throws where that cannot be read. */
    accountRow(account: string): Promise<boolean>;
    /** The apps whose row the host marked as holding a key this device's passkey does not make (`ACCOUNT_ROW`: the account's own). */
    others(account: string): Promise<string[]>;
    /**
     * WHETHER THE ROW THE CHAIN HOLDS NOW for `app` (`ACCOUNT_ROW`: the account's own) HOLDS THE KEY THIS DEVICE'S
     * VAULT MAKES: read from the chain and asked of the vault at this moment, not remembered. Undefined where it
     * cannot be told (no row, a vault that does not say, a directory that does not answer).
     */
    mine(account: string, app: string): Promise<boolean | undefined>;
    /** What this device remembers (this origin's storage): nothing secret is kept in it. */
    kept: { get(key: string): string | null; set(key: string, value: string): void };
    /**
     * THE HOLD of a row the person removed (the host's mark `removed`, ./publications.ts): `hold` writes it, `release`
     * takes it away (and with it whatever this device believed of the row), `held` says the apps that have it.
     */
    hold(account: string, app: string): Promise<void>;
    release(account: string, app: string): Promise<void>;
    held(account: string): Promise<string[]>;
    /** Milliseconds. */
    now(): number;
};

/** How long "this account's roots are another passkey's" is believed on this device before the chain is read again. */
export const OTHER_FOR_MS = 24 * 60 * 60 * 1000;

/**
 * What became of it:
 * - `published`: the row was written now;
 * - `same`: the row has this vault's roots (now, or as this device remembers);
 * - `other-passkey`: the row has other roots than this vault makes. Nothing was sent;
 * - `no-vault`: the vault's frame could not say the roots (locked, not on this device, kept apart). Nothing was asked of the chain.
 */
export type RootsOutcome = "published" | "same" | "other-passkey" | "no-vault";

const keptName = (chain: string, account: string) => `psibase-key-roots:${chain}:${account}`;
/** A sequence signed in hash mode is good for this long after the head it names (common-lib tapos.ts, `HASH_SIGN_AHEAD_SECONDS`). */
const AHEAD_SECONDS = 8;

const rootsOf = (said: AppKeySaid): Roots | undefined => {
    const value = said.ok ? (said.value as { enc?: unknown; sig?: unknown } | undefined) : undefined;
    if (!value || typeof value.enc !== "string" || typeof value.sig !== "string") return undefined;
    // (Two roots, and two DIFFERENT ones: the chain refuses a pair that is one key twice, and so does this.)
    return ROOT_HEX.test(value.enc) && ROOT_HEX.test(value.sig) && value.enc !== value.sig ? { enc: value.enc, sig: value.sig } : undefined;
};

/** What the dock is told (common-lib messaging, `key-roots`). */
export type RootsState = "published" | "unpublished" | "other-passkey" | "no-vault";

export type RootsWhose = { ok: true; account: string; press: boolean } | { ok: false; code: "refused" | "another-account"; message: string };
/**
 * Whose roots a `key-roots` request is about and whether it carries the person's press, or why it is not taken.
 * `sessionApp`: the app of the origin that posted; `channel`: what this frame made the channel as; `user`: whom the
 * channel's host runs as. ONLY THE DOCK'S OWN CHANNEL (not an app's page at its own address, not an app's page the
 * dock shows, not the terminal page), only for the account it runs as; and a `press` that is not the boolean `true`
 * is no press.
 */
export const rootsWhose = (sessionApp: string, channel: { app: string; shell?: string; terminal?: boolean }, user: string | undefined, request: { as: unknown; press?: unknown }): RootsWhose => {
    if (sessionApp !== DOCK_APP || channel.app !== DOCK_APP || channel.shell !== undefined || channel.terminal === true)
        return { ok: false, code: "refused", message: "only the dock's own panel asks about an account's key roots" };
    if (!user || typeof request.as !== "string" || request.as !== user) return { ok: false, code: "another-account", message: "this page is not signed in as that account" };
    return { ok: true, account: user, press: request.press === true };
};

/** Whether `account`'s key roots are published: this device's memory, or one read of the chain's row. The vault is not asked and nothing is sent. Throws where the row cannot be read. */
export const rootsState = async (account: string, doors: Pick<RootsDoors, "chain" | "published" | "kept">): Promise<RootsState> => {
    if (accountNumber(account) === undefined) throw new Error(failure("host", "not an account"));
    if (doors.kept.get(keptName(doors.chain, account)) === "same") return "published";
    return (await doors.published(account)) ? "published" : "unpublished";
};

/**
 * THE ONE DOOR to both: what a `key-roots` request does. Without the person's press it only looks (`rootsState`);
 * with it, it publishes if there is no row (`ensureRoots`).
 */
export const rootsAsked = async (account: string, press: boolean, doors: RootsDoors): Promise<RootsState> => {
    if (press !== true) return rootsState(account, doors);
    const outcome = await ensureRoots(account, doors);
    return outcome === "same" ? "published" : outcome;
};

/** Makes sure `account`'s key roots are published, if this device's vault can say them. CALLED ONLY FOR THE PERSON'S PRESS (`rootsAsked`). Throws where the chain could not be read or the transaction was not applied: the next page tries again. */
export const ensureRoots = async (account: string, doors: RootsDoors): Promise<RootsOutcome> => {
    if (accountNumber(account) === undefined) throw new Error(failure("host", "not an account"));
    const name = keptName(doors.chain, account);
    const known = doors.kept.get(name) ?? "";
    if (known === "same") return "same";
    const since = /^other:([0-9]{1,16})$/.exec(known);
    if (since && doors.now() - Number(since[1]) < OTHER_FOR_MS && doors.now() >= Number(since[1])) return "other-passkey";
    const mine = rootsOf(await doors.vault({ op: "ks/roots", account }));
    if (!mine) return "no-vault";
    const theirs = await doors.published(account);
    if (theirs) {
        if (theirs.enc !== mine.enc || theirs.sig !== mine.sig) {
            doors.kept.set(name, `other:${doors.now()}`);
            return "other-passkey";
        }
        doors.kept.set(name, "same");
        return "same";
    }
    // No row: the one transaction, which the person's press asked for.
    if (!(await sendAlone(account, "set", packSet(mine), doors))) return "no-vault";
    doors.kept.set(name, "same");
    return "published";
};

/**
 * ONE TRANSACTION OF ONE ACTION of `key-roots`, sent by `account` alone: what THE PERSON'S PRESS in the dock's panel
 * asked for, and nothing else calls this. Hash mode (signed by the vault and sent at once). False: the vault did not
 * sign (it keeps no key for the one the chain has), and nothing was sent. Throws where the chain could not be read or
 * refused the transaction.
 */
const sendAlone = async (account: string, method: string, data: Uint8Array, doors: RootsDoors): Promise<boolean> => {
    const [key, head] = await Promise.all([doors.activeKey(account), doors.head()]);
    const verifier = accountNumber(key.verifier);
    const seconds = Math.floor(Date.parse(head.time) / 1000);
    if (verifier === undefined || !/^(?:[0-9a-f]{2})+$/.test(key.der) || !Number.isSafeInteger(seconds)) throw new Error(failure("host", "the account's key or the chain's head could not be read"));
    const transaction = packTransaction(
        [{ sender: account, service: KEY_ROOTS, method, data }],
        { expiration: BigInt(seconds + AHEAD_SECONDS), refBlockSuffix: head.refBlockSuffix, flags: 0, refBlockIndex: head.refBlockIndex },
        [{ service: verifier, data: fromHex(key.der) }],
    );
    const signed = await doors.vault({ op: "ks/sign", digest: toHex(await doors.sha256(transaction)), publicKey: key.der });
    const signature = signed.ok ? (signed.value as { signature?: unknown } | undefined)?.signature : undefined;
    if (typeof signature !== "string" || !/^[0-9a-f]{128}$/.test(signature)) return false;
    await doors.push(packSignedTransaction(transaction, [fromHex(signature)]));
    return true;
};

/** The packed argument of `removeAppKey`; undefined: `app` is not an account's name. */
export const packRemove = (app: string): Uint8Array | undefined => {
    const number = accountNumber(app);
    return number === undefined ? undefined : RemoveArgs.encodeChecked({ app: number });
};

/**
 * THE ACCOUNT'S OWN PUBLISHED KEYS, for the dock's panel (the `key-rows` request): the rows as the chain has them.
 * `remove` WITH THE PERSON'S PRESS: that app's row is removed first, by one transaction of the account's
 * (`removeAppKey`), AND HELD (the app does not publish it again from this device); the rows are read again, and a
 * held app with no row is listed with `kind` 0. The same press on such an app LIFTS THE HOLD and sends nothing.
 * Without a press nothing is sent and nothing changes, whatever is named. The vault is
 * asked only to sign. (A key published again from the same passkey is the same key: removing makes no new one.)
 * Throws where the rows could not be read, the vault did not sign, or the chain refused.
 */
export const keyRowsAsked = async (account: string, remove: string | undefined, press: boolean, doors: RootsDoors): Promise<KeyRow[]> => {
    if (accountNumber(account) === undefined) throw new Error(failure("host", "not an account"));
    const others = () => doors.others(account).catch(() => [] as string[]);
    const unsigned = () => new Error(failure("vault-locked", "this device's vault could not sign for the account just now: nothing was sent"));
    // A MARK IS THIS DEVICE'S MEMORY AND CAN BE STALE (the wrong key was removed elsewhere and this device's
    // published since). So "it is a wrong key" is the mark AND what the chain and the vault say NOW: only a row
    // known not to hold this device's key is removed as one. Where that cannot be told, it is not.
    const wrongNow = async (app: string) => (await others()).includes(app) && (await doors.mine(account, app).catch(() => undefined)) === false;
    if (remove === ACCOUNT_ROW && press === true) {
        // THE ACCOUNT'S OWN ROW goes only where it holds a key this device's passkey does not make, and it is there.
        // NO HOLD: the person removed a WRONG key, and this device's goes with the next thing they do.
        if ((await others()).includes(ACCOUNT_ROW) && (await doors.accountRow(account))) {
            const mine = await doors.mine(account, ACCOUNT_ROW).catch(() => undefined);
            if (mine === false) {
                if (!(await sendAlone(account, "removeAccount", packRemoveAccount(), doors))) throw unsigned();
                await doors.release(account, ACCOUNT_ROW);
            } else if (mine === true) {
                // (The mark was stale: the row holds this device's key. Nothing is removed; the mark goes.)
                await doors.release(account, ACCOUNT_ROW);
            } else throw new Error(failure("host", "whether that key is this device's could not be told just now: nothing was removed"));
        }
    } else if (remove !== undefined && press === true) {
        const data = packRemove(remove);
        if (!data) throw new Error(failure("host", "not an app"));
        // (Only a row that is there: a press on a row another device already removed sends nothing.)
        if ((await doors.rows(account)).some((row) => row.app === remove)) {
            if (await wrongNow(remove)) {
                // A WRONG KEY REMOVED DOES NOT HOLD: the mark goes, and the app publishes this device's key with
                // the person's next transaction there.
                if (!(await sendAlone(account, "removeAppKey", data, doors))) throw unsigned();
                await doors.release(account, remove);
            } else {
                // THE REMOVE OF THIS DEVICE'S OWN KEY HOLDS: the app's plugin is answered `removed` and queues
                // nothing, until the person says otherwise. THE HOLD IS WRITTEN FIRST, so that a frame closed
                // while the transaction is out leaves the row held, never removed and free to come back; it is
                // lifted again where nothing was sent.
                await doors.hold(account, remove);
                const sent = await sendAlone(account, "removeAppKey", data, doors).catch(async (e: unknown) => {
                    await doors.release(account, remove).catch(() => undefined);
                    throw e;
                });
                if (!sent) {
                    await doors.release(account, remove).catch(() => undefined);
                    throw unsigned();
                }
            }
        } else if ((await doors.held(account)).includes(remove)) {
            // THE PRESS ON A REMOVED APP ("Publish again"): the hold is lifted and nothing is sent. The app's next
            // `app_publish` queues its row, and it rides the person's next transaction there.
            await doors.release(account, remove);
        }
    }
    const rows = await doors.rows(account);
    const held = await doors.held(account).catch(() => [] as string[]);
    const other = await others();
    // (A mark is this device's memory: the account's row is listed only while the chain still has one.)
    const own = other.includes(ACCOUNT_ROW) && (await doors.accountRow(account).catch(() => false)) ? [{ app: ACCOUNT_ROW, kind: KIND_ACCOUNT, other: true as const }] : [];
    return [...own, ...rows.map((row) => (other.includes(row.app) ? { ...row, other: true as const } : row)), ...held.filter((app) => !rows.some((row) => row.app === app)).map((app) => ({ app, kind: 0 }))];
};
