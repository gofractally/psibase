import { readRefusal, refusalOfReply, refusalWords } from "@psibase/common-lib";

/**
 * A push after which IT IS NOT KNOWN WHETHER THE TRANSACTION IS APPLIED: its bytes left for the node, or may have,
 * and nothing that came back says it is in no block. From `requireInBlock`: the node stopped waiting, or did not keep
 * the block; it took the transaction and named no block; or what came back is no answer of the node's to the push
 * (a status that is neither the node's refusal, 500, nor one of the 400s, or a 200 with no outcome). The pages' own
 * signing throws it for a push whose answer never came (./owner-tx.ts `pushClaimedToBlock`). EVERY OTHER failure
 * of `requireInBlock` is a no to the request it answers: a refusal, a transaction that failed where the node first
 * ran it or where it was applied, one that expired, a request that was not taken. The words are a plain failure's:
 * whoever only shows them reads nothing of this.
 */
export class NotKnown extends Error {}

/**
 * Reads the node's answer to a push that waits for its block
 * (`wait_for=block`; packages/system/Transact/PUSH-LEVELS.md) and throws,
 * in plain words, unless the transaction is in a published block:
 * `NotKnown` where the answer does not say what became of it.
 */
export const requireInBlock = async (res: Response): Promise<void> => {
    const text = await res.text();
    // The node refused the transaction (status 500): the service's own
    // words, or the node's (`refusalWords`).
    if (res.status === 500) {
        let words: string;
        try {
            words = refusalWords(readRefusal(text));
        } catch (e) {
            words = `The node refused the transaction, and its answer could not be read: ${(e as Error).message}`;
        }
        throw new Error(words);
    }
    let reply: { level?: string; outcome?: string; error?: string | null; refusal?: unknown } | undefined;
    try {
        reply = JSON.parse(text);
    } catch {
        reply = undefined;
    }
    // The node itself ended the wait (503): the transaction may still be applied.
    if (reply?.outcome === "lost" || reply?.outcome === "wait_ended")
        throw new NotKnown(
            reply.outcome === "lost"
                ? "The block with this transaction was not kept by the node. It is not known whether the transaction was applied. Check, then try again."
                : "The node stopped waiting before the transaction was in a block. It is not known whether it was applied. Check, then try again.",
        );
    if (!res.ok || !reply?.outcome) {
        const words = text || `The node answered ${res.status}.`;
        // (One of the 400s is a no to the request itself: nothing of it was taken. Any other status here, and a 200
        // that names no outcome, is not the node's answer to the push.)
        throw res.status >= 400 && res.status < 500 ? new Error(words) : new NotKnown(words);
    }
    if (reply.outcome !== "ok") {
        // A failed trial (status 200): the reply holds the same object as
        // a 500's body, read by the same reader.
        let refusal;
        try {
            refusal = refusalOfReply(reply);
        } catch {
            refusal = undefined;
        }
        throw new Error(refusal ? refusalWords(refusal) : reply.error || "The transaction was not applied.");
    }
    if (reply.level !== "block" && reply.level !== "final") throw new NotKnown("The node did not say the transaction is in a block.");
};
