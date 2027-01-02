// Transactions signed by an account's owner key.
//
// The owner key exists only on the vault's origin, for a moment after a
// passkey prompt. The actions that only it may authorise (changing keys,
// the recovery partner, pausing, freezing) are packed and submitted from
// here, and the vault signs the transaction's digest (gofractally/
// psibase#2334): the key never comes to this page or the supervisor's key
// store.
//
// THE PAGE PACKS THE TRANSACTION ITSELF (gofractally/psibase#3275): the
// header, the actions by their numbers, the claim and the outer record that
// is pushed are written here, with the shared library's packer. The node
// packs an action's own arguments (the auth service's `pack_action`) and
// nothing else: a claim's verifier is never handed to it as text.
// (These two modules of the shared library, from their source: they import nothing. The head and the budget for
// the proofs come from the library's entry `./tapos`, which reads the head with the format library's reader and so
// brings that library to the sign-in pages; beside it, the one module of the refusals' words. The header is this
// package's ../hash-header.ts, which the host's own sender states its header with too and which brings nothing of
// its own. The method's number is this package's ../method-number.ts, which brings the name codec of psio and
// nothing else of it. ./prepared imports nothing.)
//
// ONE LOOP SIGNS AND SENDS (`pushClaimedToBlock`): the head, the header, the signature, the push and the one signing
// anew are written once, here. Two makers hand it their actions and their claim: an owner's actions of the auth
// service (`pushSignedToBlock`, below), and the first transaction of an account that no key record names yet
// (./activation-tx.ts).
import { accountNumber } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import { type Action, type Claim, packSignedTransaction, packTransaction, whatAKeySigns } from "../../../../CommonApi/common/packages/common-lib/src/transaction-bytes";
import { budgetFor, fetchHead } from "@psibase/common-lib/tapos";
import { hashHeader } from "../hash-header";
import { noteResponse, noteSending } from "../host/signed-log";
import { actionMethod } from "../method-number";
import { storedChecker } from "../stored-checker";
import type { ChainRecord } from "./device";
import { requestFailed } from "./failed";
import { hexToBytes } from "./key-format";
import type { AccountKeys } from "./passkey";
import { outOfWindow } from "./prepared";
import { NotKnown, requireInBlock } from "./push-reply";

export const AUTH_SERVICE = "auth-sig";

/** The bytes of hex text; undefined for text that is not whole bytes in hex, and for none. */
export const wholeBytes = (hex: unknown): Uint8Array | undefined => (typeof hex === "string" && /^(?:[0-9a-fA-F]{2})+$/.test(hex) ? hexToBytes(hex) : undefined);

/** An account's number from its name. Throws for what is no account's name: nothing is packed for it. */
export const numberOf = (name: string): bigint => {
    const number = accountNumber(name);
    if (!number) throw new Error(`${name} is not an account's name`);
    return number;
};

/** What the person reads where the key that would sign, or the checker beside it, could not be read whole. */
export const keyNotRead = (account: string) => `The key of ${account} could not be read. Nothing was signed.`;

/** What the person reads where the node refused the transaction for its time alone, and then the one signed anew for its time too. */
const notTakenInTime = "The network turned this down twice because of its timing. Try again.";

export interface OwnerAction {
    method: string;
    /** JSON arguments of the auth service's action. */
    data: unknown;
    /** Defaults to the account itself. */
    sender?: string;
}

/**
 * Posts JSON and gives the answer's bytes: an action's arguments, packed by the service that reads them (its
 * `/pack_action/<method>`). Throws the request's failure in words (./failed.ts).
 */
export const postForBytes = async (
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
     * makes the claim's verifier of it, and where it gives none nothing is signed.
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

/**
 * THE ONE LOOP: signs `actions` (each by its numbers, its arguments
 * packed) for `claim` and submits them. Returns once the transaction has
 * been applied; throws with the network's reason if it was refused.
 * `account` is named in the one sentence of its own (a key that did not
 * sign).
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
 * THE TRANSACTION IS THE CHAIN'S PLAIN KIND, NOT A SEQUENCED ONE
 * (../hash-header.ts states its header): it expires eight seconds after
 * the time of the head it is signed for, and the chain takes it only in a
 * block whose time is before that and at most ten seconds before it. It
 * carries no sequence: the account's is not read, not used and not moved
 * here, the chain is not asked for it, and no sequence is remembered from
 * one signing to the next. A transaction signed here is not held to the
 * sequence the account's sequenced transactions move. This computer's
 * clock is not read for it.
 *
 * If the node refuses the push FOR ITS TIME ALONE (./prepared.ts
 * `outOfWindow`, the one rule for that), it is signed again ONCE, as a
 * new signing: a head read anew, the transaction packed anew for it,
 * signed and sent. THAT REFUSAL SPEAKS FOR THE REQUEST IT ANSWERS, and
 * says nothing of an earlier arrival of the same bytes
 * (../host/publish-roots-doors.ts `pushSaid` says the same of the
 * package's other sender that signs). What this function does: each
 * signing is pushed by one request; nothing of the account is read
 * between the refusal and the second signing; the second signing is of
 * the same actions, by the same key; and where the head read anew is the
 * head read before, it is of the same transaction. If that one is
 * refused for its time too, the person reads one sentence
 * (`notTakenInTime`).
 * AFTER ANY OTHER REFUSAL NOTHING IS SIGNED AGAIN BY ITSELF (one that says
 * the transaction names a block the chain does not hold among them), and
 * nothing after an answer that says the outcome is not known: the person
 * reads the node's words. AFTER A PUSH WHOSE ANSWER DOES NOT COME (the
 * request fails as a request) nothing is signed again either: the person
 * reads the request's own failure, and those bytes may have reached the
 * node.
 *
 * WHAT IS THROWN SAYS WHICH OF THE TWO IT WAS, for a caller that goes on
 * by it (./push-reply.ts `NotKnown`): a push whose answer does not come,
 * and an answer that does not say what became of the transaction, are
 * thrown as `NotKnown`. A refusal, the sentence for its time twice, and
 * every failure before the push are not: a refusal speaks for the request
 * it answers, and before the push nothing left. The words are the same
 * either way.
 *
 * THE CLAIM IS THE CALLER'S, whole: its checker's 32 bytes and the key's
 * bytes go into the transaction as they are handed in, and the same ones
 * into the second signing after a refusal for the time. Nothing is read
 * anew for the claim between the two.
 *
 * A signature that is not whole bytes in hex: nothing is pushed.
 */
export const pushClaimedToBlock = async (
    net: { siblingOrigin: (service: string) => string },
    account: string,
    claim: Claim,
    actions: Action[],
    sign: TxSigner["sign"],
): Promise<void> => {
    for (let signing = 0; ; ++signing) {
        // One reading of the head for this signing; one claim, the key's, so the budget for one signature (where
        // the chain's limit gives none, `budgetFor` throws the library's sentence and nothing is signed).
        const head = await fetchHead();
        const packed = packTransaction({ tapos: hashHeader(head, budgetFor(head, 1)), actions, claims: [claim] });
        // (Read back from the bytes this page packed: a header that does not name the head's block is not signed.)
        const { signedHash } = await whatAKeySigns(packed, head);
        const proof = wholeBytes(await sign(signedHash));
        if (proof === undefined) throw new Error(`The key of ${account} did not sign. Nothing was sent.`);
        const signed = packSignedTransaction(packed, [proof]);
        const sent = noteSending(signed, { path: "owner" }, net.siblingOrigin("transact"));
        let res: Response;
        try {
            res = await fetch(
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
        } catch (e) {
            // (The request failed as a request, in its own words: its bytes may have reached the node.)
            throw new NotKnown(e instanceof Error ? e.message : String(e));
        }
        noteResponse(sent, res);
        try {
            await requireInBlock(res);
            return;
        } catch (e) {
            // Refused for its time alone: one more signing, for a head read anew. Any other refusal is the person's to read.
            if (!outOfWindow(e)) throw e;
            if (signing > 0) throw new Error(notTakenInTime);
        }
    }
};

/**
 * Signs `actions` of the auth service as `account` and submits them, by
 * the one loop (`pushClaimedToBlock`: the order, the header, the one
 * signing anew and what is thrown are said there). Returns once the
 * transaction has been applied; throws with the network's reason if it
 * was refused.
 *
 * THE CLAIM'S CHECKER is the one the account's record holds beside the key
 * (`signer.checker`). A record that gave none: the person reads that the
 * key could not be read, and the node is asked nothing. It is the one read
 * for the action, also for the second signing after a refusal for the
 * time: the record is not read anew between the two, and if the
 * account's keys changed meanwhile the node refuses the claim and the
 * person reads that. ITS 32 BYTES GO INTO THE CLAIM AS THEY ARE: what
 * `storedChecker` gave is the claim's verifier, with nothing made of it
 * and never by way of a name.
 *
 * WHAT IS NOT WHOLE IS NOT PACKED. A key that is not whole bytes in hex:
 * the same sentence as for no checker, and the node is asked nothing. A
 * name that is no account's, a method that is none: refused before the
 * node is asked anything.
 */
export const pushSignedToBlock = async (
    net: { siblingOrigin: (service: string) => string; token: string },
    account: string,
    signer: TxSigner,
    actions: OwnerAction[],
): Promise<void> => {
    const checker = storedChecker(signer.checker);
    const key = wholeBytes(signer.claimHex);
    if (checker === undefined || key === undefined) throw new Error(keyNotRead(account));
    // The numbers the chain reads, all of them before the node is asked anything.
    const service = numberOf(AUTH_SERVICE);
    const numbered = actions.map((action) => ({ sender: numberOf(action.sender ?? account), service, method: actionMethod(action.method) }));
    // (The node packs each action's own arguments, as the auth service reads them; nothing else.)
    const packedActions = await Promise.all(
        actions.map(async (action, i) => ({
            ...numbered[i],
            rawData: await postForBytes(`${net.siblingOrigin(AUTH_SERVICE)}/pack_action/${action.method}`, action.data, net.token),
        })),
    );
    await pushClaimedToBlock(net, account, { verifier: checker, rawData: key }, packedActions, (digest) => signer.sign(digest));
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
