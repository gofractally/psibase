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

import { type KeyRef, VaultError } from "./core";
import { accountNumber } from "./derive";
import { exportTicket, keysOf, stateOf, supervisorOrigin } from "./session";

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
    | { op: "export-ticket"; seed: string };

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

    if (request.op === "export-ticket") {
        // Nothing private is returned: only the id of a request that the
        // vault's page will put to the user, who must then use the passkey.
        if ((await stateOf(account)) === "none")
            throw new VaultError("locked", "there is no vault to export from");
        if (typeof request.seed !== "string" || !request.seed || request.seed.length > 32)
            throw new VaultError("invalid-input", "a sub-seed's name is 1 to 32 bytes");
        return { ticket: await exportTicket(account, service, request.seed) };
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
