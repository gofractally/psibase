// What Supervisor's sign-in page and the vault say to each other about a
// passkey (gofractally/psibase#2334, section 8). Shared by both, so that
// what crosses between the origins is written down in one place.
//
// The passkey is the vault's: it is made for the vault's host, and its
// secret, the root made from it, the guest key, an account's owner key, the
// vault's wrap key and V never leave the vault's origin. Supervisor's page
// holds a HANDLE: a random name for "what this passkey unlocked", which the
// vault keeps (held.ts) and which means nothing anywhere else. With it the
// page asks for public keys, for signatures, and for the vault to be
// opened.
//
// ONE PRIVATE KEY CROSSES, and only by `pk/active-key`: an account's ACTIVE
// key, for Supervisor's plugin key store, until the account's own keys are
// vault objects (section 3).
import type { PasskeyLabel, PasskeyNotes } from "./labels";

/** A public key as the chain stores it (hex DER), and its sequence number. */
export interface KeySpec {
    key: string;
    seq: string;
}

/** What Supervisor is told about a passkey that was just used. None of it is secret. */
export interface Described {
    handle: string;
    /** Hex id of the chain the keys are for. */
    chainId: string;
    /** The guest key's public key (hex DER): who the passkey is to the node. */
    guestPublicKey: string;
    /** Base64url id of the passkey. */
    credentialId: string;
    /** Base64url user id of the passkey, when the browser reported it. */
    userId?: string;
    notes?: PasskeyNotes;
    notesWritten?: boolean;
    /** The passkey gives no secret and was used with its password. */
    passwordUsed?: boolean;
    /**
     * Set when the passkey was just made for a new account: the account's
     * public keys (sequence 0), for the service that creates it.
     */
    made?: { account: string; owner: KeySpec; active: KeySpec };
}

export interface ListedAccount {
    name: string;
    /** u64 values as decimal strings. */
    ownerSeq: string;
    activeSeq: string;
}

/** Requests to the vault's frame; taken from Supervisor's own top-level pages only. */
export type PasskeyOp =
    | { op: "pk/capabilities" }
    /** Uses a passkey, in the frame. `needs-page` when it has to be the vault's page. */
    | { op: "pk/get"; credentialId?: string; silent?: boolean }
    | { op: "pk/describe"; handle: string }
    | { op: "pk/release"; handle: string }
    /** A signature by the guest key over one of the two texts the node takes from it. */
    | { op: "pk/sign-guest"; handle: string; text: string }
    | { op: "pk/account-keys"; handle: string; account: string; ownerSeq: string; activeSeq: string }
    /** A signature by the account's owner key over a transaction's digest (hex). */
    | { op: "pk/sign-owner"; handle: string; account: string; ownerSeq: string; digest: string }
    /** THE ONE PRIVATE KEY THAT CROSSES: the account's active key. */
    | { op: "pk/active-key"; handle: string; account: string; ownerSeq: string; activeSeq: string }
    | { op: "pk/list-locator"; handle: string }
    | { op: "pk/list-open"; handle: string; blob: string }
    | { op: "pk/list-seal"; handle: string; accounts: ListedAccount[] }
    | { op: "pk/open-vault"; handle: string; account: string }
    | { op: "pk/relabel"; userId: string; label: PasskeyLabel }
    | { op: "pk/discard"; credentialId: string };

export interface Capabilities {
    /** The browser has passkeys at all. */
    supported: boolean;
    /** It can look for a passkey without showing a dialog. */
    silent: boolean;
    /** A password manager can be told to drop a passkey. */
    discard: boolean;
}

/** The account's active key in the forms Supervisor's page uses it in. */
export interface ActiveKey {
    /** PKCS#8 PEM, for the plugin key store. */
    pem: string;
    /** PKCS#8 PEM with the public key, as a key file. */
    filePem: string;
    wif: string;
    seq: string;
}

/** The vault's page for what a frame cannot do: /passkey.html?... */
export const PASSKEY_PAGE = "/passkey.html";

/** The texts the guest key signs. Nothing else is signed with it. */
export const GUEST_TEXTS = ["psibase guest login\n", "psibase account list\n"] as const;
