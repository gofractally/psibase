// THE REFUSAL OF A PUSHED TRANSACTION (doc/consensus/host-api.md, section
// 16; packages/system/Transact/PUSH-LEVELS.md, "The refusal object"): one
// object, written by RTransact,
//
//   { cause: "service" | "node",
//     error: { trxId, actionIndex, service, method, bytes },
//     text }
//
// It is the whole body of a push answered with status 500, and the member
// `refusal` of a PushReply (status 200) whose trial failed. ONE reader for
// both: `readPushRefusal` (a body, or the object itself), and
// `refusalOfReply` for the member.
//
// `cause` says who refused: a service (its own abort), or the node (time,
// stack, memory, a trap...). `error` is Transact's statement of what it was
// running: the transaction's id, and the top-level action that failed (its
// index, service and method; all three null or absent for a failure
// outside an action: authorization, expiry, a duplicate; also when the
// node kept no calls, when a signature check failed, and for a held push
// refused by the first check). `method` is the lower-case text of the
// method's number ("newaccount"): shown as given. `bytes` are the top-level
// service's abort bytes as they are; for the node's cause FOUR bytes, the
// node's cause code as a u32, low byte first. `text`: for a service the bytes as UTF-8 (plain text
// is the bare words: no service name before them, no index byte); for the
// node its text, or the cause's name.
//
// A RUN OF `serve` THAT FAILED (Transact's own refusals inside the push
// request: an expiry, an authorization, a sender that does not exist) is
// answered by the node, which knows no transaction: status 500 and, as
// section 16 has it, the same object with `trxId` the EMPTY string (here:
// no bytes; absent and null are read the same). The Rust node sends that
// (psinode-http, `serve_refusal`); a node or tester that does not build it
// answers the words as text, and a 500 whose body is not JSON is read as
// that refusal (cause service, no id, no action, the words): this reader
// is tolerant of both on purpose. `readPushRefusal` is the one place both
// are taken.
//
// THE BYTES ARE HEX ONLY IN THAT JSON. `readPushRefusal` is the one place
// they are decoded; from here on `trxId` and `bytes` are bytes.
//
// This file imports nothing, so that any page can take it alone.

export type PushRefusal = {
    cause: "service" | "node";
    /** The transaction's id: 32 bytes; NONE (length 0) when the node knew no transaction. */
    trxId: Uint8Array;
    /** The top-level action that failed; absent for a failure outside an action. */
    actionIndex?: number;
    service?: string;
    method?: string;
    /** The abort bytes of the failing action, or the node's cause code (a u32, low byte first). */
    bytes: Uint8Array;
    /** The service's own words. */
    text: string;
};

/**
 * The node's fixed causes (doc/consensus/host-api.json, `causes`), each in a
 * sentence for a person. A code that is not here is shown with the text the
 * node gave.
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
    if (typeof hex !== "string" || hex.length % 2 !== 0 || !/^[0-9a-fA-F]*$/.test(hex)) throw new Error(`a refused push's ${what} is not hex`);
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
export const readPushRefusal = (body: string | Uint8Array | object): PushRefusal => {
    let said: any = body;
    if (typeof body === "string" || body instanceof Uint8Array) {
        const words = (typeof body === "string" ? body : new TextDecoder().decode(body)).trim();
        if (words === "") throw new Error("a refused push's answer is empty");
        try {
            said = JSON.parse(words);
        } catch {
            return { cause: "service", trxId: new Uint8Array(0), bytes: new TextEncoder().encode(words), text: Array.from(words).slice(0, REFUSAL_WORDS_SHOWN).join("") };
        }
    }
    if (typeof said !== "object" || said === null) throw new Error("a refused push's answer is not an object");
    if (said.cause !== "service" && said.cause !== "node") throw new Error("a refused push's answer names no cause");
    if (typeof said.text !== "string") throw new Error("a refused push's answer has no text");
    const error = said.error;
    if (typeof error !== "object" || error === null) throw new Error("a refused push's answer has no error");
    const refusal: PushRefusal = {
        cause: said.cause,
        trxId: absent(error.trxId) ? new Uint8Array(0) : fromHex(error.trxId, "transaction id"),
        bytes: fromHex(error.bytes, "bytes"),
        text: said.text,
    };
    if (!absent(error.actionIndex)) {
        if (!Number.isSafeInteger(error.actionIndex) || error.actionIndex < 0) throw new Error("a refused push's action index is not a number");
        refusal.actionIndex = error.actionIndex;
    }
    for (const name of ["service", "method"] as const) {
        if (absent(error[name])) continue;
        if (typeof error[name] !== "string") throw new Error(`a refused push's ${name} is not a name`);
        refusal[name] = error[name];
    }
    return refusal;
};

/**
 * The refusal of a PushReply whose trial failed (its member `refusal`);
 * undefined when the reply has none (absent or null: the trial passed, or
 * the failure came later, in a block). Throws like `readPushRefusal`.
 */
export const refusalOfReply = (reply: { refusal?: unknown } | null | undefined): PushRefusal | undefined => {
    if (absent(reply?.refusal)) return undefined;
    // The member is the object; words are a form of a 500's body only.
    if (typeof reply!.refusal !== "object") throw new Error("a failed trial's refusal is not an object");
    return readPushRefusal(reply!.refusal as object);
};

/**
 * The node's code of a refusal whose cause is the node; undefined for a
 * service's. A u32, low byte first: four bytes (section 16).
 */
export const nodeCauseOf = (refusal: PushRefusal): number | undefined => {
    if (refusal.cause !== "node" || refusal.bytes.length !== 4) return undefined;
    return refusal.bytes.reduceRight((code, byte) => code * 256 + byte, 0);
};

/**
 * What a person is shown. A service's refusal: its own words, as they are.
 * The node's: the sentence of its code; for a code this page does not know,
 * the text the node gave.
 */
export const refusalWords = (refusal: PushRefusal): string => {
    if (refusal.cause === "node") {
        const code = nodeCauseOf(refusal);
        const known = code === undefined ? undefined : NODE_CAUSES[code];
        if (known) return known.words;
        return refusal.text || "The node could not run the transaction.";
    }
    if (refusal.text) return refusal.text;
    // A typed error that is not text (not alternative 0): the service's
    // schema is needed to say more.
    return refusal.service && refusal.method ? `${refusal.service} refused ${refusal.method}.` : "The transaction was refused.";
};

/** Which step failed, for a caller that wants to say: `action 2 (tokens::credit)`. Undefined when no action is named. */
export const refusalStep = (refusal: PushRefusal): string | undefined =>
    refusal.actionIndex === undefined ? undefined : `action ${refusal.actionIndex + 1}${refusal.service && refusal.method ? ` (${refusal.service}::${refusal.method})` : ""}`;

/**
 * The refusal of a push that was answered with status 500, else undefined
 * (any other status is not a refusal of the transaction). Throws like
 * `readPushRefusal` when a 500's body is empty or is JSON of another form.
 */
export const refusalOfResponse = async (response: Response): Promise<PushRefusal | undefined> =>
    response.status === 500 ? readPushRefusal(new Uint8Array(await response.arrayBuffer())) : undefined;
