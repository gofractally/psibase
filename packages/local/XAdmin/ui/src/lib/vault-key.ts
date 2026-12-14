// The node's block-signing key is the vault's (rust/node/psinode/VAULT.md):
// `POST /native/admin/keys` with a verifier service and nothing else (no
// device, no key) answers the claim of it while the vault is unlocked. One
// key, made at the first ask, the same answer every time.

export interface KeyClaim {
    service: string;
    /** The public key, DER SubjectPublicKeyInfo, hex. */
    rawData: string;
}

type Post = (path: string, body: unknown) => Promise<Response>;

/** The claim of the vault's block-signing key, of the kind `service` verifies. */
export const blockSigningClaim = async (
    post: Post,
    service: string,
): Promise<KeyClaim> => {
    const answer: unknown = await (
        await post("/native/admin/keys", { service })
    ).json();
    const claim = Array.isArray(answer) ? answer[0] : undefined;
    if (
        typeof claim !== "object" ||
        claim === null ||
        claim.service !== service ||
        typeof claim.rawData !== "string" ||
        !/^([0-9a-fA-F]{2})+$/.test(claim.rawData)
    )
        throw new Error(
            "The node did not answer the claim of its block-signing key.",
        );
    return { service: claim.service, rawData: claim.rawData };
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
