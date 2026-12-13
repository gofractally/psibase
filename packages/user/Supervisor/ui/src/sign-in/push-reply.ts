import { readPushRefusal, refusalOfReply, refusalWords } from "@psibase/common-lib";

/**
 * Reads the node's answer to a push that waits for its block
 * (`wait_for=block`; packages/system/Transact/PUSH-LEVELS.md) and throws,
 * in plain words, unless the transaction is in a published block.
 */
export const requireInBlock = async (res: Response): Promise<void> => {
    const text = await res.text();
    // The node refused the transaction (status 500): the service's own
    // words, or the sentence of the node's cause.
    if (res.status === 500) {
        let words: string;
        try {
            words = refusalWords(readPushRefusal(text));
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
        throw new Error(
            reply.outcome === "lost"
                ? "The block with this transaction was not kept by the node. It is not known whether the transaction was applied. Check, then try again."
                : "The node stopped waiting before the transaction was in a block. It is not known whether it was applied. Check, then try again.",
        );
    if (!res.ok || !reply?.outcome) throw new Error(text || `The node answered ${res.status}.`);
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
    if (reply.level !== "block" && reply.level !== "final") throw new Error("The node did not say the transaction is in a block.");
};
