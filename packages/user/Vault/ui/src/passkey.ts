// The passkey ceremonies of the vault's origin (gofractally/psibase#2334,
// sections 1 and 8). The passkey is made for this host, which is its
// relying-party id by default, so a page on any other origin, Supervisor's
// included, cannot ask for it or for the secret it derives.
//
// INTERIM: until sign-in itself moves to this origin, this is a passkey of
// the vault's own, beside the one an account signs in with. Passkeys that
// derive no secret (no PRF) cannot unlock a vault yet.
import { prfInput } from "./derive";

interface PrfResults {
    prf?: { enabled?: boolean; results?: { first?: ArrayBuffer } };
}

export class Cancelled extends Error {
    constructor() {
        super("The passkey was not used.");
    }
}
export class NoSecret extends Error {
    constructor() {
        super(
            "This passkey cannot derive the secret a vault is unlocked with. Use a passkey provider that supports it (iCloud Keychain, Google Password Manager on Android or Windows Hello on recent browsers, or a recent security key).",
        );
    }
}

const asCancelled = (e: unknown): never => {
    if (e instanceof DOMException && (e.name === "NotAllowedError" || e.name === "AbortError")) {
        // The browser gives one name to a closed dialog and to several
        // refusals of its own; its words say which.
        console.warn(`passkey: ${e.name}: ${e.message}`);
        throw new Cancelled();
    }
    throw e;
};

const prf = () => ({ prf: { eval: { first: prfInput() } } });

/** The secret a passkey derives, by an assertion from one of `allowed`. */
export const readSecret = async (allowed: Uint8Array[]): Promise<{ credentialId: Uint8Array; secret: Uint8Array }> => {
    const assertion = (await navigator.credentials
        .get({
            publicKey: {
                challenge: crypto.getRandomValues(new Uint8Array(32)),
                userVerification: "required",
                allowCredentials: allowed.map((id) => ({ type: "public-key" as const, id: id as BufferSource })),
                extensions: prf(),
            } as PublicKeyCredentialRequestOptions,
        })
        .catch(asCancelled)) as PublicKeyCredential | null;
    if (!assertion) throw new Cancelled();
    const first = (assertion.getClientExtensionResults() as PrfResults).prf?.results?.first;
    if (!first) throw new NoSecret();
    return { credentialId: new Uint8Array(assertion.rawId), secret: new Uint8Array(first) };
};

/** A new passkey for `account`'s vault, and its secret. */
export const createPasskey = async (network: string, account: string, onSecondTouch: () => void) => {
    const credential = (await navigator.credentials
        .create({
            publicKey: {
                rp: { name: `${network} vault` },
                user: {
                    id: crypto.getRandomValues(new Uint8Array(16)),
                    name: account,
                    displayName: `${account} (vault)`,
                },
                challenge: crypto.getRandomValues(new Uint8Array(32)),
                pubKeyCredParams: [
                    { type: "public-key", alg: -7 },
                    { type: "public-key", alg: -257 },
                ],
                authenticatorSelection: { residentKey: "required", userVerification: "required" },
                extensions: prf(),
            } as PublicKeyCredentialCreationOptions,
        })
        .catch(asCancelled)) as PublicKeyCredential | null;
    if (!credential) throw new Cancelled();
    const ext = credential.getClientExtensionResults() as PrfResults;
    const credentialId = new Uint8Array(credential.rawId);
    if (ext.prf?.results?.first) return { credentialId, secret: new Uint8Array(ext.prf.results.first) };
    if (!ext.prf?.enabled) throw new NoSecret();
    // Made, and able to derive a secret, but most providers give it only
    // on use: one more touch.
    onSecondTouch();
    return readSecret([credentialId]);
};
