// The vault as Supervisor reaches it (gofractally/psibase#2334, sections 1
// and 3): a frame with no page of its own, which answers messages.
//
// - It answers Supervisor's origin and nobody else: the origin the browser
//   puts on a message cannot be chosen by its sender, and the frame also
//   refuses to be anywhere but directly inside the window that asks.
// - It takes Supervisor's word for which service is calling and for which
//   account. That is the one thing it trusts Supervisor for.
// - A request names an operation and a key reference. What goes back is a
//   public key, a signature or derived bytes; never a private key, a
//   sub-seed or V.
import { bytesToHex, hexToBytes } from "@noble/hashes/utils";

import { ERASABLE, IMPORTED, type KeyRef, VaultError } from "./core";
import { accountNumber } from "./derive";
import { createErasable, keysOf, stateOf, supervisorOrigin, ticketFor } from "./session";

interface WireRef {
    seed: string;
    suite: KeyRef["suite"];
    path: number[];
    tweak?: string;
    expected?: string;
}

type Op =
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
    /** Makes an erasable sub-seed of the caller's, under a name of that kind. */
    | { op: "create-erasable"; seed: string }
    | { op: "list-erasable" }
    /** Asks that the vault's own page destroy one, after its prompt and the passkey. */
    | { op: "destroy-ticket"; seed: string };

interface Request {
    type: "vault-request";
    id: string;
    /** As Supervisor reports them. */
    service: string;
    account: string;
    request: Op;
}

const MAX_ITEMS = 256;

const refOf = (wire: WireRef): KeyRef => ({
    seed: wire.seed,
    suite: wire.suite,
    path: wire.path,
    tweak: wire.tweak === undefined ? undefined : hexToBytes(wire.tweak),
    expected: wire.expected === undefined ? undefined : hexToBytes(wire.expected),
});

const answer = async (service: string, account: string, request: Op): Promise<unknown> => {
    if (accountNumber(service) === 0n || accountNumber(account) === 0n)
        throw new VaultError("invalid-input", "the caller is not named");
    if (request.op === "status") return { state: await stateOf(account) };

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

const supervisor = supervisorOrigin();

window.addEventListener("message", (event: MessageEvent) => {
    // Only Supervisor, and only as this frame's own parent.
    if (event.origin !== supervisor || event.source !== window.parent) return;
    const message = event.data as Request;
    if (message?.type !== "vault-request" || typeof message.id !== "string") return;
    const reply = (body: object) =>
        window.parent.postMessage({ type: "vault-reply", id: message.id, ...body }, supervisor);
    answer(message.service, message.account, message.request).then(
        (value) => reply({ ok: true, value }),
        (e) =>
            reply({
                ok: false,
                code: e instanceof VaultError ? e.code : "failed",
                message: e instanceof Error ? e.message : String(e),
            }),
    );
});

// Not framed by Supervisor: nothing to do here.
if (window.parent !== window) window.parent.postMessage({ type: "vault-ready" }, supervisor);
