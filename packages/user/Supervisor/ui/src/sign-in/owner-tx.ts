// Transactions signed by an account's owner key.
//
// The owner key exists only on the vault's origin, for a moment after a
// passkey prompt. The actions that only it may authorise (changing keys,
// the recovery partner, pausing, freezing) are packed and submitted from
// here, and the vault signs the transaction's digest (gofractally/
// psibase#2334): the key never comes to this page or the supervisor's key
// store.
// (These modules of the shared library, from their source: with the one of the refusals' words they read, they
// import nothing else, and the sign-in pages take nothing more with them.)
import { accountName } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import { fetchHead, isSequenceRefusal, raiseSequence, sequencedTapos, signedElsewhereText } from "../../../../CommonApi/common/packages/common-lib/src/tapos";
import { whatAKeySigns } from "../../../../CommonApi/common/packages/common-lib/src/transaction-bytes";
import { noteResponse, noteSending } from "../host/signed-log";
import { storedChecker } from "../stored-checker";
import type { ChainRecord } from "./device";
import { requestFailed } from "./failed";
import { bytesToHex, hexToBytes } from "./key-format";
import type { AccountKeys } from "./passkey";
import { requireInBlock } from "./push-reply";

const AUTH_SERVICE = "auth-sig";

/** What the person reads where the account's record gave no checker beside the key that would sign. */
export const keyNotRead = (account: string) => `The key of ${account} could not be read. Nothing was signed.`;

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
    /**
     * WHAT THE ACCOUNT'S RECORD ANSWERED BESIDE THE KEY (gofractally/psibase#3275), as it came: the checker the
     * chain holds with that key. Never a constant, never one worked out from the key's type; ../stored-checker.ts
     * makes the claim's 8 bytes of it, and where it gives none nothing is signed.
     */
    checker: unknown;
    /** The public key exactly as the chain stores it, hex DER. */
    claimHex: string;
    /**
     * Signs the 32 bytes it is handed, as they are (it hashes nothing): the hash for the block the transaction's
     * header names and the transaction's id (common-lib `whatAKeySigns`). Hex r || s, low-S.
     */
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
 * THE ORDER (doc/consensus/claims.md, section 8). Everything that needs
 * the person comes BEFORE this function is called: the passkey prompt that
 * lets the owner key sign, the key that is typed. Then, here: the chain's
 * head is read, once for one signing and from the node (never out of
 * anything remembered); the transaction is built for that head (the block
 * its header names, the budget for its one signature); the key signs the
 * hash for that head's block and the transaction's id; the push. `sign`
 * asks nobody anything: between the head and the signature there is no
 * question.
 *
 * THE TRANSACTION IS SEQUENCED (gofractally/psibase#2512): its sequence is
 * the head block's time in seconds, or one above the last this page signed
 * for the first action's sender; it is good for 120 blocks after the head
 * it was made against. This computer's clock is not read.
 *
 * If the node refuses it because the account's sequence is not below its
 * own, a transaction of the account signed somewhere else was applied
 * first. This one was not: these bytes left this page once, and the answer
 * to that push is the refusal. It is then signed again ONCE, for a head
 * read anew, with the sequence after the chain's last
 * (`Accounts::getAccount`), and sent; if that is refused the same way, the
 * person is told in a plain sentence. AFTER ANY OTHER REFUSAL NOTHING IS
 * SIGNED AGAIN BY ITSELF (one that says the transaction names a block the
 * chain does not hold among them): the person reads the node's words.
 *
 * THE CLAIM'S CHECKER is the one the account's record holds beside the key
 * (`signer.checker`). A record that gave none: the person reads that the
 * key could not be read, and the node is asked nothing.
 */
export const pushSignedToBlock = async (
    net: { siblingOrigin: (service: string) => string; token: string },
    account: string,
    signer: TxSigner,
    actions: OwnerAction[],
): Promise<void> => {
    const checker = storedChecker(signer.checker);
    if (checker === undefined) throw new Error(keyNotRead(account));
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
        // One reading of the head for this signing; one claim, the key's, so the budget for one signature (where
        // the chain's limit gives none, `sequencedTapos` throws that sentence and no sequence is used).
        const head = await fetchHead();
        const { sequence: _sequence, ...tapos } = sequencedTapos(head, first, 1);
        const transaction = {
            tapos,
            actions: packedActions,
            // (The node's packer reads a claim's 8 bytes as an account number's text.)
            claims: [{ service: accountName(checker), rawData: signer.claimHex }],
        };
        const packed = await postForBytes("/common/pack/Transaction", transaction);
        // (Read back from the bytes the node packed: a header that does not name the head's block is not signed.)
        const { signedHash } = await whatAKeySigns(packed, head);
        const proof = await signer.sign(signedHash);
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

/**
 * `pushSignedToBlock` with the account's owner key, which signs in the vault. `record`: the account's record as the
 * chain has it, read for this action. The claim is the owner key and the checker the record holds beside THE OWNER
 * KEY, not the one beside the key the account's devices sign with.
 */
export const pushAsOwnerToBlock = (
    net: { siblingOrigin: (service: string) => string; token: string },
    account: string,
    keys: AccountKeys,
    record: Pick<ChainRecord, "owner">,
    actions: OwnerAction[],
): Promise<void> =>
    pushSignedToBlock(
        net,
        account,
        {
            checker: record.owner.checker,
            claimHex: keys.owner.key,
            sign: (digest) => keys.signAsOwner(digest),
        },
        actions,
    );

export { hexToBytes };
