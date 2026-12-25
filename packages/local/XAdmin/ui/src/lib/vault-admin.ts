// WHAT AN ADMIN CHANGES IN THE NODE'S VAULT FROM THE ADMIN PAGE
// (rust/node/psinode/VAULT.md, sections 6 and 7): a service's secret set
// or removed, a key's next epoch prepared or activated, the vault locked.
//
//   GET  /vault                  the vault's view: its keys (public halves)
//                                and the NAMES of its secrets, never a value
//   POST /vault/challenge        a fresh key and nonce of the node's, for one touch
//   POST /vault/set-secret       {label, value, touch: {nonce, box}}
//   POST /vault/remove-secret    {label, touch}
//   POST /vault/prepare          {label, touch}
//   POST /vault/activate         {label, touch}
//   POST /vault/lock             {}
//
// EVERY CHANGE IS ONE TOUCH OF THE PASSKEY, PROVEN TO THE NODE: the page
// asks the node for a challenge, asks the passkey for its secret once more
// (`navigator.credentials.get` with the PRF extension, the session's own
// credential and no other), and sends the unlock secret made from it in a
// box only that challenge's key opens. The vault itself opens the box and
// goes on only if the secret is an admin's: x-admin's word is not taken
// for a touch. The passkey's answer and the unlock secret are wiped as
// soon as the box is made (`boxFor`).
//
// AN ADMIN WHOSE WAY IN IS A SECRET KEY (gofractally/psibase#3019) is asked
// for the key where a passkey is touched, at EVERY change: the page keeps
// nothing of it between two. Its 32 bytes go where the passkey's answer
// goes, into the same call (`boxFor`), which makes the same unlock secret
// and the same box and wipes the bytes; the vault cannot tell which it was
// shown. What the vault refuses is then said of a key (`keyWords`).
//
// A secret's value goes to the node in that one request and is kept
// nowhere on the page: not in state, not in storage, not in an error.
//
// A TEST NODE'S VAULT (the node was started with --insecure-test-mode; the
// view says `development`) asks for no touch, whoever the admin is and
// however they signed in: there the change is sent without one, and
// nobody is asked for a passkey or a secret key.
import {
    AdminLoginError,
    KEY_NOT_SEALED,
    NO_PRF,
    type Passkeys,
    type UsedPasskey,
    boxFor,
    fromBase64Url,
    keyWords,
    prfOf,
    toBase64Url,
} from "./admin-login.ts";
import { PRF_INPUT } from "./vault-box.ts";

const record = (v: unknown): Record<string, unknown> | undefined =>
    typeof v === "object" && v !== null && !Array.isArray(v)
        ? (v as Record<string, unknown>)
        : undefined;

/** A key the vault holds: its name, and the public half that signs now. */
export interface VaultKey {
    label: string;
    curve: string;
    epoch: number;
    /** The next epoch's key is made and can be published; `activate` makes it the one that signs. */
    prepared: boolean;
    /** Taken in (an existing key), not derived by the vault. */
    imported: boolean;
    /** DER SubjectPublicKeyInfo, hex: for display. */
    publicKey: string;
}

/** The vault as the admin pages list it. */
export interface VaultContents {
    state: string;
    development: boolean;
    keys: VaultKey[];
    /** The names under which a secret is set. No value is ever sent to the page. */
    secrets: string[];
}

/** The node's answer to `GET /vault` in full, or nothing if it is not one. */
export const parseVaultContents = (body: unknown): VaultContents | undefined => {
    const b = record(body);
    if (!b || typeof b.state !== "string") return undefined;
    const keys = (Array.isArray(b.keys) ? b.keys : []).flatMap((k): VaultKey[] => {
        const key = record(k);
        if (!key || typeof key.label !== "string" || typeof key.public !== "string") return [];
        return [
            {
                label: key.label,
                curve: typeof key.curve === "string" ? key.curve : "",
                epoch: typeof key.epoch === "number" ? key.epoch : 0,
                prepared: key.prepared === true,
                imported: key.imported === true,
                publicKey: key.public,
            },
        ];
    });
    const secrets = (Array.isArray(b.secrets) ? b.secrets : []).filter(
        (s): s is string => typeof s === "string",
    );
    return { state: b.state, development: b.development === true, keys, secrets };
};

/** A name in the vault: `<owner>.<name>`, lower-case letters, digits, `-` and `.`, at most 64 characters (the vault's own rule, said before the request). */
export const validLabel = (label: string): boolean =>
    label.length <= 64 && /^[a-z0-9-]+\.[a-z0-9-]+(\.[a-z0-9-]+)*$/.test(label);

export interface TouchChallenge {
    publicKey: string;
    nonce: string;
    rpId: string;
    credentialId: string;
}

export const parseTouchChallenge = (body: unknown): TouchChallenge => {
    const b = record(body);
    if (
        !b ||
        typeof b.publicKey !== "string" ||
        typeof b.nonce !== "string" ||
        typeof b.rpId !== "string" ||
        typeof b.credentialId !== "string"
    )
        throw new Error("The node gave no challenge for a touch of the passkey.");
    return { publicKey: b.publicKey, nonce: b.nonce, rpId: b.rpId, credentialId: b.credentialId };
};

/**
 * What `navigator.credentials.get` is given for a touch: the session's own
 * passkey and no other, the person verified, and the passkey's secret
 * asked for. (The WebAuthn challenge is the vault's nonce: the node does
 * not check this assertion, it checks the secret in the box.)
 */
export const touchOptions = (c: TouchChallenge): PublicKeyCredentialRequestOptions => ({
    challenge: fromBase64Url(c.nonce),
    rpId: c.rpId,
    allowCredentials: [{ type: "public-key" as const, id: fromBase64Url(c.credentialId) }],
    userVerification: "required",
    extensions: {
        prf: { eval: { first: PRF_INPUT } },
    } as AuthenticationExtensionsClientInputs,
});

/**
 * The node's challenge as a key's touch needs it: its key and its nonce.
 * (What names a passkey, `rpId` and `credentialId`, is not asked for: a
 * key has neither.)
 */
export const parseKeyChallenge = (body: unknown): { publicKey: string; nonce: string } => {
    const b = record(body);
    if (!b || typeof b.publicKey !== "string" || typeof b.nonce !== "string")
        throw new Error("The node gave no challenge for the secret key.");
    return { publicKey: b.publicKey, nonce: b.nonce };
};

/** Asks the person for the admin's secret key: its 32 bytes (`readKey`), which the touch wipes. Rejects if it was not given. */
export type AskKey = () => Promise<Uint8Array>;

export type VaultChange = "set-secret" | "remove-secret" | "prepare" | "activate";

type Fetch = (address: string, init?: RequestInit) => Promise<Response>;

const refusal = async (reply: Response): Promise<AdminLoginError> => {
    const text = await reply.text().catch(() => "");
    let said: unknown;
    try {
        said = record(JSON.parse(text))?.error;
    } catch {
        said = undefined;
    }
    return new AdminLoginError(
        reply.status,
        typeof said === "string" && said ? said : `The node refused the request (${reply.status}).`,
    );
};

/** The vault's routes, asked of this page's own host with its cookies and no other's. */
export const vaultAdmin = (ask: Fetch = (address, init) => fetch(address, init)) => {
    const post = async (path: string, body: object): Promise<unknown> => {
        const reply = await ask(path, {
            method: "POST",
            credentials: "same-origin",
            cache: "no-store",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify(body),
        });
        if (!reply.ok) throw await refusal(reply);
        return reply.json().catch(() => undefined);
    };
    const contents = async (): Promise<VaultContents> => {
        const reply = await ask("/vault", {
            credentials: "same-origin",
            cache: "no-store",
            headers: { Accept: "application/json" },
        });
        if (!reply.ok) throw await refusal(reply);
        const view = parseVaultContents(await reply.json().catch(() => undefined));
        if (!view) throw new Error("The node's answer about its vault is not one.");
        return view;
    };
    /** One touch: a challenge of the node's, the passkey asked once, its secret in a box to the challenge. */
    const touch = async (passkeys: Passkeys): Promise<{ nonce: string; box: string }> => {
        const challenge = parseTouchChallenge(await post("/vault/challenge", {}));
        const used = (await passkeys.get({
            publicKey: touchOptions(challenge),
        })) as UsedPasskey | null;
        if (!used) throw new Error("The browser gave no passkey.");
        const { box } = await boxFor(prfOf(used), challenge);
        if (!box) throw new AdminLoginError(0, NO_PRF);
        return { nonce: challenge.nonce, box: toBase64Url(box) };
    };
    /** A refusal of the node's, said of a key: the vault's sentences name a passkey. */
    const ofKey = (e: unknown): unknown =>
        e instanceof AdminLoginError ? new AdminLoginError(e.status, keyWords(e.message)) : e;
    /**
     * One touch by an admin whose way in is a secret key. The person is
     * asked FIRST (a closed box sends nothing, and no challenge of the
     * node's waits while they look for the key); then a challenge of the
     * node's, and the key's 32 bytes where the passkey's answer stands:
     * `boxFor`, the same call, which wipes them. Nothing of the key is
     * kept for a next touch, and nothing of it is in what is thrown.
     */
    const touchByKey = async (askKey: AskKey): Promise<{ nonce: string; box: string }> => {
        const key: unknown = await askKey();
        try {
            if (!(key instanceof Uint8Array) || key.length !== 32)
                throw new Error("The secret key was not read: nothing was sent.");
            let challenge: { publicKey: string; nonce: string };
            try {
                challenge = parseKeyChallenge(await post("/vault/challenge", {}));
            } catch (e) {
                throw ofKey(e);
            }
            const { box } = await boxFor(key, challenge);
            if (!box) throw new AdminLoginError(0, KEY_NOT_SEALED);
            return { nonce: challenge.nonce, box: toBase64Url(box) };
        } finally {
            if (key instanceof Uint8Array) key.fill(0);
        }
    };
    /**
     * One change to one name. `development`: the vault's view said the node
     * is a test node, whose vault asks for no touch. Otherwise the touch
     * is the admin's: `key` asks for the secret key of an admin who has
     * one, `passkeys` are the browser's for one who has a passkey.
     * `value` only for `set-secret`; it is in the request and nowhere else.
     */
    const change = async (
        method: VaultChange,
        label: string,
        how: { passkeys?: Passkeys; key?: AskKey; development: boolean; value?: string },
    ): Promise<VaultContents> => {
        if (!validLabel(label))
            throw new Error(
                "A name in the vault is the service's account, a dot, and a name: lower-case letters, digits and hyphens, such as x-signup.github.",
            );
        if (method === "set-secret" && !how.value) throw new Error("The secret is empty.");
        const proof = async () => {
            if (how.key) return touchByKey(how.key);
            if (how.passkeys) return touch(how.passkeys);
            throw new Error("A change to the node's vault needs the admin's passkey or secret key.");
        };
        const body = {
            label,
            ...(method === "set-secret" ? { value: how.value } : {}),
            ...(how.development ? {} : { touch: await proof() }),
        };
        let answer: unknown;
        try {
            answer = await post(`/vault/${method}`, body);
        } catch (e) {
            throw how.key ? ofKey(e) : e;
        }
        const view = parseVaultContents(answer);
        if (!view) throw new Error("The node's answer about its vault is not one.");
        return view;
    };
    return {
        contents,
        touch,
        touchByKey,
        change,
        /** Forgets everything the vault holds in memory: the node stops serving until an admin signs in again. */
        lock: async (): Promise<void> => {
            await post("/vault/lock", {});
        },
    };
};
