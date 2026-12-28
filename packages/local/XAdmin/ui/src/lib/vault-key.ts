// The node's block-signing key is the vault's (rust/node/psinode/VAULT.md):
// `POST /native/admin/keys` with the word of a key's type and nothing else
// (no device, no key) answers that key while the vault is unlocked. One
// key, made at the first ask, the same answer every time.
//
// WHAT IS ANSWERED IS A KEY AND NO CLAIM (doc/consensus/claims-build.md,
// H.9). `service` is the word of the key's type, the name of the type's
// checker account, and names no code. A claim names the code that checks
// it by that code's hash, read on the chain the claim is for
// (src/lib/producer-send.ts).

export interface VaultKey {
    /** The word of the key's type: the name of the type's checker account. */
    service: string;
    /** The public key, DER SubjectPublicKeyInfo, hex. */
    rawData: string;
}

type Post = (path: string, body: unknown) => Promise<Response>;

/** The vault's block-signing key, of the type `service` names. */
export const blockSigningKey = async (
    post: Post,
    service: string,
): Promise<VaultKey> => {
    const answer: unknown = await (
        await post("/native/admin/keys", { service })
    ).json();
    const key = Array.isArray(answer) ? answer[0] : undefined;
    if (
        typeof key !== "object" ||
        key === null ||
        key.service !== service ||
        typeof key.rawData !== "string" ||
        !/^([0-9a-fA-F]{2})+$/.test(key.rawData)
    )
        throw new Error("The node did not answer its block-signing key.");
    return { service: key.service, rawData: key.rawData };
};

/**
 * The public key of a key of the vault's that signs for a chain account
 * (`node.account.<name>`; `POST /vault/account-key`), as PEM. No touch: a
 * public key, made by the vault at the first ask. The private half never
 * leaves the vault.
 */
export const accountKeyPem = async (post: Post, label: string): Promise<string> => {
    const answer: unknown = await (await post("/vault/account-key", { label })).json();
    const key =
        typeof answer === "object" && answer !== null
            ? (answer as { publicKey?: unknown }).publicKey
            : undefined;
    if (typeof key !== "string" || !/^[A-Za-z0-9_-]{80,}$/.test(key))
        throw new Error("The node's vault did not answer the account's key.");
    const b64 = key.replace(/-/g, "+").replace(/_/g, "/");
    const padded = b64 + "=".repeat((4 - (b64.length % 4)) % 4);
    return `-----BEGIN PUBLIC KEY-----\n${padded.match(/.{1,64}/g)!.join("\n")}\n-----END PUBLIC KEY-----\n`;
};
