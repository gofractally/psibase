// FINISHING THE HAND-OVER AT THE RETURN (pages/handover-page.tsx): the page gives the node the block that came back,
// as it came, with the request's value; the node checks it against what the admin consented to at the Take press,
// writes the transaction itself and signs it (x-admin, POST /handover/complete); the page PUSHES THE BYTES IT IS
// GIVEN, and nothing else, and waits until they are in a block. The page builds nothing and signs nothing here.
//
// What can go wrong is one of two things for the person: the admin's consent is no longer good (it lasts ten
// minutes and is good for one signature), or something was refused, in words. Either way the page offers ONE press,
// "Hand over", which takes the admin's touch again and finishes with the keys already here ([`beginAgain`]). The
// touch is the admin's passkey touched or, on a node whose admin is a secret key, the key asked for
// (lib/vault-touch.ts): which it is, is the page's to know, and nothing here differs by it.
//
// Nothing here reads `window`: the page gives its `fetch`, its push and its touch (test/handover-finish.test.mjs
// gives its own).
import { BEGIN_PATH, COMPLETE_PATH, FINISH_PATH, forgetHandover } from "./handover-return.ts";

export type Finished =
    | { is: "done" }
    /** The admin's consent ran out or was used: one press takes it again. */
    | { is: "lapsed" }
    | { is: "failed"; words: string };

type Post = (path: string, body: unknown) => Promise<Response>;
/** Pushes one signed transaction and waits for its block: the trace, with `error` in words if it is in none. */
type Push = (transaction: Uint8Array) => Promise<{ error?: string }>;

const fromBase64Url = (text: string): Uint8Array => {
    const plain = text.replace(/-/g, "+").replace(/_/g, "/");
    return Uint8Array.from(atob(plain), (c) => c.charCodeAt(0));
};

const wordsOf = async (reply: Response): Promise<string> => {
    const said = await reply.json().catch(() => undefined);
    return typeof said?.error === "string" && said.error !== "" ? said.error : `The node refused the request (${reply.status}).`;
};

/**
 * Whether the account is ALREADY on exactly the keys that came back, as the chain says (lib/producer-account.ts,
 * `keysAreOnChain`). A hand-over can be done although the page was told otherwise: its transaction was applied and
 * the answer was lost, or the tab was loaded again after it. Asked before the page says the hand-over failed, and
 * before it takes the admin's touch again: where the chain has the keys, the hand-over is done, and nothing more is
 * signed or sent. Where the chain cannot be asked, nothing is assumed.
 */
type Already = () => Promise<boolean>;
const isDone = async (how: { post: Post; state: string; already?: Already }): Promise<boolean> => {
    if (!how.already) return false;
    if (!(await how.already().catch(() => false))) return false;
    // (No request for the keys is out any more.)
    await how.post(FINISH_PATH, { state: how.state }).catch(() => undefined);
    return true;
};

const once = async (how: { post: Post; push: Push; state: string; block: unknown }): Promise<Finished> => {
    let reply: Response;
    try {
        reply = await how.post(COMPLETE_PATH, { state: how.state, block: how.block });
    } catch (e) {
        return { is: "failed", words: e instanceof Error ? e.message : String(e) };
    }
    // (410: no request for these keys is waiting any more, or the node's vault holds no consent for it.)
    if (reply.status === 410) return { is: "lapsed" };
    if (!reply.ok) return { is: "failed", words: await wordsOf(reply) };
    let transaction: Uint8Array;
    try {
        const said = (await reply.json()) as { transaction?: unknown };
        if (typeof said.transaction !== "string" || !/^[A-Za-z0-9_-]+$/.test(said.transaction)) throw new Error("no transaction");
        transaction = fromBase64Url(said.transaction);
    } catch {
        return { is: "failed", words: "The node's answer was not a transaction." };
    }
    try {
        // THE BYTES THE NODE GAVE, AS THEY ARE.
        const trace = await how.push(transaction);
        if (trace.error) return { is: "failed", words: trace.error };
    } catch (e) {
        return { is: "failed", words: e instanceof Error ? e.message : String(e) };
    }
    // (No request for the keys is out any more.)
    await how.post(FINISH_PATH, { state: how.state }).catch(() => undefined);
    return { is: "done" };
};

/**
 * Hands the node `block` (the text of the block as it came back, read as JSON) for the request `state`, pushes what
 * the node signed, and ends the request. `block` is passed on untouched: what the node takes is the node's to say.
 * Whatever did not end as done is held against the chain first (`already`).
 */
export const completeHandover = async (how: { post: Post; push: Push; state: string; block: unknown; already?: Already }): Promise<Finished> => {
    const finished = await once(how);
    if (finished.is !== "done" && (await isDone(how))) return { is: "done" };
    return finished;
};

/**
 * THE ONE PRESS, "Hand over": the admin's touch is taken again (`touch`: their passkey touched, or their secret key
 * asked for; a test node asks for none and gives `undefined`), the node is given the touch for the SAME request and
 * account (the proof that came back names that request), and the hand-over is finished with the keys already here.
 * The touch goes to the node and is kept nowhere.
 */
export const beginAgain = async (how: {
    post: Post;
    push: Push;
    state: string;
    account: string;
    block: unknown;
    touch: () => Promise<{ nonce: string; box: string } | undefined>;
    already?: Already;
}): Promise<Finished> => {
    // (Done since the button was offered: no touch, nothing signed, nothing sent.)
    if (await isDone(how)) return { is: "done" };
    const touch = await how.touch();
    let reply: Response;
    try {
        reply = await how.post(BEGIN_PATH, { account: how.account, state: how.state, ...(touch ? { touch } : {}) });
    } catch (e) {
        return { is: "failed", words: e instanceof Error ? e.message : String(e) };
    }
    if (!reply.ok) return { is: "failed", words: await wordsOf(reply) };
    return completeHandover(how);
};

/**
 * "CANCEL", on the page that offers the one press: the tab keeps nothing of the hand-over any more (the keys that
 * came back, a request), and the node is told the request is over, so that the link that began it offers nothing.
 * Nothing was sent to the chain by it; the account is as it was.
 */
export const cancelHandover = async (how: { post: Post; store: Pick<Storage, "getItem" | "setItem" | "removeItem">; state: string }): Promise<void> => {
    forgetHandover(how.store);
    await how.post(FINISH_PATH, { state: how.state }).catch(() => undefined);
};
