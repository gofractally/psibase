// THE NODE ADMIN'S SIGN-IN (gofractally/psibase#2395): what this
// page asks the node and what it sends back.
//
// The routes are x-admin's own, on this page's host, JSON in and out, every
// binary field base64url without padding:
//
//   GET  /admin-login/state         {enrolled, armed, devPassword?, keyAdmin?, signedIn, authorized, rpId, rootHost}
//   POST /admin-login/dev-password  {password}  -> {signedIn} and a session cookie
//   POST /admin-login/enroll/begin  {password}  -> the options for `navigator.credentials.create`
//   POST /admin-login/enroll/finish {challenge, credentialId, clientDataJSON, authenticatorData, publicKey, algorithm}
//   POST /admin-login/begin         {}          -> the options for `navigator.credentials.get`, and `vault`
//   POST /admin-login/finish        {challenge, credentialId, clientDataJSON, authenticatorData, signature, box?}
//                                               -> {signedIn, vault}
//   POST /admin-login/out
//   POST /admin-login/key/enroll/begin   {password} -> {challenge, rpId, vault}
//   POST /admin-login/key/enroll/finish  {challenge, publicKey, signature, box?} -> {signedIn, vault}
//   POST /admin-login/key/begin          {}         -> {challenge, rpId, vault}
//   POST /admin-login/key/finish         {challenge, signature, box?} -> {signedIn, vault}
//
// THE NODE'S VAULT (rust/node/psinode/VAULT.md, section 2). A sign-in is
// also what unlocks the node's keys. The passkey is asked for a secret of
// its own at every sign-in (the PRF extension, input `PRF_INPUT`); the
// page makes the unlock secret from it and sends that in a box only the
// node's challenge key opens (`vault` in the answer to `begin`), with the
// assertion. Neither the passkey's answer nor the unlock secret is kept,
// logged or put in an error: both are wiped when the box is made. What the
// vault said comes back with the session (`vault` in the answer to
// `finish`): the admin is signed in whatever it said.
//
// AN ADMIN WITHOUT A PASSKEY (gofractally/psibase#3019). The node's admin
// may be a secret key in the passkey's place: 32 bytes that stand exactly
// where the passkey's PRF answer stands (src/lib/admin-key.ts reads and
// writes them). Everything after that point is the passkey's own code
// (`boxFor`): the vault is shown the same unlock secret in the same box
// and cannot tell the two apart. The state says which the node has
// (`keyAdmin`, and nothing made from the key). What the page asks of the
// node for a key is `KeyRoute`, and src/lib/admin-key-route.ts makes its
// requests: where a passkey answers the node's challenge with an
// assertion, a key answers it with a signature by a key of its own, made
// from the 32 bytes under another label than the unlock secret's
// (src/lib/admin-key-proof.ts). The node checks that signature, with the
// public half it keeps, before its vault is asked anything.
//
// A node that does not have the routes answers 404 for the first of them,
// and the admin pages are then shown as they were before there was a
// sign-in. Nothing here decides who is an admin: the node does, for every
// request; this only chooses what to show.
//
// No import but the browser's own: the functions that make and read the
// messages are tested by themselves (test/admin-login.test.mjs).

/** What the node says of this visitor and of its passkey. */
export interface AdminLoginState {
    /** A passkey is enrolled for the direct admin. */
    enrolled: boolean;
    /** Enrolment is open: a one-time password is set, unspent, and no passkey is enrolled. */
    armed: boolean;
    /** This test node accepts a development password instead of enrolment. */
    devPassword?: boolean;
    /** The node's admin is a secret key, not a passkey: the sign-in asks for the key. */
    keyAdmin: boolean;
    /** A valid admin session came with the request (the cookie). */
    signedIn: boolean;
    /** The request is an admin's by any means: the cookie, loopback, an appointed account, Basic. */
    authorized: boolean;
    /** The passkey's relying party: this host. */
    rpId: string;
    /** The network's root host, for the heading (a node without a chain has no name). */
    rootHost: string;
}

/** What is shown for a state. */
export type AdminLoginScreen =
    /** The admin pages, as before there was a sign-in (an older node). */
    | "open"
    /** The admin pages. */
    | "admin"
    | "dev-password"
    /** The one-time password, and a passkey is enrolled. */
    | "enroll"
    /** The node has no admin passkey and none can be enrolled: how one is. */
    | "not-armed"
    /** "Sign in with your passkey". */
    | "sign-in";

/** A request the node refused, with the node's own words. */
export class AdminLoginError extends Error {
    status: number;
    constructor(status: number, message: string) {
        super(message);
        this.name = "AdminLoginError";
        this.status = status;
    }
}

// ----------------------------------------------------------------- base64url

const ALPHABET =
    "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/** Bytes as base64url, without padding. */
export const toBase64Url = (bytes: ArrayBuffer | ArrayBufferView): string => {
    const b =
        bytes instanceof ArrayBuffer
            ? new Uint8Array(bytes)
            : new Uint8Array(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    let out = "";
    for (let i = 0; i < b.length; i += 3) {
        const n = (b[i] << 16) | ((b[i + 1] ?? 0) << 8) | (b[i + 2] ?? 0);
        out += ALPHABET[n >> 18] + ALPHABET[(n >> 12) & 63];
        if (i + 1 < b.length) out += ALPHABET[(n >> 6) & 63];
        if (i + 2 < b.length) out += ALPHABET[n & 63];
    }
    return out;
};

/** The bytes of base64url without padding. Anything else is refused: the node sends nothing else. */
export const fromBase64Url = (text: string): Uint8Array<ArrayBuffer> => {
    if (
        typeof text !== "string" ||
        !/^[A-Za-z0-9_-]*$/.test(text) ||
        text.length % 4 === 1
    )
        throw new Error("The node sent a value that is not base64url.");
    const out = new Uint8Array(Math.floor((text.length * 3) / 4));
    let o = 0;
    for (let i = 0; i < text.length; i += 4) {
        const c = [0, 1, 2, 3].map((k) =>
            i + k < text.length ? ALPHABET.indexOf(text[i + k]) : 0,
        );
        const n = (c[0] << 18) | (c[1] << 12) | (c[2] << 6) | c[3];
        if (o < out.length) out[o++] = n >> 16;
        if (o < out.length) out[o++] = (n >> 8) & 255;
        if (o < out.length) out[o++] = n & 255;
    }
    return out;
};

import { failedAnswer } from "../../../../../user/CommonApi/common/packages/common-lib/src/refusal.ts";
import {
    PRF_INPUT,
    type VaultChallenge,
    sealToChallenge,
    unlockSecret,
} from "./vault-box.ts";

// ------------------------------------------------------------------ the state

const record = (v: unknown): Record<string, unknown> | undefined =>
    typeof v === "object" && v !== null && !Array.isArray(v)
        ? (v as Record<string, unknown>)
        : undefined;

/**
 * The node's answer to `GET /admin-login/state`, or nothing if it is not
 * one. `authorized` was added to the answer after `signedIn`: where it is
 * missing, a passkey session is the one way in that is known of.
 */
export const parseState = (body: unknown): AdminLoginState | undefined => {
    const b = record(body);
    if (
        !b ||
        typeof b.enrolled !== "boolean" ||
        typeof b.armed !== "boolean" ||
        typeof b.signedIn !== "boolean"
    )
        return undefined;
    return {
        enrolled: b.enrolled,
        armed: b.armed,
        devPassword: b.devPassword === true,
        // (Said by a node whose admin is a key; a node that does not say it has a passkey, or none.)
        keyAdmin: b.keyAdmin === true,
        signedIn: b.signedIn,
        authorized:
            typeof b.authorized === "boolean"
                ? b.authorized || b.signedIn
                : b.signedIn,
        rpId: typeof b.rpId === "string" ? b.rpId : "",
        rootHost: typeof b.rootHost === "string" ? b.rootHost : "",
    };
};

/** What is shown: `undefined` is a node without the routes. */
export const screenFor = (
    state: AdminLoginState | undefined,
): AdminLoginScreen => {
    if (!state) return "open";
    if (state.signedIn) return "admin";
    // A node that has, or is about to have, an admin passkey shows nothing
    // but the way in by it, whatever else the node would take this visitor
    // for (`authorized`: a connection from the node's own machine is one).
    if (state.enrolled) return "sign-in";
    if (state.devPassword) return "dev-password";
    if (state.armed) return "enroll";
    // No passkey and none can be enrolled: a node run without one (a
    // development node), whose admin is whoever the node says is.
    return state.authorized ? "admin" : "not-armed";
};

// ------------------------------------------------------------------ enrolling

/** The node's answer to `enroll/begin`. */
export interface EnrollBegin {
    challenge: string;
    rpId: string;
    rpName: string;
    user: { id: string; name: string };
    pubKeyCredParams: { type: "public-key"; alg: number }[];
    timeout?: number;
    /** The vault's challenge, as a sign-in's has it: for a passkey that gives its secret when it is made. */
    vault?: { publicKey: string; nonce: string };
}

export const parseEnrollBegin = (body: unknown): EnrollBegin => {
    const b = record(body);
    const vault = record(b?.vault);
    const user = record(b?.user);
    const params = Array.isArray(b?.pubKeyCredParams)
        ? b.pubKeyCredParams.map(record)
        : undefined;
    if (
        !b ||
        typeof b.challenge !== "string" ||
        !b.challenge ||
        typeof b.rpId !== "string" ||
        !user ||
        typeof user.id !== "string" ||
        typeof user.name !== "string" ||
        !params ||
        !params.length ||
        !params.every(
            (p) => p && p.type === "public-key" && typeof p.alg === "number",
        )
    )
        throw new Error("The node's answer is not one this page understands.");
    return {
        challenge: b.challenge,
        rpId: b.rpId,
        rpName: typeof b.rpName === "string" ? b.rpName : b.rpId,
        user: { id: user.id, name: user.name },
        pubKeyCredParams: params.map((p) => ({
            type: "public-key" as const,
            alg: p!.alg as number,
        })),
        ...(typeof b.timeout === "number" ? { timeout: b.timeout } : {}),
        ...(vault &&
        typeof vault.publicKey === "string" &&
        typeof vault.nonce === "string"
            ? { vault: { publicKey: vault.publicKey, nonce: vault.nonce } }
            : {}),
    };
};

/**
 * What `navigator.credentials.create` is given: no attestation (trust at
 * enrolment is the one-time password), a passkey the device may keep, and
 * the person verified.
 */
export const creationOptions = (
    begin: EnrollBegin,
): PublicKeyCredentialCreationOptions => ({
    challenge: fromBase64Url(begin.challenge),
    rp: { id: begin.rpId, name: begin.rpName },
    user: {
        id: fromBase64Url(begin.user.id),
        name: begin.user.name,
        displayName: begin.user.name,
    },
    pubKeyCredParams: begin.pubKeyCredParams,
    attestation: "none",
    authenticatorSelection: {
        residentKey: "preferred",
        userVerification: "required",
    },
    ...(begin.timeout !== undefined ? { timeout: begin.timeout } : {}),
    // The passkey is made able to give a secret of its own (the PRF
    // extension), and is asked for it here already: one that answers at
    // its making unlocks the node's vault with the enrolment, in one
    // touch. Some authenticators answer only at a sign-in and say nothing
    // here: the enrolment is then followed by one (`enroll`).
    extensions: {
        prf: { eval: { first: PRF_INPUT } },
    } as AuthenticationExtensionsClientInputs,
});

/** The part of a new passkey the node is told: read by the browser's own accessors. */
export interface CreatedPasskey {
    rawId: ArrayBuffer;
    response: {
        clientDataJSON: ArrayBuffer;
        getAuthenticatorData?: () => ArrayBuffer;
        getPublicKey?: () => ArrayBuffer | null;
        getPublicKeyAlgorithm?: () => number;
    };
    getClientExtensionResults?: () => {
        prf?: { results?: { first?: ArrayBuffer | ArrayBufferView } };
    };
}

export const CANNOT_ENROLL =
    "This browser cannot enrol a passkey for the node's admin: it does not give a new passkey's public key to the page. Use a current version of Chrome, Edge, Safari or Firefox.";

/** Whether this browser can enrol: passkeys, and the three accessors the node's enrolment goes by. */
export const canEnroll = (
    scope: {
        PublicKeyCredential?: unknown;
        AuthenticatorAttestationResponse?: { prototype?: object };
    } = globalThis as never,
): boolean => {
    const proto = scope.AuthenticatorAttestationResponse?.prototype;
    return (
        typeof scope.PublicKeyCredential === "function" &&
        !!proto &&
        ["getAuthenticatorData", "getPublicKey", "getPublicKeyAlgorithm"].every(
            (name) => name in proto,
        )
    );
};

/** The body of `enroll/finish`, with the challenge the node gave, and the box if the passkey gave its secret at its making. */
export const enrollFinishBody = (
    challenge: string,
    made: CreatedPasskey,
    box?: Uint8Array,
) => {
    const r = made.response;
    if (
        typeof r.getAuthenticatorData !== "function" ||
        typeof r.getPublicKey !== "function" ||
        typeof r.getPublicKeyAlgorithm !== "function"
    )
        throw new Error(CANNOT_ENROLL);
    const publicKey = r.getPublicKey();
    if (!publicKey)
        throw new Error(
            "The browser gave no public key for the new passkey: its kind is not one this browser reads.",
        );
    return {
        challenge,
        credentialId: toBase64Url(made.rawId),
        clientDataJSON: toBase64Url(r.clientDataJSON),
        authenticatorData: toBase64Url(r.getAuthenticatorData()),
        publicKey: toBase64Url(publicKey),
        algorithm: r.getPublicKeyAlgorithm(),
        ...(box ? { box: toBase64Url(box) } : {}),
    };
};

// ----------------------------------------------------------------- signing in

/** The node's answer to `begin`. */
export interface SignInBegin {
    challenge: string;
    rpId: string;
    credentialIds: string[];
    timeout?: number;
    /** The vault's challenge, base64url: the node's key (65 bytes) and a nonce (32). Absent: the vault gave none. */
    vault?: { publicKey: string; nonce: string };
}

export const parseSignInBegin = (body: unknown): SignInBegin => {
    const b = record(body);
    const vault = record(b?.vault);
    if (
        !b ||
        typeof b.challenge !== "string" ||
        !b.challenge ||
        typeof b.rpId !== "string" ||
        !Array.isArray(b.credentialIds) ||
        !b.credentialIds.every((id) => typeof id === "string")
    )
        throw new Error("The node's answer is not one this page understands.");
    return {
        challenge: b.challenge,
        rpId: b.rpId,
        credentialIds: b.credentialIds as string[],
        ...(typeof b.timeout === "number" ? { timeout: b.timeout } : {}),
        ...(vault &&
        typeof vault.publicKey === "string" &&
        typeof vault.nonce === "string"
            ? { vault: { publicKey: vault.publicKey, nonce: vault.nonce } }
            : {}),
    };
};

/**
 * What `navigator.credentials.get` is given: the enrolled passkey and no
 * other, the person verified, and the passkey's secret for the node's vault
 * asked for (the PRF extension, evaluated on `PRF_INPUT`).
 */
export const requestOptions = (
    begin: SignInBegin,
): PublicKeyCredentialRequestOptions => ({
    challenge: fromBase64Url(begin.challenge),
    rpId: begin.rpId,
    allowCredentials: begin.credentialIds.map((id) => ({
        type: "public-key" as const,
        id: fromBase64Url(id),
    })),
    userVerification: "required",
    ...(begin.timeout !== undefined ? { timeout: begin.timeout } : {}),
    extensions: {
        prf: { eval: { first: PRF_INPUT } },
    } as AuthenticationExtensionsClientInputs,
});

/** The part of a passkey's answer the node is told, and its secret for the vault. */
export interface UsedPasskey {
    rawId: ArrayBuffer;
    response: {
        clientDataJSON: ArrayBuffer;
        authenticatorData: ArrayBuffer;
        signature: ArrayBuffer;
    };
    getClientExtensionResults?: () => {
        prf?: { results?: { first?: ArrayBuffer | ArrayBufferView } };
    };
}

/**
 * The passkey's secret for the vault at THIS sign-in: a copy of the 32
 * bytes, or nothing if the authenticator gave none. (What a passkey said of
 * PRF when it was made is not asked: only an answer here unlocks anything.)
 */
export const prfOf = (
    used: Pick<UsedPasskey, "getClientExtensionResults">,
): Uint8Array | undefined => {
    const first =
        typeof used.getClientExtensionResults === "function"
            ? used.getClientExtensionResults()?.prf?.results?.first
            : undefined;
    if (!first) return undefined;
    const bytes =
        first instanceof ArrayBuffer
            ? new Uint8Array(first)
            : ArrayBuffer.isView(first)
              ? new Uint8Array(first.buffer, first.byteOffset, first.byteLength)
              : undefined;
    return bytes && bytes.length === 32 ? new Uint8Array(bytes) : undefined;
};

/** The body of `finish`: the signature as the browser gives it (DER), and the box if there is one. */
export const signInFinishBody = (
    challenge: string,
    used: UsedPasskey,
    box?: Uint8Array,
) => ({
    challenge,
    credentialId: toBase64Url(used.rawId),
    clientDataJSON: toBase64Url(used.response.clientDataJSON),
    authenticatorData: toBase64Url(used.response.authenticatorData),
    signature: toBase64Url(used.response.signature),
    ...(box ? { box: toBase64Url(box) } : {}),
});

// ------------------------------------------------------------- the node's vault

/** What a sign-in did to the node's vault. */
export interface VaultOutcome {
    /**
     * `made`: the node had no vault, and has one now that this passkey
     * unlocks. `unlocked`. `waiting`: the vault has recorded this passkey,
     * and it unlocks nothing until an admin whose passkey does approves
     * it. `no-prf`: the passkey gave no secret. `refused`: the vault's own
     * sentence is `words`. `not-asked`: the passkey was not asked (the
     * prompt after an enrolment was closed).
     */
    answer: "made" | "unlocked" | "waiting" | "no-prf" | "refused" | "not-asked";
    /** What to tell the admin; nothing when the vault is unlocked. */
    words?: string;
}

export const NO_PRF =
    "This passkey cannot unlock the node's keys. Use another passkey.";
export const WAITING =
    "This passkey is waiting for another admin to approve it before it can unlock this node.";
export const NOT_SEALED =
    "This page could not seal the passkey's secret for the node, so the node was not unlocked. Sign in again.";
export const TOUCH_AGAIN =
    "Touch once more: this passkey gives the node's unlock secret only on sign-in.";
export const NOT_ASKED =
    "The passkey is enrolled. The node stays locked until you sign in with it.";
export const LOCKED =
    "This node is locked. Sign in with the passkey to unlock it.";
export const LOCKED_KEY =
    "This node is locked. Sign in with the secret key to unlock it.";
export const KEY_WRONG = "This is not the secret key of this node's admin.";
export const KEY_REMOVED = "This secret key was removed from this node's admins.";
export const KEY_WAITING =
    "This secret key is waiting for another admin to approve it before it can unlock this node.";
export const KEY_NOT_SEALED =
    "This page could not seal the secret key for the node, so nothing was changed. Try again.";

/**
 * A sentence of the node's about what it was shown, said of a secret key.
 * The vault cannot tell a key from a passkey (that is the design), so its
 * own refusals name a passkey; the page knows which it sent. Any other
 * sentence is the node's own, as it said it.
 */
export const keyWords = (said: string): string => {
    const sentence = said.replace(/\.$/, "").toLowerCase();
    // (The node's own refusal of a proof that is not the admin's key's, which it says before its vault is asked.)
    if (sentence === "this is not the secret key of this node's admin") return KEY_WRONG;
    if (sentence === "this passkey cannot unlock the node's vault") return KEY_WRONG;
    if (sentence === "this passkey was removed from the node's vault") return KEY_REMOVED;
    if (said === WAITING) return KEY_WAITING;
    return said;
};

/** What a sign-in by key did to the node's vault: `vaultOutcome`, in the key's words. */
export const keyOutcome = (
    outcome: VaultOutcome | undefined,
): VaultOutcome | undefined => {
    if (!outcome) return undefined;
    // The node saw no box. Of a passkey that is one that gives no secret; a
    // key IS the secret, so the page did not seal it.
    if (outcome.answer === "no-prf") return { answer: "refused", words: KEY_NOT_SEALED };
    if (outcome.answer === "waiting") return { answer: "waiting", words: KEY_WAITING };
    return outcome.words === undefined
        ? outcome
        : { answer: outcome.answer, words: keyWords(outcome.words) };
};

/**
 * What the node's answer to `finish` says of the vault; nothing from a node
 * that says nothing of it (one without a vault). A word that is none of the
 * vault's is its refusal, in its own words.
 */
export const vaultOutcome = (body: unknown): VaultOutcome | undefined => {
    const said = record(body)?.vault;
    if (typeof said !== "string" || !said) return undefined;
    if (said === "made" || said === "unlocked") return { answer: said };
    if (said === "waiting") return { answer: said, words: WAITING };
    if (said === "no-prf") return { answer: said, words: NO_PRF };
    const sentence = said[0].toUpperCase() + said.slice(1);
    return {
        answer: "refused",
        words: /[.!?]$/.test(sentence) ? sentence : `${sentence}.`,
    };
};

/** What the banner of the admin pages needs of `GET /vault`. */
export interface VaultView {
    /** `none`, `locked` or `unlocked`. */
    state: string;
    /** The vault was unlocked from the node's development secret (an environment variable), not by a passkey. */
    development: boolean;
}

/**
 * What is known of the node's vault when the screen is chosen: its view;
 * `absent` from a node that has no such route (404: a node without a
 * vault); nothing while it has not been read, or could not be.
 */
export type VaultKnown = VaultView | "absent" | undefined;

/** Whether the admin pages may be shown for this vault: it is unlocked (the development secret counts), or the node has none. */
export const vaultIsOpen = (vault: VaultKnown): boolean =>
    vault === "absent" ||
    (!!vault && (vault.state === "unlocked" || vault.development));

/**
 * WHAT IS SHOWN. Until the node's vault is unlocked there is no screen but
 * the sign-in's: no shell, no navigation, no page behind a banner. The
 * admin pages are shown only to a visitor the sign-in's own rule lets in
 * (`screenFor`) AND while the vault is open (`vaultIsOpen`); a vault that
 * is `none`, `locked`, or not known yet is the sign-in screen (or, on a
 * node with no passkey, the screen that enrols one or says how). A session
 * that signed in and unlocked nothing (a waiting passkey, one without a
 * secret, a refusal) is on the sign-in screen with the one sentence.
 */
export const gateScreen = (
    state: AdminLoginState | undefined,
    vault: VaultKnown,
): AdminLoginScreen => {
    const screen = screenFor(state);
    if (screen !== "admin" || vaultIsOpen(vault)) return screen;
    if (state?.enrolled) return "sign-in";
    if (state?.devPassword) return "dev-password";
    return state?.armed ? "enroll" : "not-armed";
};

/** The node's answer to `GET /vault`, or nothing if it is not one. `development` absent: false. */
export const parseVaultView = (body: unknown): VaultView | undefined => {
    const b = record(body);
    if (!b || typeof b.state !== "string") return undefined;
    return { state: b.state, development: b.development === true };
};

export const DEVELOPMENT_VAULT = "Development vault secret in use.";

/**
 * What the banner of the admin pages says of the vault, if anything: that
 * the node's development secret unlocked it. (A vault that is not unlocked
 * has no banner: the admin pages are not shown then.)
 */
export const vaultBanner = (
    view: VaultKnown,
): { title: string; words: string } | undefined =>
    view && view !== "absent" && view.development
        ? { title: "Development vault", words: DEVELOPMENT_VAULT }
        : undefined;

/**
 * The one sentence of the sign-in screen about the vault, for a visitor
 * who is signed in and is not shown the admin pages: what the sign-in was
 * told when it unlocked nothing, or that the node is locked.
 */
export const lockedWords = (
    state: AdminLoginState | undefined,
    outcome: VaultOutcome | undefined,
): string | undefined => {
    if (!state?.signedIn) return undefined;
    return outcome && vaultIsLocked(outcome) && outcome.words
        ? outcome.words
        : state.keyAdmin
          ? LOCKED_KEY
          : LOCKED;
};

/** Whether the outcome is one the admin has to be told of: the node's keys are not unlocked. */
export const vaultIsLocked = (outcome: VaultOutcome | undefined): boolean =>
    !!outcome && outcome.answer !== "made" && outcome.answer !== "unlocked";

/**
 * The box for a sign-in: the unlock secret of the passkey's answer, sealed
 * to the node's challenge. Nothing if the passkey gave no secret or the
 * node no challenge; `failed` if the box could not be made. The passkey's
 * answer and the unlock secret are wiped here, whatever happens, and
 * nothing of them is in what is thrown or returned.
 */
export const boxFor = async (
    prf: Uint8Array | undefined,
    challenge: { publicKey: string; nonce: string } | undefined,
): Promise<{ box?: Uint8Array; failed?: true }> => {
    let secret: Uint8Array | undefined;
    try {
        if (!prf || !challenge) return {};
        const to: VaultChallenge = {
            publicKey: fromBase64Url(challenge.publicKey),
            nonce: fromBase64Url(challenge.nonce),
        };
        secret = await unlockSecret(prf);
        return { box: await sealToChallenge(secret, to) };
    } catch {
        return { failed: true };
    } finally {
        prf?.fill(0);
        secret?.fill(0);
    }
};

// ------------------------------------------------------------------ the node

/** The passkey prompt was closed, or timed out: nothing happened, and it can be asked again. */
export const wasCancelled = (e: unknown): boolean =>
    record(e)?.name === "NotAllowedError" || record(e)?.name === "AbortError";

/** The browser's passkeys: `navigator.credentials`, or a stand-in for it. */
export interface Passkeys {
    create(options: {
        publicKey: PublicKeyCredentialCreationOptions;
    }): Promise<unknown>;
    get(options: {
        publicKey: PublicKeyCredentialRequestOptions;
    }): Promise<unknown>;
}

export type Fetch = (address: string, init?: RequestInit) => Promise<Response>;

/**
 * THE KEY'S WAY IN: what the page asks of the node for an admin who has a
 * secret key and no passkey. `key` is always the key's 32 bytes
 * (`readKey`), never its text; each method wipes them when it is done, and
 * nothing of them is in what it returns or throws. Each throws
 * `AdminLoginError` with the node's own words when the node refuses.
 */
export interface KeyRoute {
    /**
     * Whether `password` is the node's one-time password, unspent, on a
     * node that has no admin yet. Resolves if it is and spends nothing; a
     * wrong one is the node's refusal (and counts as a wrong try, as it
     * does for a passkey).
     */
    keyPassword(password: string): Promise<void>;
    /**
     * Sets the node's admin up as this key: the one-time password is
     * spent, the node's vault is made for the key, and the visitor is
     * signed in. What the vault said, as a sign-in's (`made` on a node
     * that had no vault); nothing from a node without a vault.
     */
    enrollKey(password: string, key: Uint8Array): Promise<VaultOutcome | undefined>;
    /**
     * Signs in with the admin's key, which unlocks the node's vault. What
     * the vault said, in the key's words (`keyOutcome`). A key that is not
     * the admin's signs nobody in: the node refuses it before its vault is
     * asked, and that is thrown, with `KEY_WRONG`.
     */
    signInKey(key: Uint8Array): Promise<VaultOutcome | undefined>;
}

/**
 * The node's own words for a request it refused: its own error
 * (`{"error"}`); for a run that failed (status 500) the refusal's words
 * (common-lib refusal.ts); words sent as text; or the status if it sent
 * none.
 */
const refusal = async (reply: Response): Promise<AdminLoginError> => {
    const text = await reply.text().catch(() => "");
    let said: unknown;
    try {
        said = record(JSON.parse(text))?.error;
    } catch {
        said = undefined;
    }
    const { words } = failedAnswer(reply.status, text);
    return new AdminLoginError(
        reply.status,
        typeof said === "string" && said
            ? said
            : words && words.length < 300 && !words.includes("<")
              ? words
              : `The node refused the request (${reply.status}).`,
    );
};

/**
 * A POST to one of the node's routes on this page's own host, with its
 * cookies and no other's: the node's answer, or its refusal thrown in its
 * own words (`AdminLoginError`). `fetch` is the browser's unless a test
 * gives another.
 */
export const postTo =
    (ask: Fetch = (address, init) => fetch(address, init)) =>
    async (path: string, body: object): Promise<Response> => {
        const reply = await ask(path, {
            method: "POST",
            credentials: "same-origin",
            cache: "no-store",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify(body),
        });
        if (!reply.ok) throw await refusal(reply);
        return reply;
    };

/**
 * The node's routes, asked of this page's own host with its cookies and no
 * other's (`fetch` is the browser's unless a test gives another). The
 * routes of an admin who is a secret key are `keyRoute`
 * (src/lib/admin-key-route.ts).
 */
export const adminLogin = (
    ask: Fetch = (address, init) => fetch(address, init),
) => {
    const post = postTo(ask);
    const signIn = async (
        passkeys: Passkeys,
    ): Promise<VaultOutcome | undefined> => {
        const begin = parseSignInBegin(
            await (await post("/admin-login/begin", {})).json(),
        );
        const used = (await passkeys.get({
            publicKey: requestOptions(begin),
        })) as UsedPasskey | null;
        if (!used) throw new Error("The browser gave no passkey.");
        const { box, failed } = await boxFor(prfOf(used), begin.vault);
        const reply = await post(
            "/admin-login/finish",
            signInFinishBody(begin.challenge, used, box),
        );
        const outcome = vaultOutcome(await reply.json().catch(() => undefined));
        // The node saw no box and says the passkey gave none: it did, and
        // the page could not seal it.
        if (failed && outcome && vaultIsLocked(outcome))
            return { answer: "refused", words: NOT_SEALED };
        return outcome;
    };
    return {
        /** The state; `undefined` from a node that does not have the routes (404, or an answer that is not the state). */
        state: async (): Promise<AdminLoginState | undefined> => {
            const reply = await ask("/admin-login/state", {
                credentials: "same-origin",
                cache: "no-store",
                headers: { Accept: "application/json" },
            });
            if (reply.status === 404) return undefined;
            if (!reply.ok) throw await refusal(reply);
            // (An older node may answer any address it does not know with the page itself.)
            return parseState(await reply.json().catch(() => undefined));
        },
        devPassword: async (password: string): Promise<void> => {
            await post("/admin-login/dev-password", { password });
        },
        /**
         * The one-time password for a passkey: the node keeps the new
         * passkey's public key, and signs the visitor in. ONE TOUCH where
         * the passkey gives its secret when it is made: the box goes with
         * the enrolment, and the vault's answer comes back with it. A
         * passkey that gives its secret only at a sign-in is used once
         * more, as its first sign-in; `secondTouch` is told before that
         * prompt, so that the screen can say why. The enrolment stands
         * whatever becomes of the vault.
         */
        enroll: async (
            password: string,
            passkeys: Passkeys,
            secondTouch: () => void = () => undefined,
        ): Promise<VaultOutcome | undefined> => {
            const begin = parseEnrollBegin(
                await (
                    await post("/admin-login/enroll/begin", { password })
                ).json(),
            );
            const made = (await passkeys.create({
                publicKey: creationOptions(begin),
            })) as CreatedPasskey | null;
            if (!made) throw new Error("The browser made no passkey.");
            const { box } = await boxFor(prfOf(made), begin.vault);
            const reply = await post(
                "/admin-login/enroll/finish",
                enrollFinishBody(begin.challenge, made, box),
            );
            // The vault answered with the enrolment: no second touch.
            const outcome = vaultOutcome(
                await reply.json().catch(() => undefined),
            );
            if (box && outcome) return outcome;
            secondTouch();
            try {
                return await signIn(passkeys);
            } catch (e) {
                // (Nothing of the passkey's secret is in what was thrown: `boxFor`.)
                return {
                    answer: "not-asked",
                    words: wasCancelled(e)
                        ? NOT_ASKED
                        : `${NOT_ASKED} (${e instanceof Error ? e.message : String(e)})`,
                };
            }
        },
        /** Signs in with the enrolled passkey; what the node's vault said of it, if the node has one. */
        signIn: (passkeys: Passkeys) => signIn(passkeys),
        /**
         * The node's vault, for the choice of the screen: `absent` from a
         * node without the route (404); nothing to a visitor the node
         * refuses, or when the answer is not one (the screen is then the
         * sign-in's: not known is not open).
         */
        vault: async (): Promise<VaultKnown> => {
            const reply = await ask("/vault", {
                credentials: "same-origin",
                cache: "no-store",
                headers: { Accept: "application/json" },
            });
            if (reply.status === 404) return "absent";
            if (!reply.ok) return undefined;
            return parseVaultView(await reply.json().catch(() => undefined));
        },
        /** Ends the passkey session. */
        signOut: async (): Promise<void> => {
            await post("/admin-login/out", {});
        },
    };
};
