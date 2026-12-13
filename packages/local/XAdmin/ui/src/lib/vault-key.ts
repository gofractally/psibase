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
