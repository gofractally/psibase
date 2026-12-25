// THE REQUESTS OF AN ADMIN WHO IS A SECRET KEY (gofractally/psibase#3019):
// `KeyRoute` (src/lib/admin-login.ts), as the page asks it of the node.
//
//   POST /admin-login/key/enroll/begin   {password}
//        -> {challenge, rpId, vault?: {publicKey, nonce}}
//   POST /admin-login/key/enroll/finish  {challenge, publicKey, signature, box?}
//        -> {signedIn, vault?} and a session
//   POST /admin-login/key/begin          {}
//        -> {challenge, rpId, vault?: {publicKey, nonce}}
//   POST /admin-login/key/finish         {challenge, signature, box?}
//        -> {signedIn, vault} and a session
//
// Every binary field base64url without padding, as the passkey's routes.
//
// A `begin` gives a challenge of the node's, good once and for the one
// thing it was asked for, and the vault's challenge. It gives NOTHING made
// from the key: not the public key and not the admin's identifier. The
// page needs neither to sign in (it makes both from the key it is given),
// and a visitor who is not signed in is told only that the admin is a key.
//
// A `finish` carries what a passkey's carries, in the key's form:
//
//   box         the unlock secret, made from the key's 32 bytes as from a
//               passkey's answer, in a box to the vault's challenge
//               (`boxFor`, the passkey's own call);
//   signature   the proof (`keyProof`, src/lib/admin-key-proof.ts): by the
//               sign-in key, over the purpose, the host, the challenge and
//               the hash of that box;
//   publicKey   at set-up only: the sign-in key's public half, which the
//               node keeps as it keeps a passkey's.
//
// The node checks the proof with the public half it keeps BEFORE its vault
// is asked anything: a key that is not the admin's signs nobody in and
// reaches no vault, and is refused in the node's words (`KEY_WRONG`).
//
// THE HOST A PROOF NAMES IS THIS PAGE'S OWN, as the browser has it
// (`location.hostname`: the name without a port, which is what the node
// checks a proof against: the host a request came to, without its port).
// It is given to `keyRoute` and is NEVER taken from an answer. The node's
// `begin` names its admin host too (`rpId`); that name is only compared:
// an answer that names another host is not this page's node's, and it is
// refused before a box or a proof is made (`KEY_OTHER_NODE`). Otherwise
// whatever answered this page with another node's challenge would be
// handed a proof and a box that node takes. (A passkey has this from the
// browser, which gives an assertion only for the page's own host.)
//
// THE 32 BYTES NEVER LEAVE THE PAGE, and neither does the sign-in key.
// Each method wipes the key it was handed when it is done, whatever
// happened; the copy that makes the box is wiped by `boxFor`, the sign-in
// key's private number by `keyProof`. Nothing here keeps anything: this
// file has no variable at module level, and nothing of a key is in what a
// method returns or throws.
import { type Curve, keyProof } from "./admin-key-proof.ts";
import {
    AdminLoginError,
    type Fetch,
    KEY_NOT_SEALED,
    KEY_OTHER_NODE,
    type KeyRoute,
    type VaultOutcome,
    boxFor,
    keyOutcome,
    keyWords,
    postTo,
    toBase64Url,
    vaultOutcome,
} from "./admin-login.ts";

const ENROLL_BEGIN = "/admin-login/key/enroll/begin";
const ENROLL_FINISH = "/admin-login/key/enroll/finish";
const SIGN_IN_BEGIN = "/admin-login/key/begin";
const SIGN_IN_FINISH = "/admin-login/key/finish";
const NO_CHALLENGE = "The node gave no challenge for a secret key.";
const NOT_READ = "The secret key was not read: nothing was sent.";
const NO_HOST = "This page does not know its own host: nothing was sent.";

/** The node's answer to a `begin`. */
interface Begun {
    challenge: string;
    /** The admin host, as the node names it (`rpId`). Compared with this page's own, and used for nothing else. */
    named: string;
    /** The vault's challenge; none from a node whose vault gives none. */
    vault?: { publicKey: string; nonce: string };
}

const record = (v: unknown): Record<string, unknown> | undefined =>
    typeof v === "object" && v !== null ? (v as Record<string, unknown>) : undefined;

const begunOf = (body: unknown): Begun => {
    const b = record(body);
    const vault = record(b?.vault);
    if (!b || typeof b.challenge !== "string" || !b.challenge || typeof b.rpId !== "string" || !b.rpId)
        throw new Error(NO_CHALLENGE);
    return {
        challenge: b.challenge,
        named: b.rpId,
        ...(vault && typeof vault.publicKey === "string" && typeof vault.nonce === "string"
            ? { vault: { publicKey: vault.publicKey, nonce: vault.nonce } }
            : {}),
    };
};

/** A refusal of the node's, said of a key (its vault's sentences name a passkey). */
const ofKey = (e: unknown): unknown =>
    e instanceof AdminLoginError ? new AdminLoginError(e.status, keyWords(e.message)) : e;

/**
 * `KeyRoute` on this page's own host. `ask`: the browser's `fetch` unless
 * a test gives another. `curve`: the two operations on P-256 that the
 * proof needs (the page's: src/lib/admin-key-curve.ts). `host`: this
 * page's own host name (`window.location.hostname`), which every proof
 * names.
 */
export const keyRoute = (ask: Fetch | undefined, curve: Curve, host: string): KeyRoute => {
    const post = postTo(ask);
    const begin = async (path: string, body: object): Promise<Begun> => {
        if (typeof host !== "string" || !host) throw new Error(NO_HOST);
        const begun = begunOf(await (await post(path, body)).json().catch(() => undefined));
        // Before a box or a proof is made: the node that answered is this page's, or nothing goes on.
        if (begun.named !== host) throw new AdminLoginError(0, KEY_OTHER_NODE);
        return begun;
    };
    const finish = async (
        path: string,
        purpose: "enroll" | "sign-in",
        begun: Begun,
        key: Uint8Array,
    ): Promise<VaultOutcome | undefined> => {
        // The box first: its hash is in what the proof signs. (`boxFor` wipes what it is handed: a copy.)
        const { box, failed } = await boxFor(key.slice(), begun.vault);
        if (failed) throw new AdminLoginError(0, KEY_NOT_SEALED);
        const proof = await keyProof(key, { purpose, host, challenge: begun.challenge, box }, curve);
        const reply = await post(path, {
            challenge: begun.challenge,
            ...(purpose === "enroll" ? { publicKey: toBase64Url(proof.publicKey) } : {}),
            signature: toBase64Url(proof.signature),
            ...(box ? { box: toBase64Url(box) } : {}),
        });
        return keyOutcome(vaultOutcome(await reply.json().catch(() => undefined)));
    };
    /** One use of a key: it is wiped when the use is over, and a refusal is said of a key. */
    const withBytes = async <T>(key: Uint8Array, use: () => Promise<T>): Promise<T> => {
        try {
            if (!(key instanceof Uint8Array) || key.length !== 32) throw new Error(NOT_READ);
            return await use();
        } catch (e) {
            throw ofKey(e);
        } finally {
            if (key instanceof Uint8Array) key.fill(0);
        }
    };
    return {
        keyPassword: async (password) => {
            // The node gives a challenge for a right password and spends nothing; the challenge is left to run out.
            await begin(ENROLL_BEGIN, { password });
        },
        enrollKey: (password, key) =>
            withBytes(key, async () => finish(ENROLL_FINISH, "enroll", await begin(ENROLL_BEGIN, { password }), key)),
        signInKey: (key) =>
            withBytes(key, async () => finish(SIGN_IN_FINISH, "sign-in", await begin(SIGN_IN_BEGIN, {}), key)),
    };
};
