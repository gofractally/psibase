// Transactions signed by an account's owner key.
//
// The owner key exists only on the vault's origin, for a moment after a
// passkey prompt. The actions that only it may authorise (changing keys,
// the recovery partner, pausing, freezing) are packed and submitted from
// here, and the vault signs the transaction's digest (gofractally/
// psibase#2334): the key never comes to this page or the supervisor's key
// store.
import { sha256 } from "@noble/hashes/sha256";

// (This one module of the shared library, from its source: it imports nothing, and the sign-in pages take nothing else with it.)
import { fetchHead, isSequenceRefusal, raiseSequence, sequencedTapos, signedElsewhereText } from "../../../../CommonApi/common/packages/common-lib/src/tapos";
import { noteResponse, noteSending } from "../host/signed-log";
import { requestFailed } from "./failed";
import { bytesToHex, hexToBytes } from "./key-format";
import type { AccountKeys } from "./passkey";
import { requireInBlock } from "./push-reply";

const VERIFIER_K1 = "verify-k1";
const AUTH_SERVICE = "auth-sig";

export interface OwnerAction {
    method: string;
    /** JSON arguments of the auth service's action. */
    data: unknown;
    /** Defaults to the account itself. */
    sender?: string;
}

const postForBytes = async (
    url: string,
    json: unknown,
    token?: string,
): Promise<Uint8Array> => {
    const res = await fetch(url, {
        method: "POST",
        headers: {
            "Content-Type": "application/json",
            // The node wants to know who is asking, even to pack an action.
            ...(token ? { Authorization: `Bearer ${token}` } : {}),
        },
        body: JSON.stringify(json),
    });
    if (!res.ok) {
        throw new Error(requestFailed(res.status, await res.text().catch(() => "")));
    }
    return new Uint8Array(await res.arrayBuffer());
};

/** Whatever signs a transaction: the claim it makes and how it proves it. */
export interface TxSigner {
    /** The verify service for the key. */
    verifier: string;
    /** The public key exactly as the chain stores it, hex DER. */
    claimHex: string;
    /** Signs the transaction digest; hex r || s, low-S. */
    sign(digest: Uint8Array): string | Promise<string>;
}

/** The chain's last sequence of `account` (`Accounts::getAccount(account).txSequence`); undefined if it cannot be read. */
const chainSequence = async (net: { siblingOrigin: (service: string) => string; token: string }, account: string): Promise<number | undefined> => {
    try {
        const res = await fetch(`${net.siblingOrigin("accounts")}/graphql`, {
            method: "POST",
            headers: { "Content-Type": "application/graphql", ...(net.token ? { Authorization: `Bearer ${net.token}` } : {}) },
            body: `query { getAccount(accountName: "${account}") { txSequence } }`,
            cache: "no-store",
        });
        const last = ((await res.json()) as { data?: { getAccount?: { txSequence?: unknown } | null } }).data?.getAccount?.txSequence;
        return typeof last === "number" ? last : undefined;
    } catch {
        return undefined;
    }
};

/**
 * Signs `actions` as `account` and submits them. Returns once the
 * transaction has been applied; throws with the network's reason if it was
 * refused.
 *
 * THE TRANSACTION IS SEQUENCED (gofractally/psibase#2512): a person
 * confirms it (the owner key signs after a passkey prompt, an imported key
 * after it is typed), and that can take longer than the ten seconds a
 * transaction with an expiration may have. Its sequence is the head
 * block's time in seconds, or one above the last this page signed for the
 * first action's sender; it is good for 120 blocks after the head it was
 * made against. This computer's clock is not read.
 *
 * If the node refuses it because the account's sequence is not below its
 * own, a transaction of the account signed somewhere else was applied
 * first. This one was not: these bytes left this page once, and the answer
 * to that push is the refusal. It is then signed again ONCE, with the
 * sequence after the chain's last (`Accounts::getAccount`), and sent; if
 * that is refused the same way, the person is told in a plain sentence.
 */
export const pushSignedToBlock = async (
    net: { siblingOrigin: (service: string) => string; token: string },
    account: string,
    signer: TxSigner,
    actions: OwnerAction[],
): Promise<void> => {
    const packedActions = await Promise.all(
        actions.map(async (action) => ({
            sender: action.sender ?? account,
            service: AUTH_SERVICE,
            method: action.method,
            rawData: bytesToHex(
                await postForBytes(
                    `${net.siblingOrigin(AUTH_SERVICE)}/pack_action/${action.method}`,
                    action.data,
                    net.token,
                ),
            ),
        })),
    );
    // The account the sequence is of: the sender of the first action.
    const first = packedActions[0].sender;
    for (let signing = 0; ; ++signing) {
        const { sequence: _sequence, ...tapos } = sequencedTapos(await fetchHead(), first);
        const transaction = {
            tapos,
            actions: packedActions,
            claims: [{ service: signer.verifier, rawData: signer.claimHex }],
        };
        const packed = await postForBytes("/common/pack/Transaction", transaction);
        const proof = await signer.sign(sha256(packed));
        const signed = await postForBytes("/common/pack/SignedTransaction", {
            transaction,
            proofs: [proof],
        });
        const sent = noteSending(signed, { path: "owner" }, net.siblingOrigin("transact"));
        const res = await fetch(
            `${net.siblingOrigin("transact")}/push_transaction?wait_for=block`,
            {
                method: "POST",
                headers: {
                    "Content-Type": "application/octet-stream",
                    Accept: "application/json",
                },
                body: new Blob([signed.buffer as ArrayBuffer]),
            },
        );
        noteResponse(sent, res);
        try {
            await requireInBlock(res);
            return;
        } catch (e) {
            if (!(e instanceof Error) || !isSequenceRefusal(e.message)) throw e;
            // The next one signed for the account is above the chain's last.
            const last = await chainSequence(net, first);
            if (last !== undefined) raiseSequence(first, last);
            if (signing > 0) throw new Error(signedElsewhereText(first));
        }
    }
};

/** `pushSignedToBlock` with the account's owner key, which signs in the vault. */
export const pushAsOwnerToBlock = (
    net: { siblingOrigin: (service: string) => string; token: string },
    account: string,
    keys: AccountKeys,
    actions: OwnerAction[],
): Promise<void> =>
    pushSignedToBlock(
        net,
        account,
        {
            verifier: VERIFIER_K1,
            claimHex: keys.owner.key,
            sign: (digest) => keys.signAsOwner(digest),
        },
        actions,
    );

export { hexToBytes };
