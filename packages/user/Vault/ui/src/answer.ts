// What the vault answers to each request Supervisor passes on (gofractally/
// psibase#2334, sections 3 to 5). This runs in the vault's worker
// (worker.ts): it is the only place the unlocked secret is used.
//
// A request names an operation and a key reference. What goes back is a
// public key, a signature or derived bytes; never a private key, a
// sub-seed or V.
import { bytesToHex, hexToBytes } from "@noble/hashes/utils";

import { ERASABLE, IMPORTED, type KeyRef, VaultError } from "./core";
import { accountNumber } from "./derive";
import { createErasable, keysOf, openWith, stateOf, ticketFor } from "./session";

interface WireRef {
    seed: string;
    suite: KeyRef["suite"];
    path: number[];
    tweak?: string;
    expected?: string;
}

export type Op =
    | { op: "status" }
    | { op: "public-key"; key: WireRef }
    | { op: "extended-public"; key: WireRef }
    | {
          op: "sign";
          /** Signed in order; all or none. */
          items: (
              | { kind: "ecdsa"; key: WireRef; digest: string }
              | { kind: "schnorr"; key: WireRef; message: string }
          )[];
      }
    | { op: "derive-secret"; seed: string; label: string; length: number }
    /** Asks that the vault's own page show one of the caller's phrases. */
    | { op: "export-ticket"; seed: string }
    /** Asks that the vault's own page take a phrase in, under a name of the imported kind. */
    | { op: "import-ticket"; seed: string }
    | { op: "list-imported" }
    /**
     * From Supervisor's sign-in page only, where the account's passkey was
     * just used: the wrap key made from it, which opens or makes the vault.
     */
    | { op: "unlock"; wrapKey: string; credentialId: string; fresh?: boolean }
    /** Makes an erasable sub-seed of the caller's, under a name of that kind. */
    | { op: "create-erasable"; seed: string }
    | { op: "list-erasable" }
    /** Asks that the vault's own page destroy one, after its prompt and the passkey. */
    | { op: "destroy-ticket"; seed: string };

const MAX_ITEMS = 256;

const refOf = (wire: WireRef): KeyRef => ({
    seed: wire.seed,
    suite: wire.suite,
    path: wire.path,
    tweak: wire.tweak === undefined ? undefined : hexToBytes(wire.tweak),
    expected: wire.expected === undefined ? undefined : hexToBytes(wire.expected),
});

export const answer = async (service: string, account: string, request: Op): Promise<unknown> => {
    if (accountNumber(service) === 0n || accountNumber(account) === 0n)
        throw new VaultError("invalid-input", "the caller is not named");
    if (request.op === "status") return { state: await stateOf(account) };

    if (request.op === "unlock") {
        // Only Supervisor's own pages make this request: an app's call goes
        // through host:vault, which has no such operation.
        if (service !== "supervisor") throw new VaultError("invalid-input", "not a request an app can make");
        const key = hexToBytes(request.wrapKey);
        if (key.length !== 32) throw new VaultError("invalid-input", "a wrap key is 32 bytes");
        try {
            return { outcome: await openWith(account, key, hexToBytes(request.credentialId), request.fresh === true) };
        } catch (e) {
            if (e instanceof Error && e.message === "wrong-passkey")
                throw new VaultError("wrong-passkey", "that passkey does not open this account's vault");
            throw e;
        }
    }

    if (request.op === "export-ticket" || request.op === "import-ticket" || request.op === "destroy-ticket") {
        // Nothing private is returned or taken here: only the id of a
        // request that the vault's page will put to the user, who must
        // then use the passkey.
        if ((await stateOf(account)) === "none")
            throw new VaultError("locked", "this account has no vault yet");
        if (typeof request.seed !== "string" || !request.seed || request.seed.length > 32)
            throw new VaultError("invalid-input", "a name is 1 to 32 bytes");
        const importing = request.op === "import-ticket";
        if (importing && !request.seed.startsWith(IMPORTED))
            throw new VaultError("invalid-input", `an imported phrase's name starts with ${IMPORTED}`);
        const destroying = request.op === "destroy-ticket";
        if (destroying && !request.seed.startsWith(ERASABLE))
            throw new VaultError("invalid-input", "only an erasable sub-seed can be destroyed");
        return {
            ticket: await ticketFor(
                importing ? "import" : destroying ? "destroy" : "export",
                account,
                service,
                request.seed,
            ),
        };
    }

    if (request.op === "create-erasable") {
        if (typeof request.seed !== "string" || !request.seed.startsWith(ERASABLE) || request.seed.length > 32)
            throw new VaultError("invalid-input", `an erasable sub-seed's name starts with ${ERASABLE}`);
        try {
            await createErasable(account, service, request.seed);
        } catch (e) {
            const message = e instanceof Error ? e.message : String(e);
            throw new VaultError(message.includes("locked") ? "locked" : "invalid-input", message);
        }
        return {};
    }

    const keys = await keysOf(account);
    if (!keys) throw new VaultError("locked", "the vault is locked");
    switch (request.op) {
        case "public-key":
            return { publicKey: bytesToHex(keys.publicKey(service, refOf(request.key))) };
        case "extended-public":
            return { extendedPublic: keys.extendedPublic(service, refOf(request.key)) };
        case "sign": {
            if (!Array.isArray(request.items) || request.items.length > MAX_ITEMS)
                throw new VaultError("invalid-input", `at most ${MAX_ITEMS} signatures at once`);
            return {
                signatures: request.items.map((item) =>
                    bytesToHex(
                        item.kind === "ecdsa"
                            ? keys.signEcdsaDigest(service, refOf(item.key), hexToBytes(item.digest))
                            : keys.signSchnorr(service, refOf(item.key), hexToBytes(item.message)),
                    ),
                ),
            };
        }
        case "list-erasable":
            return { names: keys.listErasable(service) };
        case "list-imported":
            return { names: keys.listImported(service) };
        case "derive-secret":
            return {
                secret: bytesToHex(keys.deriveSecret(service, request.seed, request.label, request.length)),
            };
        default:
            throw new VaultError("invalid-input", "unknown operation");
    }
};
