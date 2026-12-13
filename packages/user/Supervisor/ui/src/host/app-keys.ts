// THE USER'S KEY IN AN APP, USED BY THE VAULT for that app's plugin
// (packages/user/Vault/README.md, "Key roots"; the host services
// `app_decap`, `app_sign` and `app_secret` of rust/psibase_client_plugin/src/host.rs).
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
//     digest; for `app_secret`, the 32 bytes of the account's own in the
//     app for one context. Anything else the vault's frame says is a failure here: no
//     other member of its answer is ever passed on.
//
// The vault checks every item again itself (lengths, the count, the
// context's size): what is checked here is only what lets this side say a
// plain sentence before anything crosses.
import { failure } from "./failure";
import type { VaultSaid } from "./seal";

export type AppKeyMethod = "app_decap" | "app_sign" | "app_secret";

/** What the vault's frame is asked (packages/user/Vault/ui/src/keystore.ts, `ks/app-decap` and `ks/app-sign`), less the account: the frame that asks says whose it is. */
export type AppKeyRequest =
    | { op: "ks/app-decap"; app: string; expected?: string; items: { eph: string; context: string }[] }
    | { op: "ks/app-sign"; app: string; expected?: string; items: { digest: string; context: string }[] }
    | { op: "ks/app-secret"; app: string; expected?: string; context: string };

/** The vault's frame's answer as it comes, with what it says goes with a refusal (never anything secret). */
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

const HEX = /^(?:[0-9a-f]{2})*$/;
/** Bytes as a plugin's arguments carry them (hex of either case, or a list of numbers), as lowercase hex; undefined: not bytes. */
const hexOf = (value: unknown): string | undefined => {
    if (typeof value === "string") return HEX.test(value.toLowerCase()) ? value.toLowerCase() : undefined;
    if (Array.isArray(value) && value.every((b) => Number.isInteger(b) && b >= 0 && b <= 255)) return (value as number[]).map((b) => b.toString(16).padStart(2, "0")).join("");
    return undefined;
};

/** The request for the vault's frame, or (a string) why the arguments are not one. `app`: the broker's stamp. */
export const appKeyRequest = (method: AppKeyMethod, app: string, args: unknown): AppKeyRequest | string => {
    const { expected, items } = (args ?? {}) as { expected?: unknown; items?: unknown };
    const key = hexOf(expected ?? "");
    if (key === undefined || (key.length !== 0 && key.length !== 66)) return "the expected key is 33 bytes, or empty";
    if (method === "app_secret") {
        const context = hexOf((args as { context?: unknown } | null)?.context);
        if (context === undefined || context.length === 0 || context.length > MAX_CONTEXT * 2) return `a context is 1 to ${MAX_CONTEXT} bytes: what the secret is for and its version`;
        return { op: "ks/app-secret", app, ...(key ? { expected: key } : {}), context };
    }
    if (!Array.isArray(items) || items.length === 0) return "nothing to do: no items";
    if (items.length > MAX_APP_ITEMS) return `at most ${MAX_APP_ITEMS} items at a time`;
    const [member, bytes] = method === "app_decap" ? (["eph", 33] as const) : (["digest", 32] as const);
    const out: { value: string; context: string }[] = [];
    for (const item of items as Record<string, unknown>[]) {
        const value = hexOf(item?.[member]);
        const context = hexOf(item?.context);
        if (value === undefined || value.length !== bytes * 2) return method === "app_decap" ? "a box's one-time key is 33 bytes" : "a digest is 32 bytes";
        if (context === undefined || context.length === 0 || context.length > MAX_CONTEXT * 2) return `a context is 1 to ${MAX_CONTEXT} bytes: the message type and its version`;
        out.push({ value, context });
    }
    const with_ = key ? { expected: key } : {};
    return method === "app_decap"
        ? { op: "ks/app-decap", app, ...with_, items: out.map(({ value, context }) => ({ eph: value, context })) }
        : { op: "ks/app-sign", app, ...with_, items: out.map(({ value, context }) => ({ digest: value, context })) };
};

/**
 * What the plugin is answered from what the vault's frame said: one hex string an item, of exactly the size the
 * operation makes, and nothing else of the answer. A refusal THROWS the failure, in this side's own words: the
 * vault's text is not passed on.
 */
export const appKeyAnswer = (request: AppKeyRequest, said: AppKeySaid): string[] | string => {
    if (said.ok) {
        if (request.op === "ks/app-secret") {
            const secret = (said.value as Record<string, unknown> | undefined)?.secret;
            if (typeof secret === "string" && secret.length === 64 && HEX.test(secret)) return secret;
            throw new Error(failure("host", "the vault's answer was not understood"));
        }
        const [member, size] = request.op === "ks/app-decap" ? (["secrets", 64] as const) : (["signatures", 128] as const);
        const out = (said.value as Record<string, unknown> | undefined)?.[member];
        if (Array.isArray(out) && out.length === request.items.length && out.every((o) => typeof o === "string" && o.length === size && HEX.test(o))) return out as string[];
        throw new Error(failure("host", "the vault's answer was not understood"));
    }
    switch (said.code) {
        case "locked":
            throw new Error(failure(VAULT_LOCKED, "your vault is locked on this device: open it with your passkey"));
        case "not-here":
            // By the vault's own word (`partition`): this browser keeps its storage apart under this page.
            if (said.detail?.partition === true) throw new Error(failure(VAULT_APART, "this browser keeps your vault apart from this page: your key in this app cannot be used here"));
            throw new Error(failure(VAULT_LOCKED, "your vault is not on this device: enter with your passkey"));
        case "expected-public-key-mismatch":
            throw new Error(failure(OTHER_PASSKEY, "this device's passkey is not the one your account's key roots were made with"));
        case "invalid-input":
            // (One item that is not a point of the curve refuses the whole call: nothing is answered for the others.)
            throw new Error(failure("host", said.detail?.reason === "invalid-key" ? "an item's one-time key is not a point of the curve: nothing was done" : "the vault refused the request as malformed"));
        default:
            throw new Error(failure("host", "the vault could not be asked"));
    }
};
