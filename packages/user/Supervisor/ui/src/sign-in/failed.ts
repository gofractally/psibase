// What a request of the sign-in pages that failed said, in plain words. A
// run of `serve` that failed is answered by the node with status 500 and
// the refusal as JSON (doc/consensus/host-api.md, section 16), or by an
// older node with the words as text; a service's own error keeps its own
// status and body. One reader takes them all (common-lib refusal.ts).
// (The file alone, not the library: this is loaded where there is no page.)
import { failedAnswer } from "../../../../CommonApi/common/packages/common-lib/src/refusal";

/**
 * Of the sign-up service's routes (account.ts): the service's own
 * `{"error": words}` first, whatever the status; then a refusal's words;
 * else a plain line.
 */
export const signupFailed = (status: number, text: string): string => {
    let own: unknown;
    try {
        own = (JSON.parse(text) as { error?: unknown } | null)?.error;
    } catch {
        own = undefined;
    }
    if (typeof own === "string" && own) return own;
    const said = failedAnswer(status, text);
    return said.refusal && !said.words.includes("<") ? said.words : "Something went wrong. Try again.";
};

/** Of a request that packs or reads for a transaction (owner-tx.ts): the words, or that it was refused. */
export const requestFailed = (status: number, text: string): string => failedAnswer(status, text).words || "The network refused the request.";
