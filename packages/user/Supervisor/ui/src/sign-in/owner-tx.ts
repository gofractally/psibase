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
// (These two modules of the shared library, from their source: they import nothing. The header and the head come
// from the library's entry `./tapos`, which reads the head with the format library's reader and so brings that
// library to the sign-in pages; beside it, the one module of the refusals' words. The method's number is this
// package's ../method-number.ts, which brings the name codec of psio and nothing else of it. The account's last
// sequence is asked by a query prepared when the page is built, ../generated/accounts/tx-sequence.pql, which brings
// the small run time of prepared queries and none of the compiler; ../host/door imports nothing.)
// (../generated/** is not in the checkout: `yarn queries` makes it (../../prepare-queries.mjs), and `yarn test`, `yarn typecheck` and `yarn build` run that first.)
import { accountNumber } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import { packSignedTransaction, packTransaction, whatAKeySigns } from "../../../../CommonApi/common/packages/common-lib/src/transaction-bytes";
import { fetchHead, isSequenceRefusal, raiseSequence, sequencedTapos, signedElsewhereText } from "@psibase/common-lib/tapos";
import { txSequenceQuery } from "../generated/accounts/tx-sequence.pql";
import { PQL } from "../host/door";
import { noteResponse, noteSending } from "../host/signed-log";
import { actionMethod } from "../method-number";
import { storedChecker } from "../stored-checker";
import type { ChainRecord } from "./device";
import { requestFailed } from "./failed";
import { hexToBytes } from "./key-format";
import type { AccountKeys } from "./passkey";
import { requireInBlock } from "./push-reply";

const AUTH_SERVICE = "auth-sig";

/** The bytes of hex text; undefined for text that is not whole bytes in hex, and for none. */
const wholeBytes = (hex: unknown): Uint8Array | undefined => (typeof hex === "string" && /^(?:[0-9a-fA-F]{2})+$/.test(hex) ? hexToBytes(hex) : undefined);

/** An account's number from its name. Throws for what is no account's name: nothing is packed for it. */
const numberOf = (name: string): bigint => {
    const number = accountNumber(name);
    if (!number) throw new Error(`${name} is not an account's name`);
    return number;
};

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
 * The chain's last sequence of `account` (`Accounts::getAccount(account).txSequence`); undefined if it cannot be read.
 *
 * ONE PREPARED QUERY at the accounts service's `/pql` (../queries/accounts/tx-sequence.graphql), past every cache,
 * with the token of who asks. UNDEFINED, and nothing more is made of it, for every end that is no number: a name
 * that is no account's (the service answers that there is none), an answer that failed, a refusal, a query prepared
 * for other definitions than the service has, a field that failed, bytes that are no answer, and a request that did
 * not reach the node.
 */
export const chainSequence = async (net: { siblingOrigin: (service: string) => string; token: string }, account: string): Promise<number | undefined> => {
    try {
        const res = await fetch(`${net.siblingOrigin("accounts")}/pql`, {
            method: "POST",
            headers: { "Content-Type": PQL, ...(net.token ? { Authorization: `Bearer ${net.token}` } : {}) },
            body: txSequenceQuery.request({ name: new TextEncoder().encode(account) }) as BodyInit,
            cache: "no-store",
        });
        if (!res.ok) return undefined;
        const read = txSequenceQuery.read(new Uint8Array(await res.arrayBuffer()));
        const last = read.kind === "data" && read.errors.length === 0 ? read.data?.getAccount?.txSequence : undefined;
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
 * key could not be read, and the node is asked nothing. It is the one read
 * for the action, also for the second signing after a refusal for the
 * sequence: the record is not read anew between the two, and if the
 * account's keys changed meanwhile the node refuses the claim and the
 * person reads that. ITS 32 BYTES GO INTO THE CLAIM AS THEY ARE: what
 * `storedChecker` gave is the claim's verifier, with nothing made of it
 * and never by way of a name.
 *
 * WHAT IS NOT WHOLE IS NOT PACKED. A key that is not whole bytes in hex:
 * the same sentence as for no checker, and the node is asked nothing. A
 * name that is no account's, a method that is none: refused before the
 * node is asked anything. A signature that is not whole bytes in hex:
 * nothing is pushed.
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
    const claims = [{ verifier: checker, rawData: key }];
    // The numbers the chain reads, all of them before the node is asked anything. The account the sequence is of:
    // the sender of the first action, by its name.
    const first = actions[0].sender ?? account;
    const service = numberOf(AUTH_SERVICE);
    const numbered = actions.map((action) => ({ sender: numberOf(action.sender ?? account), service, method: actionMethod(action.method) }));
    // (The node packs each action's own arguments, as the auth service reads them; nothing else.)
    const packedActions = await Promise.all(
        actions.map(async (action, i) => ({
            ...numbered[i],
            rawData: await postForBytes(`${net.siblingOrigin(AUTH_SERVICE)}/pack_action/${action.method}`, action.data, net.token),
        })),
    );
    for (let signing = 0; ; ++signing) {
        // One reading of the head for this signing; one claim, the key's, so the budget for one signature (where
        // the chain's limit gives none, `sequencedTapos` throws that sentence and no sequence is used).
        const head = await fetchHead();
        const { sequence, flags, refBlockIndex, claimBudget } = sequencedTapos(head, first, 1);
        // (A sequenced transaction's header carries its sequence where another's carries the time it expires.)
        const packed = packTransaction({ tapos: { expiration: BigInt(sequence), flags, refBlockIndex, claimBudget }, actions: packedActions, claims });
        // (Read back from the bytes this page packed: a header that does not name the head's block is not signed.)
        const { signedHash } = await whatAKeySigns(packed, head);
        const proof = wholeBytes(await signer.sign(signedHash));
        if (proof === undefined) throw new Error(`The key of ${account} did not sign. Nothing was sent.`);
        const signed = packSignedTransaction(packed, [proof]);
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
