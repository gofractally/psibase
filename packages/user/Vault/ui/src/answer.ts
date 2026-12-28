// What the vault answers to each request Supervisor passes on (gofractally/
// psibase#2334, sections 3 to 5). This runs in the vault's worker
// (worker.ts): it is the only place the unlocked secret is used.
//
// A request names an operation and a key reference. What goes back is a
// public key, a signature or derived bytes; never a private key, a
// sub-seed or V.
import { sha256 } from "@noble/hashes/sha256";
import { bytesToHex, hexToBytes } from "@noble/hashes/utils";
import { createBase58check } from "@scure/base";

import { ERASABLE, IMPORTED, type KeyRef, Keys, VaultError } from "./core";
import { type Epochs, grantOf, wipeGrant } from "./enter/kept";
import { requestForNoKey } from "./enter/request";
import { signedTicket } from "./enter/ticket";
import { accountNumber } from "./derive";
import { type KeyStoreOp, keyStoreOp } from "./keystore";
import { chainId, createErasable, keysOf, ownStateOf, ticketFor } from "./session";
import * as store from "./store";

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
    /** Makes an erasable sub-seed of the caller's, under a name of that kind. */
    | { op: "create-erasable"; seed: string }
    | { op: "list-erasable" }
    /** From Supervisor's `host` service only: the plugins' key store. */
    | KeyStoreOp
    /**
     * From Supervisor's `host` service only: ONE APP'S OWN KEYS, FOR THAT APP'S CLIENT PLUGIN. `app` is the app
     * whose plugin asked, by the host's word (its broker's stamp); `request` is one of `OWN_OPS`, answered
     * exactly as it is answered to that app itself. The same keys by another way, and no others.
     */
    | { op: "ks/own"; account: string; app: string; request: Op }
    /** Asks that the vault's own page destroy one, after its prompt and the passkey. */
    | { op: "destroy-ticket"; seed: string };

const MAX_ITEMS = 256;

/** What `ks/own` carries: what a wallet asks about its own sub-seeds' keys. Nothing that hands out a secret, makes or destroys a sub-seed, or is the host's own. */
const OWN_OPS = ["status", "extended-public", "sign", "list-imported", "export-ticket", "import-ticket"];

const refOf = (wire: WireRef): KeyRef => ({
    seed: wire.seed,
    suite: wire.suite,
    path: wire.path,
    tweak: wire.tweak === undefined ? undefined : hexToBytes(wire.tweak),
    expected: wire.expected === undefined ? undefined : hexToBytes(wire.expected),
});

/** The words for "nothing of this account is kept under this app's pages": the one who asked can have the visitor taken to where it is placed. */
const notPlaced = async (account: string) => {
    const request = await requestForNoKey();
    return new VaultError("locked", `no key of ${account} is kept under this app's pages in this browser yet`, {
        account,
        partition: true,
        ...(request ? { request } : {}),
    });
};

export const answer = async (service: string, account: string, request: Op, epochs: Epochs = {}): Promise<unknown> => {
    if (accountNumber(service) === 0n || accountNumber(account) === 0n)
        throw new VaultError("invalid-input", "the caller is not named");
    // WHERE THIS IS (place.ts). `direct`: what is stored here is the
    // vault's own page's storage, and everything works on it as built. Not
    // direct: this frame is under an app's pages in a browser that keeps
    // this origin's storage apart, and it works from the GRANT the vault's
    // own page placed here (enter/): the account's signing key, and the
    // keys of the app whose pages these are, and nothing else.
    const direct = await store.seesOwnPage();
    const chainHex = async () => bytesToHex(await chainId());
    if (request.op === "status") {
        // (Of the account's OWN vault: one that carries the mark of a new account's making is none to an app.)
        if (direct) return { state: await ownStateOf(account) };
        // Under an app's pages with nothing of the account placed there: that
        // is not "this account has no vault". It is answered as a vault that
        // has to be opened first, with this frame's request, so that the one
        // who asked has the visitor taken to where the keys are placed.
        const placed = await grantOf(await chainHex(), account, epochs);
        if (placed) {
            wipeGrant(placed);
            return { state: "unlocked", partition: true };
        }
        throw await notPlaced(account);
    }

    if (request.op === "ks/own") {
        // THE HOST SAYS WHICH APP'S PLUGIN ASKED, and nobody else can: an app that sent these words (through
        // `host:vault`, where Supervisor names the app itself as the caller) is refused.
        if (service !== "host") throw new VaultError("invalid-input", "not a request an app can make");
        const { app, request: inner } = request;
        if (typeof app !== "string" || accountNumber(app) === 0n) throw new VaultError("invalid-input", "the app is not an account's name");
        if (typeof inner?.op !== "string" || !OWN_OPS.includes(inner.op)) throw new VaultError("invalid-input", "not a request about an app's own keys");
        // Answered as to the app itself: the same code, the same keys.
        const said = await answer(app, String(request.account), inner, epochs);
        // (Bytes: the extended key's 78, not their text.)
        if (inner.op === "extended-public") return { key: bytesToHex(createBase58check(sha256).decode((said as { extendedPublic: string }).extendedPublic)) };
        return said;
    }

    if (typeof request.op === "string" && request.op.startsWith("ks/")) {
        // The plugins' key store (keystore.ts). Only `host`, the service of
        // Supervisor's own plugins, is forwarded here: `host:crypto` asks
        // through Supervisor itself, never through `host:vault`, which is
        // how an app's plugin reaches the vault and which has no such
        // operation.
        if (service !== "host") throw new VaultError("invalid-input", "not a request an app can make");
        return keyStoreOp(request as KeyStoreOp, epochs);
    }

    if (!direct) {
        const grant = await grantOf(await chainHex(), account, epochs);
        if (!grant) throw await notPlaced(account);
        try {
            // The keys here are one app's: the app whose pages this frame
            // is under. A plugin of another service finds nothing of its
            // own (that would take the user's yes on the vault's own page,
            // once for the app, the service and the device: not built).
            if (service !== grant.app)
                throw new VaultError("not-here", `the keys of ${service} are not kept under ${grant.app}'s pages in this browser`, { service, app: grant.app });
            if (request.op === "export-ticket" || request.op === "import-ticket" || request.op === "destroy-ticket") {
                checkTicket(request);
                // What the vault's own page is asked to do, as arguments of
                // the visit to it, with a checksum under the secret this
                // partition and that page share: an app can neither make
                // one nor change one (store.ts `Ticket`).
                const kind = request.op === "import-ticket" ? "import" : request.op === "destroy-ticket" ? "destroy" : "export";
                return { ticket: await signedTicket(grant.partitionSecret, { kind, account, service, seed: request.seed }) };
            }
            if (request.op === "create-erasable")
                throw new VaultError("not-here", "an erasable sub-seed is made on the vault's own page, which this browser keeps apart from an app's pages");
            const prefixed = <T>(all: Record<string, T>) => new Map(Object.entries(all).map(([k, v]) => [`${grant.app}\n${k}`, v]));
            return withKeys(
                Keys.forService(grant.app, grant.serviceSecret, { chainId: grant.chainId, account }, prefixed(grant.imported), prefixed(grant.erasable)),
                service,
                request,
            );
        } finally {
            grant.signingKey.secret.fill(0);
            grant.portable?.fill(0);
        }
    }

    if (request.op === "export-ticket" || request.op === "import-ticket" || request.op === "destroy-ticket") {
        // Nothing private is returned or taken here: only the id of a
        // request that the vault's page will put to the user, who must
        // then use the passkey.
        if ((await ownStateOf(account)) === "none")
            throw new VaultError("locked", "this account has no vault yet");
        checkTicket(request);
        const importing = request.op === "import-ticket";
        const destroying = request.op === "destroy-ticket";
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
    return withKeys(keys, service, request);
};

const checkTicket = (request: { op: string; seed: string }) => {
    if (typeof request.seed !== "string" || !request.seed || request.seed.length > 32)
        throw new VaultError("invalid-input", "a name is 1 to 32 bytes");
    if (request.op === "import-ticket" && !request.seed.startsWith(IMPORTED))
        throw new VaultError("invalid-input", `an imported phrase's name starts with ${IMPORTED}`);
    if (request.op === "destroy-ticket" && !request.seed.startsWith(ERASABLE))
        throw new VaultError("invalid-input", "only an erasable sub-seed can be destroyed");
};

/** What is done with a service's keys, wherever they came from. */
const withKeys = (keys: Keys, service: string, request: Op): unknown => {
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
