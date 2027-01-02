// THE REFUSAL (doc/consensus/host-api.md, section 16;
// packages/system/Transact/PUSH-LEVELS.md, "The refusal object"): one
// object,
//
//   { cause: "service" | "node",
//     error: { trxId, actionIndex, service, method, bytes },
//     text }
//
// It is the whole body of ANY request answered with status 500 because
// the run that was to answer it failed, and the member `refusal` of a
// PushReply (status 200) whose trial failed:
// - a PUSH RTransact refused, written by RTransact: the transaction's id
//   and, where an action failed, which;
// - a RUN OF `serve` THAT FAILED, written by the node (psinode-http,
//   `serve_refusal`), for every query to every service (REST, GraphQL and
//   pql, a site's own answers) and for Transact's own refusals inside the
//   push request (an expiry, an authorization, a sender that does not
//   exist): the node knows no transaction, so `trxId` is the EMPTY string
//   (here: no bytes; absent and null are read the same) and no action is
//   named.
// ONE reader for all of them: `readRefusal` (a body, or the object
// itself), `refusalOfReply` for the member, and for a caller that has a
// failed answer of any status in hand, `failedAnswer` and
// `failedResponse`.
//
// `cause` says who refused: a service (its own abort), or the node (time,
// stack, memory, a trap...). `error` is the statement of what was running:
// the transaction's id, and the top-level action that failed (its index,
// service and method; all three null or absent for a failure outside an
// action: authorization, expiry, a duplicate, any query; also when the
// node kept no calls, when a signature check failed, and for a held push
// refused by the first check). `method` is the lower-case text of the
// method's number ("newaccount"): shown as given. `bytes` are the
// service's abort bytes as they are; for the node's cause FOUR bytes, the
// node's cause code as a u32, low byte first. `text`: for a service the
// bytes as UTF-8 (plain text is the bare words: no service name before
// them, no index byte); for the node its own words, or the cause's name.
//
// A node or tester that does not build the object answers a failed run
// with the words as text, and a 500 whose body is not JSON is read as that
// refusal (cause service, no id, no action, the words): this reader is
// tolerant of both on purpose. `readRefusal` is the one place both are
// taken.
//
// NOT A REFUSAL: an error a service answers ITSELF, with a status and a
// body of its own (a 401 "sign-in required", a sign-up's
// `{"error": ..., "code": ...}` with 403, 404 or 410). The node changes
// nothing of those; `failedAnswer` gives their body back as it is.
//
// THE BYTES ARE HEX ONLY IN THAT JSON. `readRefusal` is the one place
// they are decoded; from here on `trxId` and `bytes` are bytes.
//
// This file imports nothing, so that any page can take it alone.

export type Refusal = {
    cause: "service" | "node";
    /** The transaction's id: 32 bytes; NONE (length 0) when the node knew no transaction. */
    trxId: Uint8Array;
    /** The top-level action that failed; absent for a failure outside an action. */
    actionIndex?: number;
    service?: string;
    method?: string;
    /** The abort bytes of the failing action, or the node's cause code (a u32, low byte first). */
    bytes: Uint8Array;
    /** The service's own words; for the node's cause the node's words, or its cause's name. */
    text: string;
};

/**
 * The node's fixed causes (doc/consensus/host-api.json, `causes`), each in a
 * sentence for a person: what is shown where the node gave no words of its
 * own (`refusalWords`).
 */
export const NODE_CAUSES: Readonly<Record<number, { name: string; words: string }>> = Object.freeze({
    1: { name: "timeout", words: "The transaction took too long to run." },
    2: { name: "stack", words: "The transaction's calls went too deep." },
    3: { name: "trap", words: "A service the transaction ran stopped on a fault of its own code." },
    4: { name: "memory", words: "A service the transaction ran needed more memory than a service is given." },
    5: { name: "storage", words: "The network has no room to store what the transaction writes." },
    6: { name: "gas", words: "An index service ran out of gas." },
    7: { name: "refused", words: "A service the transaction ran did something it is not allowed to do there." },
    8: { name: "argument", words: "A service the transaction ran asked the node for something with an argument the node refuses." },
    9: { name: "alloc", words: "A service the transaction ran could not take the bytes it was given." },
    10: { name: "code", words: "The transaction calls a service that has no code, or an entry its code does not have." },
    11: { name: "limit", words: "The transaction went over a limit of the network." },
    12: { name: "node", words: "This node failed while it ran the transaction. Another node may apply it: try again." },
});

const fromHex = (hex: unknown, what: string): Uint8Array => {
    if (typeof hex !== "string" || hex.length % 2 !== 0 || !/^[0-9a-fA-F]*$/.test(hex)) throw new Error(`a refusal's ${what} is not hex`);
    const bytes = new Uint8Array(hex.length / 2);
    for (let i = 0; i < bytes.length; i++) bytes[i] = parseInt(hex.slice(2 * i, 2 * i + 2), 16);
    return bytes;
};

const absent = (value: unknown) => value === undefined || value === null;

/** How much of a body that is words is shown. */
export const REFUSAL_WORDS_SHOWN = 500;

/**
 * Reads a refusal: the body of a push answered with status 500 (its text
 * or its bytes), or the object itself (a PushReply's `refusal`). Members
 * that do not apply may be absent or null; hex in either case. A body that
 * is not JSON is the node's words for a failed `serve` run (see above): a
 * service's refusal with no id and no action, whose text is the words,
 * trimmed, at most `REFUSAL_WORDS_SHOWN` characters of them. Throws,
 * saying what is wrong, for an empty body and for JSON that is not the
 * object.
 */
export const readRefusal = (body: string | Uint8Array | object): Refusal => {
    let said: any = body;
    if (typeof body === "string" || body instanceof Uint8Array) {
        const words = (typeof body === "string" ? body : new TextDecoder().decode(body)).trim();
        if (words === "") throw new Error("a refusal is empty");
        try {
            said = JSON.parse(words);
        } catch {
            return { cause: "service", trxId: new Uint8Array(0), bytes: new TextEncoder().encode(words), text: Array.from(words).slice(0, REFUSAL_WORDS_SHOWN).join("") };
        }
    }
    if (typeof said !== "object" || said === null) throw new Error("a refusal is not an object");
    if (said.cause !== "service" && said.cause !== "node") throw new Error("a refusal names no cause");
    if (typeof said.text !== "string") throw new Error("a refusal has no text");
    const error = said.error;
    if (typeof error !== "object" || error === null) throw new Error("a refusal has no error");
    const refusal: Refusal = {
        cause: said.cause,
        trxId: absent(error.trxId) ? new Uint8Array(0) : fromHex(error.trxId, "transaction id"),
        bytes: fromHex(error.bytes, "bytes"),
        text: said.text,
    };
    if (!absent(error.actionIndex)) {
        if (!Number.isSafeInteger(error.actionIndex) || error.actionIndex < 0) throw new Error("a refusal's action index is not a number");
        refusal.actionIndex = error.actionIndex;
    }
    for (const name of ["service", "method"] as const) {
        if (absent(error[name])) continue;
        if (typeof error[name] !== "string") throw new Error(`a refusal's ${name} is not a name`);
        refusal[name] = error[name];
    }
    return refusal;
};

/**
 * The refusal of a PushReply whose trial failed (its member `refusal`);
 * undefined when the reply has none (absent or null: the trial passed, or
 * the failure came later, in a block). Throws like `readRefusal`.
 */
export const refusalOfReply = (reply: { refusal?: unknown } | null | undefined): Refusal | undefined => {
    if (absent(reply?.refusal)) return undefined;
    // The member is the object; words are a form of a 500's body only.
    if (typeof reply!.refusal !== "object") throw new Error("a failed trial's refusal is not an object");
    return readRefusal(reply!.refusal as object);
};

/**
 * The node's code of a refusal whose cause is the node; undefined for a
 * service's. A u32, low byte first: four bytes (section 16).
 */
export const nodeCauseOf = (refusal: Refusal): number | undefined => {
    if (refusal.cause !== "node" || refusal.bytes.length !== 4) return undefined;
    return refusal.bytes.reduceRight((code, byte) => code * 256 + byte, 0);
};

/**
 * What a person is shown. A service's refusal: its own words, as they are.
 * The node's: the node's own words where it gave any; else this page's
 * sentence for its code; else that it could not be run. The bare NAME of
 * the cause ("timeout": what section 16 has the node write where it kept
 * no words) is not words of its own: the sentence is shown for it. (The
 * sentences speak of a transaction: a query's refusal comes with the
 * node's words.)
 */
export const refusalWords = (refusal: Refusal): string => {
    if (refusal.cause === "node") {
        const code = nodeCauseOf(refusal);
        const known = code === undefined ? undefined : NODE_CAUSES[code];
        const said = refusal.text.trim();
        if (said && said !== known?.name) return refusal.text;
        return known ? known.words : "The node could not run the transaction.";
    }
    if (refusal.text) return refusal.text;
    // A typed error that is not text (not alternative 0): the service's
    // schema is needed to say more.
    return refusal.service && refusal.method ? `${refusal.service} refused ${refusal.method}.` : "The transaction was refused.";
};

/** Which step failed, for a caller that wants to say: `action 2 (tokens::credit)`. Undefined when no action is named. */
export const refusalStep = (refusal: Refusal): string | undefined =>
    refusal.actionIndex === undefined ? undefined : `action ${refusal.actionIndex + 1}${refusal.service && refusal.method ? ` (${refusal.service}::${refusal.method})` : ""}`;

/**
 * The refusal of a request that was answered with status 500, else
 * undefined (any other status is not a refusal). Throws like `readRefusal`
 * when a 500's body is empty or is JSON of another form.
 */
export const refusalOfResponse = async (response: Response): Promise<Refusal | undefined> =>
    response.status === 500 ? readRefusal(new Uint8Array(await response.arrayBuffer())) : undefined;

/** What a failed answer said: the words for a person, and the refusal where the answer was one. */
export type FailedAnswer = { words: string; refusal?: Refusal };

/**
 * A FAILED ANSWER'S WORDS, for every caller that shows or matches them: of
 * a query, a REST call, a push. `status` and `body` are the answer's.
 * - Status 500 and the refusal (the object, or words that are not JSON):
 *   `refusalWords` of it, and the refusal itself.
 * - Anything else (another status: a service's own error; a 500 whose
 *   body is empty or is JSON of another form): the body as it is, trimmed,
 *   and no refusal. A caller that knows the service's own error form
 *   reads it from the body as before.
 */
export const failedAnswer = (status: number, body: string | Uint8Array): FailedAnswer => {
    const words = (typeof body === "string" ? body : new TextDecoder().decode(body)).trim();
    if (status !== 500) return { words };
    try {
        const refusal = readRefusal(words);
        return { words: refusalWords(refusal), refusal };
    } catch {
        return { words };
    }
};

/**
 * THE REFUSALS A SIGNER MEETS (doc/consensus/claims.md), told apart by their words, wherever the words stand in
 * what a plugin or a page hands on. AFTER ANY OF THEM NOTHING IS SIGNED AGAIN BY ITSELF: none says that this
 * transaction's sequence was used (read by the Rust library's `refused_sequence_last`, which the Supervisor's maker
 * of transactions asks) or that the transaction was refused for its time alone (`outOfWindow` of the Supervisor's
 * sign-in pages), the refusals a signer answers by signing once more.
 * - "names-no-block": the header's index names no block the chain holds. ONE wording, the nodes' and the
 *   Transact services' alike. It does not say that another block than the signed one is there.
 * - "limit-covers-no-signature": the chain's limit for proofs does not cover the checks of the transaction's
 *   signatures. A signer says so itself where the budget cannot be stated (tapos.ts `budgetFor`): it never
 *   signs with a budget of 0 in its place.
 * - "sign-in-names-a-block": `/login` answered 400: a sign-in names no block (its index is 0).
 */
export type SignersRefusal = "names-no-block" | "limit-covers-no-signature" | "sign-in-names-a-block";

/** The words of "limit-covers-no-signature" for that many signatures, as every signer says them. */
export const limitDoesNotCover = (signatures: number): string =>
    `the chain's limit for proofs does not cover ${signatures === 1 ? "one signature" : `${signatures} signatures`}`;

export const signersRefusal = (words: string): SignersRefusal | undefined => {
    if (words.includes("the transaction names a block this chain does not hold")) return "names-no-block";
    if (words.includes("the chain's limit for proofs does not cover ")) return "limit-covers-no-signature";
    if (words.includes("Login transaction must name no block")) return "sign-in-names-a-block";
    return undefined;
};

/** `failedAnswer` of a response that is not ok (its body is read here, once). A body that cannot be read is no words. */
export const failedResponse = async (response: Response): Promise<FailedAnswer> =>
    failedAnswer(response.status, await response.text().catch(() => ""));
