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
// NO PRIVATE KEY CROSSES. An account's active key, which signs its
// transactions, is derived here and kept in the vault's key store
// (keystore.ts), where the plugins' `host:crypto` has it sign; its holder
// can have it shown, on the vault's own page (page.ts `do=export`).
//
// ONE KEY IS HANDED IN, and never back: a key the person holds as a key
// file and pasted into the sign-in page, which hands it to the vault WITH
// THE NAME OF THE ACCOUNT IT IS FOR (`pk/keep-brought`) before the plugins
// are told of it. It was on that page already, and reached the vault's key
// store through the plugins before, with no name: nothing then said whose
// it was, and no sign-out took it (gofractally/psibase#3409).
//
// What Supervisor's page CARRIES between two documents of the vault, where
// a browser keeps them apart, is sealed to a key only the receiving one
// has, and the page cannot open it: what a passkey unlocked, from the
// vault's passkey page to its frame here (`pk/hop-begin`, `pk/hop-finish`),
// and an account's active key, from the vault's page on the way into an
// app to its frame here (`pk/key-begin`, `pk/key-finish`).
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
    /**
     * WHICH KIND OF ID THAT IS. True: no passkey was used; the account's secret key was typed in a passkey's place,
     * and the id is what stands in for a passkey's (secret-key.ts `standInId`). The sign-in page notes the kind with
     * the id, and asks no device for a passkey of that id (gofractally/psibase#3310). False: a passkey's own.
     */
    byKey: boolean;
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
    // (An account handed to this passkey's keys by a node's admin page: its two public keys at 0/0 and each one's
    // signature over the request's digest, which the vault builds itself. `session`: the guest key the browser is
    // signed in with. handover-proof.ts)
    | { op: "pk/handover-keys"; handle: string; account: string; state: string; session: string }
    /** A signature by the account's owner key over a transaction's digest (hex). */
    | { op: "pk/sign-owner"; handle: string; account: string; ownerSeq: string; digest: string }
    /**
     * Opens (or makes) the account's vault with its passkey and puts the
     * account's active key in the vault's key store, where the plugins
     * sign with it. Supervisor is told the public keys, and nothing else.
     */
    | { op: "pk/adopt"; handle: string; account: string; ownerSeq: string; activeSeq: string }
    | { op: "pk/list-locator"; handle: string }
    | { op: "pk/list-open"; handle: string; blob: string }
    | { op: "pk/list-seal"; handle: string; accounts: ListedAccount[] }
    | { op: "pk/open-vault"; handle: string; account: string }
    /**
     * Whether the account's signing key was sealed for a terminal from the
     * vault's page (cli-login/page.ts), and which key it was: so that the
     * account's settings can say so where the key is replaced. `{}` if not.
     */
    | { op: "pk/terminal"; account: string }
    /**
     * Whether the vault keeps a signing key for the account that still
     * stands (not which; keystore.ts `keepsAccountKey`): so that the sign-in
     * page can say why it asks for the passkey when a transaction found no
     * key the network takes. A key from before the account last left this
     * browser is not kept.
     */
    | { op: "pk/keeps-account-key"; account: string }
    /**
     * The account is signed out of this browser: its epoch is raised, which ends every hold of what a passkey unlocked;
     * the vault forgets the signing key it kept for it, whichever it is, and its grants; its vault here is locked; and
     * what is held for it from a backup file is held no longer (ops.ts; keystore.ts `signedOutHere`).
     */
    | { op: "pk/forget-account"; account: string }
    /**
     * A KEY THE PERSON BROUGHT AS A KEY FILE, for `account` (PKCS #8 in PEM armor, as the sign-in page read it): the
     * vault keeps it under that account's name, at the account's epoch as it is now, so that it goes when the account
     * is signed out of this browser (keystore.ts `keepBroughtKey`). ASKED BEFORE THE PLUGINS ARE TOLD OF THE KEY, so
     * that an account is never signed in with its key under no name. Answers `{ publicKey }`: the name the key is
     * kept under, as `ks/import` answers it. FAILS, AND KEEPS NOTHING, where the browser does not keep the account's
     * epoch: a key with nothing to judge it by could not be promised to go. No failure's words hold any of the key.
     */
    | { op: "pk/keep-brought"; account: string; privateKey: string }
    /**
     * The plugins refused the account that key was brought in for: `account` comes off the key kept under
     * `publicKey` (the name `pk/keep-brought` answered), and a key that then names nobody is deleted
     * (keystore.ts `dropBroughtKey`).
     */
    | { op: "pk/drop-brought"; account: string; publicKey: string }
    /**
     * Whether this frame sees the vault's own page's storage (`shared`), or
     * keeps storage of its own under the sign-in page, as in a browser that
     * keeps a framed origin's storage apart per site. The sign-in page then
     * takes the visitor through the vault's own page on the way into an app
     * (gofractally/psibase#2334, "keys in each app's partition").
     */
    | { op: "pk/place" }
    /**
     * The visitor PRESSED `account` for `app` on the sign-in page just now:
     * the vault notes it for its own page, once and for two minutes
     * (enter/chosen.ts). Never sent for an entry the page makes by itself.
     */
    /** Whether a one-time key waits with the node for `app` (transit.ts `otk`): left by the vault's frame in that app's entering page. Says nothing of it but that. */
    | { op: "pk/otk-waits"; app: string }
    | { op: "pk/chosen"; app: string; account: string }
    /**
     * The sign-in page GOES ON BY ITSELF into `app` as `account`, and its
     * own record has the app entered as that account: the vault notes it
     * for its own page, once and for two minutes (enter/again.ts), which
     * gives the app's pages again what they were given before, where its
     * own records say the same. Never sent for a press: that is `pk/chosen`.
     * Answers `{ mark }`: the note's mark, which the sign-in page puts in the
     * one address it sends the tab to (`en`), so that the note is that
     * visit's and no other's.
     */
    | { op: "pk/entered"; app: string; account: string }
    /**
     * On the way into `app` as `account`, with the request of the vault's
     * frame under the app's pages as it came (`request`, unread by the
     * page): where that frame says it already holds the account's grant,
     * a statement that the app is entered as the account now, signed with
     * the signing key this frame keeps for the account (enter/statement.ts),
     * to be carried where a sealed grant is carried. `{}` where there is
     * nothing to state (storage is shared, the request names no grant of
     * the account's, no key is kept for it here): the visitor then goes by
     * the vault's own page, which places the keys.
     */
    | { op: "pk/enter-as"; app: string; account: string; request: string }
    /**
     * Before the visitor is sent to the vault's passkey page: where this
     * frame does not share that page's storage, a one-time request for what
     * the passkey unlocks to be carried back sealed to this frame
     * (`request`, to be passed on unread as `to`); `{}` where it is shared.
     */
    /**
     * `intent`: every parameter of the address the visitor is about to be
     * sent to (but `to`, which this frame adds from its own answer): the
     * vault's own page does what it is asked only for that very address
     * (intent.ts).
     */
    | { op: "pk/hop-begin"; intent?: { params: Record<string, string> } }
    /** The same word, where nothing is to be carried back (the page that shows a signing key): the note alone. */
    | { op: "pk/intend"; params: Record<string, string> }
    /** Back from the passkey page with what it sealed for this frame (the address fragment's `pkg`): it is kept here under `handle`. */
    | { op: "pk/hop-finish"; handle: string; sealed: string }
    /**
     * Before the visitor is sent to the vault's page on the way into an app
     * (`/grant.html`), as `account`: where this frame does not share that
     * page's storage AND KEEPS NO SIGNING KEY FOR THE ACCOUNT (the account
     * was made on the vault's own page, or what this frame kept is gone), a
     * one-time request for the account's active key to be carried back
     * sealed to this frame (`request`, to be passed on unread as `signer`).
     * `{}` where storage is shared or a key is kept: nothing is to be
     * carried. (gofractally/psibase#3252)
     * `refused`: THE ACCOUNT'S LOGIN WAS JUST REFUSED FOR WANT OF THE KEY,
     * as the sign-in page found it. A key this frame keeps for the account
     * is then not the one the network takes (it was replaced on another
     * device, and no epoch moved here), and it does not hold the request
     * back. Taken only as `true`. Nothing is forgotten on that word: the
     * vault's own page, which reads the chain, decides what goes.
     */
    | { op: "pk/key-begin"; account: string; refused?: boolean }
    /**
     * Back from that page with what it sealed for this frame (the address
     * fragment's `vk`): the account's active key is kept here, as `pk/adopt`
     * keeps one, at the epoch it was handed on at. `{ kept }`: whether it
     * was; where it was not (no request of this frame's for the account,
     * nothing waiting with the node, not what was sealed, an epoch that has
     * moved since), nothing is kept and the passkey is the way, as before.
     */
    | { op: "pk/key-finish"; account: string; sealed: string }
    /**
     * Back from that page with NOTHING for this frame to open (the visitor said no, nobody was there to ask, the
     * page stopped or sealed nothing), or back in a tab that has no record of the round: the request this frame
     * keeps waiting is dropped, whichever account it was made for. It is not kept past the round it was made for.
     */
    | { op: "pk/key-drop" }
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

/** What `pk/adopt` says: the account's public keys, and what became of its vault. */
export interface Adopted {
    owner: KeySpec;
    active: KeySpec;
    vault: "created" | "restored" | "unlocked" | "wrong-passkey";
}

/** What `pk/terminal` says: when (seconds since 1970), and the public key (hex DER) of the key that was sealed. */
export interface TerminalNote {
    at?: number;
    publicKey?: string;
}

/** The vault's page for what a frame cannot do: /passkey.html?... */
export const PASSKEY_PAGE = "/passkey.html";

/** The texts the guest key signs. Nothing else is signed with it. */
export const GUEST_TEXTS = ["psibase guest login\n", "psibase account list\n"] as const;
