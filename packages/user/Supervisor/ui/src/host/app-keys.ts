// THE USER'S KEY IN AN APP, USED BY THE VAULT for that app's plugin
// (packages/user/Vault/README.md, "Key roots"; the host services
// `app_decap` and `app_sign` of rust/psibase_client_plugin/src/host.rs).
//
// A plugin never holds its user's private key in the app: it asks the host
// for what the key does, and the vault's frame does it. Three things are
// decided on this side and nowhere else:
//
//   - WHICH APP: the app whose plugin asks, by the broker's stamp
//     (`call.app`). A plugin cannot name an app; no argument is one.
//   - WHICH ACCOUNT: the host's own user. No argument is one.
//   - WHAT COMES BACK: for `app_decap`, the 32-byte secret of each box (of
//     use for that one box); for `app_sign`, a 64-byte signature of each
//     digest. Anything else the vault's frame says is a failure here: no
//     other member of its answer is ever passed on.
//
// The vault checks every item again itself (lengths, the count, the
// context's size): what is checked here is only what lets this side say a
// plain sentence before anything crosses.
//
// BYTES: a call's byte arguments are made bytes at once (./call-bytes.ts)
// and the vault's frame is asked with them as they are; its answer's bytes
// are read by what they are (`answeredBytes`) and stay bytes in this host.
// Hex is made only where a call is answered.
import { bytesExactly, bytesOfAnySize } from "../../../../Vault/ui/src/keystore-wire";
import { bytesOfCall, hexOfBytes } from "./call-bytes";
import { failure } from "./failure";
import type { KeyAskRequest } from "./key-ask";
import type { VaultSaid } from "./seal";
import type { SealedRunRequest } from "./sealed-run";
import type { OwnKeyRequest } from "./vault-keys";

export type AppKeyMethod = "app_decap" | "app_sign" | "app_pub" | "app_xpub";

/**
 * Which of the user's keys in the app (packages/user/Vault/ui/src/keystore.ts `KeyRefSaid`). Absent: the key under
 * the account's key root. `child`: the number itself (a bigint: it goes up to 2^64 - 1), as the vault's message
 * carries it.
 */
export type AppKeyRef = { kind: "plain"; label: string } | { kind: "child"; label: string; child: bigint } | { kind: "first-contact" };

/**
 * What the vault's frame is asked (packages/user/Vault/ui/src/keystore.ts, `ks/app-decap` and `ks/app-sign`), less
 * the account: the frame that asks says whose it is. AS THE VAULT'S MESSAGE CARRIES IT: every byte member is a
 * Uint8Array (packages/user/Vault/ui/src/keystore-wire.ts `KS_FIELDS`).
 */
export type AppKeyRequest =
    | { op: "ks/app-decap"; app: string; expected?: Uint8Array; key?: AppKeyRef; items: { eph: Uint8Array; context: Uint8Array }[] }
    | { op: "ks/app-pub"; app: string; label: string }
    | { op: "ks/app-xpub"; app: string; label: string }
    | { op: "ks/app-sign"; app: string; expected?: Uint8Array; items: { digest: Uint8Array; context: Uint8Array }[] }
    // (No plugin's: the host's own question, `ownKeysOf` below.)
    | { op: "ks/account-keys" }
    // (No plugin's either: the account's two older key roots, public, for the publication suffix; `ownKeysOf`.)
    | { op: "ks/roots" }
    // (The ask: the key directory's plugin's alone, ./key-ask.ts.)
    | KeyAskRequest
    // (The app's own sub-seed keys, for its own plugin in its own page's call: ./vault-keys.ts.)
    | OwnKeyRequest
    | SealedRunRequest;
/** What a plugin's call asks (`appKeyRequest`). */
export type PluginKeyRequest = Exclude<AppKeyRequest, { op: "ks/account-keys" } | { op: "ks/roots" } | KeyAskRequest | OwnKeyRequest | SealedRunRequest>;

/** The vault's frame's answer as it came (its bytes as bytes), with what it says goes with a refusal (never anything secret). */
export type AppKeySaid = VaultSaid & { detail?: Record<string, unknown> };

/** Has the vault's frame do it for `account`. Only a document can: a worker's host asks one of its frames. */
export type AppKeyDoor = (account: string, request: AppKeyRequest) => Promise<AppKeySaid>;

/** The failure kinds of rust/psibase_client_plugin/src/lib.rs that are this service's own. */
export const VAULT_LOCKED = "vault-locked";
export const VAULT_APART = "vault-apart";
export const OTHER_PASSKEY = "other-passkey";

/** As the vault has them (key-roots.ts `MAX_CONTEXT`, session.ts `MAX_APP_ITEMS`). */
export const MAX_CONTEXT = 256;
export const MAX_APP_ITEMS = 256;

/**
 * A BYTE MEMBER OF THE VAULT'S ANSWER, of one of `sizes` (none named: of any size): its bytes in a new array of
 * their own, read by what the value is (keystore-wire.ts). Undefined: it is not that (text, the hex of the very
 * bytes too; a bare buffer; another size), and nothing is made of it.
 */
export const answeredBytes = (value: unknown, ...sizes: number[]): Uint8Array | undefined => {
    try {
        return sizes.length ? bytesExactly(value, sizes, "the answer") : bytesOfAnySize(value, "the answer");
    } catch {
        return undefined;
    }
};
/** Whether two byte values are the same bytes. */
export const sameBytes = (a: Uint8Array, b: Uint8Array): boolean => a.length === b.length && a.every((byte, at) => byte === b[at]);

/** As the vault and the runtime have them (app-keys.ts `isLabel`, host.rs `is_app_label`). */
const LABEL = /^[a-z0-9][a-z0-9._-]{0,31}$/;
const NOT_A_LABEL = "a label is 1 to 32 of a-z, 0-9, '.', '_' and '-', and starts with a letter or a digit";
const NOT_A_KEY = "a key is the app's plain key, a child of its extended key, or its first-contact key";
/** The kinds of rust/psibase_client_plugin/src/host.rs `app_key`. */
const KEY_KIND = { root: 0, plain: 1, child: 2, firstContact: 3 } as const;

/** The plugin's `AppKey { kind, label, child }` as the vault's frame is told it; undefined: the root's key; a string: why it is not one. */
const keyRef = (said: unknown): AppKeyRef | undefined | string => {
    const { kind, label, child } = (said ?? {}) as { kind?: unknown; label?: unknown; child?: unknown };
    // (A 64-bit number comes as a number or as its decimal text.)
    const selector = typeof child === "number" && Number.isSafeInteger(child) && child >= 0 ? String(child) : typeof child === "string" && /^(?:0|[1-9][0-9]{0,19})$/.test(child) ? child : undefined;
    if (selector === undefined || BigInt(selector) >= 1n << 64n || typeof label !== "string") return NOT_A_KEY;
    const bare = label === "" && selector === "0";
    switch (kind) {
        case KEY_KIND.root:
            return bare ? undefined : NOT_A_KEY;
        case KEY_KIND.firstContact:
            return bare ? { kind: "first-contact" } : NOT_A_KEY;
        case KEY_KIND.plain:
            return !LABEL.test(label) ? NOT_A_LABEL : selector !== "0" ? NOT_A_KEY : { kind: "plain", label };
        case KEY_KIND.child:
            return !LABEL.test(label) ? NOT_A_LABEL : selector === "0" ? "a child is a number that is not 0" : { kind: "child", label, child: BigInt(selector) };
        default:
            return NOT_A_KEY;
    }
};

/** The request for the vault's frame, or (a string) why the arguments are not one. `app`: the broker's stamp. */
export const appKeyRequest = (method: AppKeyMethod, app: string, args: unknown): PluginKeyRequest | string => {
    if (method === "app_pub" || method === "app_xpub") {
        const label = (args as { label?: unknown } | undefined)?.label;
        if (typeof label !== "string" || !LABEL.test(label)) return NOT_A_LABEL;
        return { op: method === "app_pub" ? "ks/app-pub" : "ks/app-xpub", app, label };
    }
    const { expected, items } = (args ?? {}) as { expected?: unknown; items?: unknown };
    const ref = method === "app_decap" ? keyRef((args as { key?: unknown } | undefined)?.key) : undefined;
    if (typeof ref === "string") return ref;
    const key = bytesOfCall(expected ?? "");
    if (key === undefined || (key.length !== 0 && key.length !== 33)) return "the expected key is 33 bytes, or empty";
    if (!Array.isArray(items) || items.length === 0) return "nothing to do: no items";
    if (items.length > MAX_APP_ITEMS) return `at most ${MAX_APP_ITEMS} items at a time`;
    const [member, bytes] = method === "app_decap" ? (["eph", 33] as const) : (["digest", 32] as const);
    const out: { value: Uint8Array; context: Uint8Array }[] = [];
    for (const item of items as Record<string, unknown>[]) {
        const value = bytesOfCall(item?.[member]);
        const context = bytesOfCall(item?.context);
        if (value === undefined || value.length !== bytes) return method === "app_decap" ? "a box's one-time key is 33 bytes" : "a digest is 32 bytes";
        if (context === undefined || context.length === 0 || context.length > MAX_CONTEXT) return `a context is 1 to ${MAX_CONTEXT} bytes: the message type and its version`;
        out.push({ value, context });
    }
    const with_ = key.length ? { expected: key } : {};
    return method === "app_decap"
        ? { op: "ks/app-decap", app, ...with_, ...(ref ? { key: ref } : {}), items: out.map(({ value, context }) => ({ eph: value, context })) }
        : { op: "ks/app-sign", app, ...with_, items: out.map(({ value, context }) => ({ digest: value, context })) };
};

/**
 * What the plugin is answered from what the vault's frame said: the bytes of exactly the size the operation makes,
 * one an item, AS THE HEX THE CALL IS ANSWERED WITH (made here and nowhere before), and nothing else of the answer.
 * A refusal THROWS the failure, in this side's own words: the vault's text is not passed on.
 */
export const appKeyAnswer = (request: PluginKeyRequest, said: AppKeySaid): string[] | string => {
    if (said.ok) {
        if (request.op === "ks/app-pub" || request.op === "ks/app-xpub") {
            // A PUBLIC key, of exactly its size: 33 bytes, or 65 for an extended one.
            const key = answeredBytes((said.value as Record<string, unknown> | undefined)?.key, request.op === "ks/app-pub" ? 33 : 65);
            if (key) return hexOfBytes(key);
            throw new Error(failure("host", "the vault's answer was not understood"));
        }
        const [member, size] = request.op === "ks/app-decap" ? (["secrets", 32] as const) : (["signatures", 64] as const);
        const out = (said.value as Record<string, unknown> | undefined)?.[member];
        const each = Array.isArray(out) && out.length === request.items.length ? out.map((o) => answeredBytes(o, size)) : undefined;
        if (each && each.every((o) => o !== undefined)) return (each as Uint8Array[]).map(hexOfBytes);
        throw new Error(failure("host", "the vault's answer was not understood"));
    }
    switch (said.code) {
        case "locked":
            throw new Error(failure(VAULT_LOCKED, "your vault is locked on this device: open it with your passkey"));
        case "not-here":
            // By the vault's own word (`partition`): this browser keeps its storage apart under this page.
            if (said.detail?.partition === true) throw new Error(failure(VAULT_APART, "this browser keeps your vault apart from this page: your key in this app cannot be used here"));
            throw new Error(failure(VAULT_LOCKED, "your vault is not on this device: enter with your passkey"));
        case "no-secret":
            // The dock's grant here is from before it carried what the keys are made from: entering the dock again places one that does.
            throw new Error(failure(VAULT_APART, "your keys are not set up on this page yet: sign out and sign in again to finish setting them up"));
        case "expected-public-key-mismatch":
            throw new Error(failure(OTHER_PASSKEY, "this device's passkey is not the one your account's key roots were made with"));
        case "invalid-input":
            // (One item that is not a point of the curve refuses the whole call: nothing is answered for the others.)
            throw new Error(failure("host", said.detail?.reason === "invalid-key" ? "an item's one-time key is not a point of the curve: nothing was done" : "the vault refused the request as malformed"));
        default:
            throw new Error(failure("host", "the vault could not be asked"));
    }
};

/**
 * THE USER'S OWN PUBLIC KEYS AS THEIR VAULT SAYS THEM NOW (bytes, as it answered them), for the check of a
 * publication (./consent.ts, the publication suffix): the account's first-contact key (65 bytes), and its plain (33)
 * and extended (65) keys in `app` under the label the published key is made with. A member the vault did not say
 * is absent.
 */
export type OwnKeys = {
    firstContact?: Uint8Array;
    plain?: Uint8Array;
    extended?: Uint8Array;
    /**
     * THE ACCOUNT'S TWO OLDER KEY ROOTS (public, 65 bytes each, and two DIFFERENT ones), where the vault said them:
     * what `key-roots::set` publishes. Absent where it said none; the three keys above do not depend on it.
     */
    roots?: { enc: Uint8Array; sig: Uint8Array };
    /** THE VAULT DID NOT SAY THEM, and its own word for why (`locked`, `not-here`, `unavailable`, ...): then no key is here. */
    unsaid?: string;
};
/** The label an app's ONE published key is made under (packages/user/KeyRoots/APP-KEYS-DESIGN.md, section 6). */
export const PUBLISHED_LABEL = "enc";
/** (A root is 65 bytes, and its first is 2 or 3: a compressed point's.) */
const isRoot = (root: Uint8Array) => root.length === 65 && (root[0] === 2 || root[0] === 3);
/**
 * Asks the vault's frame (through `ask`, which says whose vault) for those three. Where the vault did not say all
 * three, NO KEY is answered and `unsaid` is its code for why (`locked`: open it; `not-here`: this browser keeps it
 * apart, or it is not on this device; `unavailable`: not reached). Whoever checks with that refuses; whoever would
 * ADD a publication adds none (./publications.ts). Never rejects.
 */
export const ownKeysOf = async (ask: (request: AppKeyRequest) => Promise<AppKeySaid>, app: string): Promise<OwnKeys> => {
    const key = (said: AppKeySaid, member: string, bytes: number): Uint8Array | undefined => answeredBytes((said.value as Record<string, unknown> | undefined)?.[member], bytes);
    try {
        // (The roots are asked beside the three and are not one of them: a vault that says no roots still says the keys.)
        const [account, plain, extended, older] = await Promise.all([
            ask({ op: "ks/account-keys" }),
            ask({ op: "ks/app-pub", app, label: PUBLISHED_LABEL }),
            ask({ op: "ks/app-xpub", app, label: PUBLISHED_LABEL }),
            ask({ op: "ks/roots" }).catch((): AppKeySaid => ({ ok: false, code: "unavailable" })),
        ]);
        const refused = [account, plain, extended].find((said) => !said.ok);
        if (refused) return { unsaid: typeof refused.code === "string" && /^[a-z-]{1,40}$/.test(refused.code) ? refused.code : "unavailable" };
        const [firstContact, p, x] = [key(account, "firstContact", 65), key(plain, "key", 33), key(extended, "key", 65)];
        const [enc, sig] = older.ok ? [key(older, "enc", 65), key(older, "sig", 65)] : [undefined, undefined];
        // (Two roots, and two DIFFERENT ones: the chain refuses a pair that is one key twice, and so does this.)
        const roots = enc && sig && !sameBytes(enc, sig) && isRoot(enc) && isRoot(sig) ? { enc, sig } : undefined;
        return { ...(firstContact ? { firstContact } : {}), ...(p ? { plain: p } : {}), ...(x ? { extended: x } : {}), ...(roots ? { roots } : {}) };
    } catch {
        return { unsaid: "unavailable" };
    }
};
