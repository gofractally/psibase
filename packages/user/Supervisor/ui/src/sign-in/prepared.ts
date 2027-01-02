// A TRANSACTION THE NODE SIGNED FOR THIS PAGE TO SEND
// (gofractally/psibase#2512).
//
// The sign-up service signs in hash mode: the transaction expires eight
// seconds after the time of the node's head block, and the chain takes it
// only in a block whose time is before that expiration and at most ten
// seconds before it. So the page sends it AT ONCE: nothing a person does,
// and no other request, stands between the service's answer and the push.
//
// A slow link can still outlast the eight seconds. The node then answers
// with a refusal for the transaction's time, and that answer speaks for the
// request it answers: the page asks the service ONCE more for one signed
// anew and sends that. If that fails too, the visitor is told in a sentence
// of the caller's; the chain's own words are never shown for this.

/**
 * What was thrown holds the chain's words for a transaction refused for its time alone: its time has passed, or lies
 * too far ahead. Such an answer speaks for the request it answers.
 */
export const outOfWindow = (e: unknown): boolean =>
    /transaction has expired|transaction was submitted too early/i.test(e instanceof Error ? e.message : String(e));

/** The push was answered with a refusal for the transaction's time, and so was the second, or the service signed no second. `message` is for the visitor. */
export class OutOfTime extends Error {}

/**
 * Asks for a transaction and sends it at once. Refused for its time: asks
 * and sends once more. `late`: what the visitor reads when the second did
 * no better, or the service would not sign a second.
 * Returns how often it asked (1 or 2). Any other failure is thrown as it is.
 */
export const sendPrepared = async (ask: () => Promise<string>, push: (hex: string) => Promise<void>, late: string): Promise<number> => {
    try {
        await push(await ask());
        return 1;
    } catch (e) {
        if (!outOfWindow(e)) throw e;
        console.info("The transaction was outside its window when it arrived; it is asked for again, once.");
    }
    let hex: string;
    try {
        hex = await ask();
    } catch (e) {
        // (What the service signs for may be used up by the first: a recovery grant is.)
        console.info("The service did not sign again:", e instanceof Error ? e.message : e);
        throw new OutOfTime(late);
    }
    try {
        await push(hex);
    } catch (e) {
        if (outOfWindow(e)) throw new OutOfTime(late);
        throw e;
    }
    return 2;
};
