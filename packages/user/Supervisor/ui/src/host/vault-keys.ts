// AN APP'S OWN SUB-SEED KEYS IN THE VAULT, FOR THAT APP'S CLIENT PLUGIN (gofractally/psibase#2334, #2335; the host
// services `vault_status`, `vault_xpub`, `vault_sign`, `vault_names` and `vault_ticket` of
// rust/psibase_client_plugin/src/host.rs).
//
// The vault has always answered an app about the keys under that app's own sub-seeds (a BIP32 hierarchy on
// secp256k1 from a 24-word phrase: a Bitcoin wallet's keys), through `host:vault` in the older supervisor's frame.
// These calls are the same questions from the app's client plugin. As for every key the vault uses for a plugin
// (./app-keys.ts):
//
//   - WHICH APP: the app whose plugin asks, by the broker's stamp (`call.app`). No argument is one.
//   - WHICH ACCOUNT: the host's own user. No argument is one.
//   - WHAT COMES BACK: public keys, signatures, names, and a ticket for the vault's own page. Never a private
//     key, a seed or a phrase; no other member of the vault's answer is passed on.
//
// And one rule more, which host.ts keeps: ONLY INSIDE A CALL THE APP'S OWN PAGE BEGAN. A key under an app's
// sub-seed can hold value outside this network (bitcoin); nothing is signed with one because another app's page
// called the plugin, or because a message arrived.
//
// BYTES: what is signed and a tweak are made bytes of the call's arguments at once (./call-bytes.ts) and cross to
// the vault's frame as bytes; the extended key and the signatures come back as bytes and are made hex only where the
// call is answered.
import { bytesExactly } from "../../../../Vault/ui/src/keystore-wire";
import { OTHER_PASSKEY, VAULT_APART, VAULT_LOCKED, type AppKeySaid } from "./app-keys";
import { bytesOfCall, hexOfBytes } from "./call-bytes";
import { failure } from "./failure";

export type VaultKeyMethod = "vault_status" | "vault_xpub" | "vault_sign" | "vault_names" | "vault_ticket";
export const isVaultKeyMethod = (method: string): method is VaultKeyMethod => ["vault_status", "vault_xpub", "vault_sign", "vault_names", "vault_ticket"].includes(method);

/** The one suite these calls use: BIP32 on secp256k1 from a BIP39 phrase (packages/user/Vault/ui/src/derive.ts). */
const SUITE = "bip39-bip32-k1-v1";
/** A key as the vault's frame is told it (packages/user/Vault/ui/src/answer.ts `WireRef`): a tweak is 32 bytes. */
type KeyRef = { seed: string; suite: typeof SUITE; path: number[]; tweak?: Uint8Array };
/** What the vault's frame is asked about the app's own keys (answer.ts `OWN_OPS`). What is signed is 32 bytes. */
export type OwnOp =
    | { op: "status" }
    | { op: "extended-public"; key: KeyRef }
    | { op: "sign"; items: ({ kind: "ecdsa"; key: KeyRef; digest: Uint8Array } | { kind: "schnorr"; key: KeyRef; message: Uint8Array })[] }
    | { op: "list-imported" }
    | { op: "export-ticket" | "import-ticket"; seed: string };
/** The request for the vault's frame, less the account: the frame that asks says whose it is. */
export type OwnKeyRequest = { op: "ks/own"; app: string; request: OwnOp };

/** As the vault has them (answer.ts `MAX_ITEMS`, derive.ts `MAX_PATH`, `MAX_NAME`). */
export const MAX_VAULT_ITEMS = 256;
export const MAX_VAULT_PATH = 32;
const MAX_NAME = 32;
/** The kinds of rust/psibase_client_plugin/src/host.rs `vault_sign_kind` and `vault_ticket_kind`. */
const SIGN_KIND = { ecdsa: 0, schnorr: 1 } as const;
const TICKET_KIND = { show: 1, bringIn: 2 } as const;
/** `vault_state`. */
const STATE = { none: 0, locked: 1, unlocked: 2, unavailable: 3 } as const;

const NOT_A_NAME = `a seed's name is 1 to ${MAX_NAME} bytes`;
const nameOf = (value: unknown): string | undefined => (typeof value === "string" && value.length > 0 && new TextEncoder().encode(value).length <= MAX_NAME ? value : undefined);

/** The plugin's `VaultKey { seed, path, tweak }`; a string: why it is not one. `tweaked`: whether this use takes a tweak. */
const keyRef = (said: unknown, tweaked: boolean): KeyRef | string => {
    const { seed, path, tweak } = (said ?? {}) as { seed?: unknown; path?: unknown; tweak?: unknown };
    const name = nameOf(seed);
    if (name === undefined) return NOT_A_NAME;
    if (!Array.isArray(path) || path.length > MAX_VAULT_PATH || !path.every((step) => Number.isInteger(step) && step >= 0 && step <= 0xffffffff))
        return `a path is at most ${MAX_VAULT_PATH} steps, each a number below 2^32`;
    const add = bytesOfCall(tweak ?? "");
    if (add === undefined || (add.length !== 0 && (!tweaked || add.length !== 32))) return "a tweak is 32 bytes, for a Schnorr signature only; otherwise empty";
    return { seed: name, suite: SUITE, path: path as number[], ...(add.length ? { tweak: add } : {}) };
};

/** The request for the vault's frame, or (a string) why the arguments are not one. `app`: the broker's stamp. */
export const vaultKeyRequest = (method: VaultKeyMethod, app: string, args: unknown): OwnKeyRequest | string => {
    const own = (request: OwnOp): OwnKeyRequest => ({ op: "ks/own", app, request });
    const given = (args ?? {}) as Record<string, unknown>;
    switch (method) {
        case "vault_status":
            return own({ op: "status" });
        case "vault_names":
            return own({ op: "list-imported" });
        case "vault_ticket": {
            const seed = nameOf(given.seed);
            if (given.kind !== TICKET_KIND.show && given.kind !== TICKET_KIND.bringIn) return "a phrase is shown (1) or brought in (2)";
            if (seed === undefined) return NOT_A_NAME;
            return own({ op: given.kind === TICKET_KIND.show ? "export-ticket" : "import-ticket", seed });
        }
        case "vault_xpub": {
            const key = keyRef(given.key, false);
            return typeof key === "string" ? key : own({ op: "extended-public", key });
        }
        case "vault_sign": {
            const { items } = given;
            if (!Array.isArray(items) || items.length === 0) return "nothing to do: no items";
            if (items.length > MAX_VAULT_ITEMS) return `at most ${MAX_VAULT_ITEMS} items at a time`;
            const out: Extract<OwnOp, { op: "sign" }>["items"] = [];
            for (const item of items as Record<string, unknown>[]) {
                if (item?.kind !== SIGN_KIND.ecdsa && item?.kind !== SIGN_KIND.schnorr) return "a signature is ECDSA (0) or Schnorr (1)";
                const key = keyRef(item.key, item.kind === SIGN_KIND.schnorr);
                if (typeof key === "string") return key;
                const digest = bytesOfCall(item.digest);
                if (digest === undefined || digest.length !== 32) return "what is signed is 32 bytes";
                out.push(item.kind === SIGN_KIND.ecdsa ? { kind: "ecdsa", key, digest } : { kind: "schnorr", key, message: digest });
            }
            return own({ op: "sign", items: out });
        }
    }
};

const notUnderstood = () => new Error(failure("host", "the vault's answer was not understood"));
/**
 * A byte member of the vault's answer, of exactly its size, AS THE HEX THE CALL IS ANSWERED WITH. Read by what the
 * value is (keystore-wire.ts `bytesExactly`): text, or bytes of another size, is not what the call makes, and
 * nothing is made of it.
 */
const hexAnswered = (value: unknown, size: number, what: string): string => {
    try {
        return hexOfBytes(bytesExactly(value, size, what));
    } catch {
        throw notUnderstood();
    }
};

/**
 * What the plugin is answered from what the vault's frame said: exactly what the call makes, of exactly its size,
 * and nothing else of the answer. A refusal THROWS the failure, in this side's own words: the vault's text is not
 * passed on. (`vault_status` never throws: what could not be asked is a state.)
 */
export const vaultKeyAnswer = (request: OwnKeyRequest, said: AppKeySaid): unknown => {
    const inner = request.request;
    const value = (said.value ?? {}) as Record<string, unknown>;
    if (inner.op === "status") {
        if (said.ok) return value.state === "none" ? STATE.none : value.state === "locked" ? STATE.locked : value.state === "unlocked" ? STATE.unlocked : STATE.unavailable;
        // (Under an app's pages in a browser that keeps the vault apart, with nothing of the account placed there: to be opened.)
        return said.code === "locked" ? STATE.locked : STATE.unavailable;
    }
    if (said.ok) {
        switch (inner.op) {
            case "extended-public":
                // The BIP32 serialization: 78 bytes, answered as their hex (156 letters).
                return hexAnswered(value.key, 78, "the extended key");
            case "sign": {
                // One signature an item, each 64 bytes, answered as its hex (128 letters).
                const out = value.signatures;
                if (!Array.isArray(out) || out.length !== inner.items.length) throw notUnderstood();
                return out.map((signature) => hexAnswered(signature, 64, "a signature"));
            }
            case "list-imported":
                if (Array.isArray(value.names) && value.names.every((name) => typeof name === "string")) return value.names as string[];
                throw notUnderstood();
            default:
                if (typeof value.ticket === "string" && /^[A-Za-z0-9._~-]{1,2048}$/.test(value.ticket)) return value.ticket;
                throw notUnderstood();
        }
    }
    switch (said.code) {
        case "locked":
            throw new Error(failure(VAULT_LOCKED, "your vault is locked on this device: open it with your passkey"));
        case "not-here":
            if (said.detail?.partition === true) throw new Error(failure(VAULT_APART, "this browser keeps your vault apart from this page: this app's keys cannot be used here"));
            throw new Error(failure(VAULT_LOCKED, "your vault is not on this device: enter with your passkey"));
        case "no-secret":
            // The dock's grant here is from before it carried what the keys are made from: entering the dock again places one that does.
            throw new Error(failure(VAULT_APART, "your keys are not set up on this page yet: sign out and sign in again to finish setting them up"));
        case "expected-public-key-mismatch":
            throw new Error(failure(OTHER_PASSKEY, "this device's passkey is not the one this key was made with"));
        case "invalid-input":
        case "unsupported-suite":
        case "no-key":
            throw new Error(failure("host", "the vault refused the request"));
        default:
            throw new Error(failure("host", "the vault could not be asked"));
    }
};
