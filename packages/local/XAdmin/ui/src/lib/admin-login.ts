// THE NODE ADMIN'S SIGN-IN BY PASSKEY (gofractally/psibase#2395): what this
// page asks the node and what it sends back.
//
// The routes are x-admin's own, on this page's host, JSON in and out, every
// binary field base64url without padding:
//
//   GET  /admin-login/state         {enrolled, armed, signedIn, authorized, rpId, rootHost}
//   POST /admin-login/enroll/begin  {password}  -> the options for `navigator.credentials.create`
//   POST /admin-login/enroll/finish {challenge, credentialId, clientDataJSON, authenticatorData, publicKey, algorithm}
//   POST /admin-login/begin         {}          -> the options for `navigator.credentials.get`
//   POST /admin-login/finish        {challenge, credentialId, clientDataJSON, authenticatorData, signature}
//   POST /admin-login/out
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
    /** A valid passkey session came with the request (the cookie), and only that. */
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
}

export const parseEnrollBegin = (body: unknown): EnrollBegin => {
    const b = record(body);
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
    // extension), though nothing asks for one yet: the node's keys are to be
    // derived from it at sign-in (gofractally/psibase#2395, "nothing at
    // rest"), and a passkey made without this could not do that later.
    extensions: { prf: {} } as AuthenticationExtensionsClientInputs,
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

/** The body of `enroll/finish`, with the challenge the node gave. */
export const enrollFinishBody = (challenge: string, made: CreatedPasskey) => {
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
    };
};

// ----------------------------------------------------------------- signing in

/** The node's answer to `begin`. */
export interface SignInBegin {
    challenge: string;
    rpId: string;
    credentialIds: string[];
    timeout?: number;
}

export const parseSignInBegin = (body: unknown): SignInBegin => {
    const b = record(body);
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
    };
};

/** What `navigator.credentials.get` is given: the enrolled passkey and no other, the person verified. */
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
});

/** The part of a passkey's answer the node is told. */
export interface UsedPasskey {
    rawId: ArrayBuffer;
    response: {
        clientDataJSON: ArrayBuffer;
        authenticatorData: ArrayBuffer;
        signature: ArrayBuffer;
    };
}

/** The body of `finish`: the signature as the browser gives it (DER). */
export const signInFinishBody = (challenge: string, used: UsedPasskey) => ({
    challenge,
    credentialId: toBase64Url(used.rawId),
    clientDataJSON: toBase64Url(used.response.clientDataJSON),
    authenticatorData: toBase64Url(used.response.authenticatorData),
    signature: toBase64Url(used.response.signature),
});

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

type Fetch = (address: string, init?: RequestInit) => Promise<Response>;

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
 * The node's routes, asked of this page's own host with its cookies and no
 * other's (`fetch` is the browser's unless a test gives another).
 */
export const adminLogin = (
    ask: Fetch = (address, init) => fetch(address, init),
) => {
    const post = async (path: string, body: object): Promise<Response> => {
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
        /** The one-time password for a passkey: the node keeps the new passkey's public key, and signs the visitor in. */
        enroll: async (password: string, passkeys: Passkeys): Promise<void> => {
            const begin = parseEnrollBegin(
                await (
                    await post("/admin-login/enroll/begin", { password })
                ).json(),
            );
            const made = (await passkeys.create({
                publicKey: creationOptions(begin),
            })) as CreatedPasskey | null;
            if (!made) throw new Error("The browser made no passkey.");
            await post(
                "/admin-login/enroll/finish",
                enrollFinishBody(begin.challenge, made),
            );
        },
        /** Signs in with the enrolled passkey. */
        signIn: async (passkeys: Passkeys): Promise<void> => {
            const begin = parseSignInBegin(
                await (await post("/admin-login/begin", {})).json(),
            );
            const used = (await passkeys.get({
                publicKey: requestOptions(begin),
            })) as UsedPasskey | null;
            if (!used) throw new Error("The browser gave no passkey.");
            await post(
                "/admin-login/finish",
                signInFinishBody(begin.challenge, used),
            );
        },
        /** Ends the passkey session. */
        signOut: async (): Promise<void> => {
            await post("/admin-login/out", {});
        },
    };
};
