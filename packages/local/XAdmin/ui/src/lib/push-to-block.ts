// ONE TRANSACTION PUSHED AND WAITED FOR UNTIL IT IS IN A BLOCK
// (`wait_for=block`: packages/system/Transact/PUSH-LEVELS.md), and what the
// node's answer says. Nothing here reads `window`: the page gives its
// `fetch` (src/lib/chain-endpoints.ts), a test gives its own
// (test/boot-run.test.mjs).
import { failedResponse, readRefusal, refusalOfReply, refusalWords } from "../../../../../user/CommonApi/common/packages/common-lib/src/refusal.ts";

import { type TransactionTrace, refusedTrace } from "./action-stack.ts";

type Fetch = (input: string, init: RequestInit) => Promise<Response>;

/**
 * The trace as block production saw it, with `error` set, in plain words,
 * when the transaction is not in a block; for one the node refused, no
 * trace, the words, and the action it named (`refused`). Any other answer
 * that is not ok is a failure with that answer's own words; no answer at
 * all is `fetch`'s own error.
 */
export const pushToBlock = async (ask: Fetch, url: string, buffer: ArrayBufferLike | Uint8Array): Promise<TransactionTrace> => {
    const answer = await ask(url, {
        method: "POST",
        headers: {
            "Content-Type": "application/octet-stream",
            Accept: "application/json",
        },
        body: buffer as BodyInit,
    });
    // THE NODE REFUSED IT (status 500): who refused, which top-level
    // action, and the words (common-lib refusal.ts). There is no
    // trace of a refused transaction; the step shown is that action.
    if (answer.status === 500) {
        const body = await answer.text();
        try {
            const refusal = readRefusal(body);
            return refusedTrace(refusal, refusalWords(refusal));
        } catch (e) {
            throw new Error(`The node refused the transaction, and its answer could not be read: ${(e as Error).message}`);
        }
    }
    if (!answer.ok) {
        // Any other answer that is not ok (the node's 408 for a request not
        // whole in time, its 413 for a body too large, something in
        // between): its own words, as a failure of this transaction.
        const { words } = await failedResponse(answer);
        return refusedTrace({}, words || `The node answered ${answer.status}.`);
    }
    const reply = (await answer.json()) as {
        outcome: string;
        trace?: TransactionTrace | null;
        error?: string | null;
        refusal?: unknown;
    };
    // A FAILED TRIAL (status 200): the reply holds the same object as
    // a 500's body. The trace, where the node sent one, is kept with
    // it; the step shown is the action the refusal names.
    const refusal = reply.outcome === "ok" ? undefined : refusalOfReply(reply);
    if (refusal) return { ...refusedTrace(refusal, refusalWords(refusal)), actionTraces: reply.trace?.actionTraces ?? [] };
    return {
        ...(reply.trace ?? { actionTraces: [] }),
        error: reply.outcome === "ok" ? undefined : reply.error || "The transaction was not applied.",
    };
};
