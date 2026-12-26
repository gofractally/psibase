// THE TRANSPORT OF A REQUEST FOR A PROOF (./signed-proofs.ts `AskDeps.ask`): ONE `POST` to the node's `/tx_proof`
// on the `transact` host (packages/system/Transact/PUSH-LEVELS.md, "Asking for the proof"), as the session of who
// is signed in.
//
// The node answers only a signed-in account, and only a sender of the transaction: so the request carries the
// account's token, and WITHOUT A TOKEN NOTHING IS SENT. The token goes in the `Authorization` header and nowhere
// else: no cookie is sent with the request (`credentials: "omit"`), and nothing of it is kept (`cache: "no-store"`).
// The body is the packed request and the answer is asked for packed. What comes back is handed on AS BYTES, read
// by nobody here: whether they are an answer, and what the answer makes of a row, is ./signed-proofs.ts's.
//
// WHAT IS NOT AN ANSWER, in the two words a pass knows:
//   "session"   there is no token, or the node no longer takes it (401, 403). (The node refuses a session it does
//               not take with a status, never with one of the answer's words: an expired session is not read as a
//               transaction that is in no block.)
//   "request"   any other status than 200, a request that could not be made or whose answer could not be read, and
//               an answer longer than `MOST_ANSWER`.
// Either ends the pass (`askProofs`) and writes nothing. NOTHING HERE THROWS, asks twice, or waits to ask again.
//
// THE HOST SENDS THIS ITSELF, for the rows it chose (./signed-proofs.ts `dueRows`). No page and no plugin is given
// a way to send it, or to say which transaction is asked about, in the account's name.
import type { AskFailure } from "./signed-proofs";

/**
 * THE MOST BYTES OF AN ANSWER THAT ARE READ. An answer is a few words, a block's number and id and, at most, one
 * proof: the path over a leaf is at most 528 bytes, and a header and the transaction's subjective data are small.
 * What is longer is no answer of this node's: reading stops there, and the rest is let go.
 */
export const MOST_ANSWER = 64 * 1024;

const PACKED = "application/octet-stream";

/** The answer's bytes, at most `MOST_ANSWER` of them; undefined: there were more. */
const bytesOf = async (reply: Response): Promise<Uint8Array | undefined> => {
    const reader = reply.body?.getReader();
    // (An answer with no body at all is no bytes: the pass reads that as an answer that says nothing.)
    if (!reader) return new Uint8Array(0);
    const parts: Uint8Array[] = [];
    let size = 0;
    for (;;) {
        const { done, value } = await reader.read();
        if (done) break;
        size += value.length;
        if (size > MOST_ANSWER) {
            void reader.cancel().catch(() => undefined);
            return undefined;
        }
        parts.push(value);
    }
    const all = new Uint8Array(size);
    let at = 0;
    for (const part of parts) {
        all.set(part, at);
        at += part.length;
    }
    return all;
};

/**
 * Sends `packed` (one request, ./signed-proofs.ts `packRequest`) to `url` with the account's `token`, and gives the
 * answer's bytes, or why there is none. `ask`: what makes the request (default: `fetch`). NEVER THROWS.
 */
export const askForProof = async (url: string, token: string | undefined, packed: Uint8Array, ask: typeof fetch = fetch): Promise<Uint8Array | AskFailure> => {
    if (!token) return { failed: "session" };
    try {
        const reply = await ask(url, {
            method: "POST",
            headers: { "Content-Type": PACKED, Accept: PACKED, Authorization: `Bearer ${token}` },
            body: packed as BodyInit,
            credentials: "omit",
            cache: "no-store",
        });
        if (reply.status === 401 || reply.status === 403) return { failed: "session" };
        if (reply.status !== 200) return { failed: "request", why: `the node answered with status ${reply.status}` };
        return (await bytesOf(reply)) ?? { failed: "request", why: `the answer is longer than ${MOST_ANSWER} bytes` };
    } catch (e) {
        return { failed: "request", why: String((e as Error)?.message ?? e).slice(0, 200) };
    }
};
