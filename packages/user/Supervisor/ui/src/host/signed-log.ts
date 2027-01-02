// THE LOG OF WHAT THIS BROWSER SENT TO BE PUT IN A BLOCK: the one seam.
//
// Every transaction this origin pushes is written down BEFORE it leaves and
// completed with what the node answered, so that the person can later see
// what they signed and hold the node to its word (the record is what an
// inclusion proof is asked for and checked against; rows: ./signed-rows.ts).
//
// EVERY PLACE THAT POSTS TO `/push_transaction` CALLS THIS, ONCE BEFORE AND
// ONCE AFTER, and does nothing else for the log:
//     const sent = noteSending(bytes, { path, app });
//     ... the POST ...
//     noteAnswered(sent, status, body);        (or `noteResponse(sent, res)` for a `fetch`)
// A refusal is an answer and is a row too. A push that is never answered (the
// tab closed, the network failed) stays as it was written: "sent, outcome
// not known", never nothing.
//
// THE SEAM DOES ONE MORE THING, because it is the one place every push
// passes: `noteSending` SAYS TO THE DOCK THAT A TRANSACTION IS HANDED TO THE
// NETWORK (./sent-word.ts, which says who is handed the word and what it
// holds). It is said once the bytes are known to be there and BEFORE the note
// is made, in a try of its own: it is said whether or not the log can be
// written, and a word that cannot be posted stops neither the note nor the
// push. A caller does nothing for it: no place that pushes can leave it out.
//
// WHY A NOTE IN localStorage FIRST. A plugin's push is a SYNCHRONOUS request
// (plugin/plugin-host.ts): nothing IndexedDB does completes before it
// returns, and a tab that ends during it would leave no record. So the note
// is written with the one synchronous store there is, under
// `HOST_SIGNED_PENDING_PREFIX<a random name>`, and moved into the rows'
// database afterwards (`fold`, ./signed-rows.ts), by this page or by the next
// one that sends or reads. A transaction of more than `NOTED_BYTES` is noted
// without its bytes (its size only): this page still holds them and gives
// them to the fold; after a crash that row says what was sent, and how much.
//
// THE NODE'S PROOF IS CARRIED, NOT READ. A reply that says the transaction is
// in a block has a `proof` member: the node's proof, for the sender, that the
// block it names holds the transaction (PUSH-LEVELS.md, "The proof"). The
// note keeps that member AS IT CAME, beside the node's word and not in it,
// up to `NOTED_PROOF` characters; the fold checks it against the bytes that
// were sent (./signed-rows.ts, ./inclusion-proof.ts). Nothing here reads or
// checks it, and no row holds it in this form. (`provenOf`, below, says of a
// row what the fold found; it is here for the readers of a row, beside
// `stateOf`, so that reading a row loads nothing that reads a transaction.)
//
// THIS FILE IS ON THE PATH OF EVERY PUSH, of the sign-in pages too: it
// imports only names and the word to the dock (./sent-word.ts, whose one
// import is the rule of an origin, ./origin.ts: nothing that reads a
// transaction), reads nothing of the transaction, and NO FUNCTION OF IT
// THROWS OR REJECTS: a log that cannot be written, or a word that cannot be
// posted, is said to the console and the push goes on. What is noted holds no
// key and no token: the bytes are what is sent to the node in the clear.
import { saySent } from "./sent-word";
import { HOST_SIGNED_PENDING_PREFIX } from "./storage-keys";

/** Which of this origin's pushes it was. */
export type SignedPath =
    /** A legacy plugin's push (the `transact` plugin's `finish-tx`), a client plugin's among them. */
    | "plugin"
    /** One action sent unsigned in a role (plugin-host.ts `pushPreApproved`). */
    | "pre-approved"
    /** Already signed bytes from a sign-in page or an app with Home's approval (sign-in/context.ts). */
    | "prepared"
    /** Signed with an account's own key by a sign-in page (sign-in/owner-tx.ts). */
    | "owner"
    /** The host's publication of the account's keys (publish-roots-doors.ts). */
    | "key-roots";

export type Who = {
    path: SignedPath;
    /** The app whose page it was sent for, where the caller knows. A page shown inside Home is its own app's, not Home's. */
    app?: string;
    /** The page that showed that app, where it is another's: Home ("home"). */
    shell?: string;
    /** The account it is filed under, where the caller knows better than the bytes (default: the first action's sender). */
    person?: string;
    /** The account the page was told it acts as, in a role. */
    as?: string;
    /** Sent with nobody at the page (a background send), and the app's words for it. */
    background?: boolean;
    words?: string;
};

/**
 * WHAT THE NODE ANSWERED, as far as it is kept: the facts of its reply (packages/system/Transact/PUSH-LEVELS.md
 * `PushReply`) or of its refusal (common-lib refusal.ts). THE NODE'S WORD, not a proof: `block` is where it SAYS the
 * transaction is. The trace is not kept. `status` 0: the request failed and nothing was answered.
 */
export type NotedAnswer = {
    at: number;
    status: number;
    /** "none", "speculative", "block" or "final". */
    level?: string;
    /** "ok", or why the level was not reached: "trial_failed", "failed", "expired". */
    outcome?: string;
    /** The transaction's id as the node says it (64 hex digits): compared with the one computed from the bytes. */
    id?: string;
    block?: { number: number; id: string };
    /** The node's or the service's words for why not, at most `ANSWER_WORDS` characters. */
    error?: string;
    /** A refusal's cause ("service" or "node") and the action it names. */
    cause?: string;
    action?: { index?: number; service?: string; method?: string };
};

/** What a row says of its transaction, in one word. THE NODE'S WORD where it names a block: nothing here is proven. */
export type SignedState =
    /** Sent; no answer is recorded (it is waited for, or the page ended, or the request failed). */
    | "sent"
    /** The node answered that it does not know (it stopped waiting, or did not keep the block): it may be applied. */
    | "unknown"
    /** The node accepted it and named no block (its trial passed, or nothing was tried). */
    | "accepted"
    /** The node says it is in a block. */
    | "in-block"
    /** The node says that block is irreversible. */
    | "final"
    /** The node says it is in no block: refused, failed or expired. */
    | "not-in";

export const stateOf = (row: { answer?: NotedAnswer }): SignedState => {
    const a = row.answer;
    if (!a || a.status === 0) return "sent";
    // (packages/system/Transact/PUSH-LEVELS.md: a 503 with one of these two outcomes confirms nothing either way.)
    if (a.outcome === "lost" || a.outcome === "wait_ended") return "unknown";
    if (a.status !== 200 || a.outcome !== "ok") return "not-in";
    if (a.level === "final") return a.block ? "final" : "accepted";
    if (a.level === "block") return a.block ? "in-block" : "accepted";
    return "accepted";
};

/** Whether the node named another transaction than the one that was sent: its id is not the id of the bytes. */
export const idDiffers = (row: { id: string; answer?: NotedAnswer }): boolean => row.id !== "" && row.answer?.id !== undefined && row.answer.id !== row.id;

/** A block as a proof that checked names it: its number and its id (64 lower-case hex digits). */
export type ProvenBlock = { number: number; id: string };

/**
 * WHAT IS PROVEN TO THE SENDER of a row's transaction, kept apart from what the node says (`stateOf`):
 *   "proven"    the node's proof checked: the block of this id holds the transaction. The sender's own assurance,
 *               and NOT that the block is final or still the chain's. `final`, where it is there, is THE NODE'S
 *               WORD that this block is irreversible, said when it was asked for the proof (./signed-proofs.ts):
 *               nothing proven says so, and it is with what is proven only because it is said of that block;
 *   "refused"   the node gave a proof and it did not check, and no proof of this transaction has checked;
 *   undefined   neither: no proof was given, or none could be checked (the row's `proofUnchecked` says which).
 * A proof that checked stays what is proven when a later one did not check: the later one is the row's `proofRefused`.
 * IT IS ALL OF A PROOF THAT LEAVES THIS FRAME (./signed-reader.ts): the block and the time, never the proof itself.
 */
export type SignedProven = { is: "proven"; block: ProvenBlock; at: number; final?: true } | { is: "refused"; step: string; why: string; at: number };
export const provenOf = (row: { proof?: { block: ProvenBlock; at: number; final?: true }; proofRefused?: { step: string; why: string; at: number } }): SignedProven | undefined => {
    if (row.proof) return { is: "proven", block: { number: row.proof.block.number, id: row.proof.block.id }, at: row.proof.at, ...(row.proof.final === true ? { final: true as const } : {}) };
    if (row.proofRefused) return { is: "refused", step: row.proofRefused.step, why: row.proofRefused.why, at: row.proofRefused.at };
    return undefined;
};

/**
 * WHAT A REPLY CARRIES FOR THE FOLD beside the node's word. It is kept in the note and in no row: a row has what the
 * fold made of it (./signed-rows.ts).
 */
export type NotedProof = {
    /**
     * The reply's `proof` member AS IT CAME, whatever it is (any JSON value but null), where its text is no more than
     * `NOTED_PROOF` characters. Not read and not checked here.
     */
    proof?: unknown;
    /** A `proof` was given and NOT kept: how many characters its text was (more than `NOTED_PROOF`; 0: it could not be measured). */
    proofOver?: number;
};

/**
 * One note as it is kept until it is folded. `bytes`: the signed transaction as base64, absent above `NOTED_BYTES`.
 * `chain`: THE CHAIN IT WAS SENT TO, as the node says its id (`notesOf`). The rows are filed by chain, and the store
 * the notes wait in is this address's, whatever chain answers at it: a note says which chain it is of, and the fold
 * takes only those of the chain it is on (./signed-rows.ts `foldNoted`).
 */
export type Note = Who & NotedProof & { v: 1; at: number; to: string; size: number; chain?: string; bytes?: string; answer?: NotedAnswer };

/** A push that was noted: handed back to `noteAnswered`. */
export type Sent = { name: string; note: Note; bytes: Uint8Array };

/** The most bytes of a transaction a note holds (localStorage is small and shared). */
export const NOTED_BYTES = 16 * 1024;
/**
 * The most characters of a reply's `proof` a note holds: the order of `NOTED_BYTES`, for the same reason. The proof
 * of an ordinary block is under 2,000 (a header of about 340, a path of at most 1,056, a hash of 64, and what the
 * transaction was billed); only the header of a block that names new producers is long, some hundreds of characters
 * for each of them. A longer proof is not kept, and the note says that one was given.
 */
export const NOTED_PROOF = 16 * 1024;
/** The most of an answer's words that is kept. */
export const ANSWER_WORDS = 300;
/** The most notes waiting at once; the oldest goes first. (A page folds after every answer: more means the rows' database cannot be written.) */
export const MOST_NOTES = 64;

/** The notes this page wrote and has not seen folded: the fold reads their bytes from here. */
const mine = new Map<string, Sent>();
/** The bytes this page holds for a note, if it wrote it. */
export const heldBytes = (name: string): Uint8Array | undefined => mine.get(name)?.bytes;
/** This page's notes that could not be written to the store (it is full or refused): folded from memory. */
export const heldNotes = (): [string, Note][] => [...mine.values()].map((sent) => [sent.name, sent.note]);
/** A note was folded (or is not to be): this page forgets it. */
export const dropHeld = (name: string) => void mine.delete(name);

/** The chain this page is on, once somebody of this page was told it by the node. */
let ofChain: string | undefined;
/**
 * THIS PAGE'S CHAIN, said by whoever of this page asked the node for its id (`/common/chainid`, as it answers): every
 * note written from now on names it, and so does each note this page still holds, from its next writing. (For a
 * test: `undefined`, the page was not told.) Never throws.
 */
export const notesOf = (chain: string | undefined): void => {
    ofChain = typeof chain === "string" && chain ? chain : undefined;
    if (ofChain === undefined) return;
    for (const sent of mine.values()) sent.note.chain ??= ofChain;
};

const said = new Set<string>();
/** Said once for each kind of failure: the log must not fill the console of a page that cannot keep it. */
const complain = (what: string, e: unknown) => {
    if (said.has(what)) return;
    said.add(what);
    console.warn(`signed log: ${what}:`, e);
};

const storage = (): Storage | undefined => {
    try {
        return globalThis.localStorage ?? undefined;
    } catch {
        return undefined;
    }
};

const toBytes = (val: unknown): Uint8Array | undefined => {
    if (val instanceof Uint8Array) return val;
    if (val instanceof ArrayBuffer) return new Uint8Array(val);
    // (A plugin's request body may be a binary string: one character a byte.)
    if (typeof val === "string") return Uint8Array.from(val, (c) => c.charCodeAt(0) & 0xff);
    return undefined;
};

export const toBase64 = (bytes: Uint8Array): string => {
    let binary = "";
    for (let i = 0; i < bytes.length; i += 0x8000) binary += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
    return btoa(binary);
};
export const fromBase64 = (text: string): Uint8Array => Uint8Array.from(atob(text), (c) => c.charCodeAt(0));

const randomName = (): string => {
    const r = new Uint8Array(12);
    try {
        globalThis.crypto.getRandomValues(r);
    } catch {
        for (let i = 0; i < r.length; ++i) r[i] = Math.floor(Math.random() * 256);
    }
    return Array.from(r, (b) => b.toString(16).padStart(2, "0")).join("");
};

/** The names of the notes in the store, oldest first by the time in each (an unreadable one counts as oldest). */
export const notedNames = (store: Pick<Storage, "length" | "key" | "getItem"> | undefined = storage()): string[] => {
    const names: { name: string; at: number }[] = [];
    try {
        for (let i = 0; store && i < store.length; ++i) {
            const key = store.key(i);
            if (!key?.startsWith(HOST_SIGNED_PENDING_PREFIX)) continue;
            let at = 0;
            try {
                at = Number((JSON.parse(store.getItem(key) ?? "") as { at?: unknown }).at) || 0;
            } catch {
                at = 0;
            }
            names.push({ name: key.slice(HOST_SIGNED_PENDING_PREFIX.length), at });
        }
    } catch (e) {
        complain("the notes could not be listed", e);
    }
    return names.sort((a, b) => a.at - b.at).map((n) => n.name);
};

const write = (name: string, note: Note): boolean => {
    const store = storage();
    if (!store) return false;
    const text = JSON.stringify(note);
    try {
        store.setItem(HOST_SIGNED_PENDING_PREFIX + name, text);
        return true;
    } catch {
        // Full: the oldest notes go (they are in a page's memory still, or were of a page that ended), and it is tried once more.
        try {
            const names = notedNames(store).filter((n) => n !== name);
            for (const old of names.slice(0, Math.max(1, names.length - MOST_NOTES / 2))) store.removeItem(HOST_SIGNED_PENDING_PREFIX + old);
            store.setItem(HOST_SIGNED_PENDING_PREFIX + name, text);
            return true;
        } catch (e) {
            complain("a note could not be written (it is kept in this page's memory only)", e);
            return false;
        }
    }
};

/**
 * A TRANSACTION IS ABOUT TO BE POSTED: noted now, synchronously, before the request. `body`: the signed bytes as the
 * request carries them. `to`: the address posted to (the origin is kept). Returns what `noteAnswered` is given, or
 * undefined where there is nothing to note (no bytes). Where there are bytes, the dock is told first that a
 * transaction is handed to the network (this file's header). NEVER THROWS.
 */
export const noteSending = (body: unknown, who: Who, to?: string, now: number = Date.now()): Sent | undefined => {
    try {
        const bytes = toBytes(body);
        if (!bytes || bytes.length === 0) return undefined;
        // (The word to the dock, before anything of the note: ./sent-word.ts. Whatever it does, the note is made.)
        try {
            saySent(who);
        } catch (e) {
            complain("the dock could not be told of a push", e);
        }
        let origin = "";
        try {
            origin = to ? new URL(to, globalThis.location?.href).origin : "";
        } catch {
            origin = "";
        }
        const note: Note = { v: 1, at: now, to: origin, size: bytes.length, path: who.path };
        if (ofChain !== undefined) note.chain = ofChain;
        if (typeof who.app === "string" && who.app) note.app = who.app;
        if (typeof who.shell === "string" && who.shell && who.shell !== who.app) note.shell = who.shell;
        if (typeof who.person === "string" && who.person) note.person = who.person;
        if (typeof who.as === "string" && who.as) note.as = who.as;
        if (who.background === true) note.background = true;
        if (typeof who.words === "string" && who.words) note.words = who.words.slice(0, 120);
        if (bytes.length <= NOTED_BYTES) note.bytes = toBase64(bytes);
        // (A copy: the caller's buffer is its own to change after the request.)
        const sent: Sent = { name: randomName(), note, bytes: bytes.slice() };
        mine.set(sent.name, sent);
        // (A page that cannot fold does not grow without bound.)
        if (mine.size > MOST_NOTES) mine.delete(mine.keys().next().value as string);
        write(sent.name, note);
        return sent;
    } catch (e) {
        complain("a push could not be noted", e);
        return undefined;
    }
};

/**
 * The fold, loaded when first needed (it reads the transaction: ./signed-rows.ts) and run at most one at a time for
 * this page. After it, where this page has what asks a node, a pass that asks for the proofs of the rows is started
 * and not waited for (./signed-proofs.ts `foldThenAsk`).
 */
let folding: Promise<unknown> = Promise.resolve();
let fold: (() => Promise<unknown>) | undefined = () => import("./signed-proofs").then((proofs) => proofs.foldThenAsk());
/** For a test: what runs in place of the fold (undefined: nothing is folded). */
export const setFold = (run: (() => Promise<unknown>) | undefined) => void (fold = run);
const foldSoon = () => {
    const run = fold;
    if (!run) return;
    folding = folding
        .then(run, run)
        .catch((e) => complain("the notes could not be moved to the rows", e));
};

/**
 * A SHA-256 as a reply writes it: 64 hex digits, IN EITHER CASE. A reply declares its ids as lower-case text, and the
 * node writes a hash in upper case elsewhere (PUSH-LEVELS.md, "The proof": a reader takes both cases). What is kept
 * is lower case, and everything after this compares lower case.
 */
const HEX64 = /^[0-9a-fA-F]{64}$/;
const word = (value: unknown, most: number): string | undefined => (typeof value === "string" && value !== "" ? value.slice(0, most) : undefined);

/**
 * What an answer is noted as: the facts of the node's word (`NotedAnswer`), read tolerantly (what is not there or not
 * of its form is left out, and a body that is not JSON is the words), and the reply's `proof` member, carried as it
 * came (`NotedProof`). Never throws.
 */
export const replyOf = (status: number, body: unknown, at: number): NotedProof & { answer: NotedAnswer } => {
    const answer: NotedAnswer = { at, status: Number.isFinite(status) && status > 0 ? Math.trunc(status) : 0 };
    const noted: NotedProof & { answer: NotedAnswer } = { answer };
    let text = "";
    try {
        text = typeof body === "string" ? body : body instanceof Uint8Array ? new TextDecoder().decode(body) : "";
    } catch {
        text = "";
    }
    if (text === "") return noted;
    let reply: Record<string, unknown> | undefined;
    try {
        const parsed: unknown = JSON.parse(text);
        if (parsed && typeof parsed === "object" && !Array.isArray(parsed)) reply = parsed as Record<string, unknown>;
    } catch {
        reply = undefined;
    }
    if (!reply) {
        const words = word(text.trim(), ANSWER_WORDS);
        if (words !== undefined) answer.error = words;
        return noted;
    }
    // The proof is CARRIED, as it came and whatever it is: its text is measured, and nothing of it is read.
    if (reply.proof !== undefined && reply.proof !== null) {
        let size = 0;
        try {
            size = JSON.stringify(reply.proof).length;
        } catch {
            // (Too deep to be written again: nothing a node sends.)
            size = 0;
        }
        if (size > 0 && size <= NOTED_PROOF) noted.proof = reply.proof;
        else noted.proofOver = size;
    }
    const level = word(reply.level, 16);
    if (level !== undefined) answer.level = level;
    const outcome = word(reply.outcome, 24);
    if (outcome !== undefined) answer.outcome = outcome;
    if (typeof reply.id === "string" && HEX64.test(reply.id)) answer.id = reply.id.toLowerCase();
    const block = reply.block as { number?: unknown; id?: unknown } | null | undefined;
    if (block && typeof block === "object" && typeof block.number === "number" && Number.isSafeInteger(block.number) && block.number > 0 && block.number <= 0xffff_ffff && typeof block.id === "string" && HEX64.test(block.id))
        answer.block = { number: block.number, id: block.id.toLowerCase() };
    // A refusal is the body of a status 500 and the member `refusal` of a reply whose trial failed: `{ cause, text, error: { actionIndex, service, method, .. } }`.
    const refusal = (reply.refusal && typeof reply.refusal === "object" ? reply.refusal : reply.cause !== undefined ? reply : undefined) as
        | { cause?: unknown; text?: unknown; error?: unknown }
        | undefined;
    const words = word(reply.error, ANSWER_WORDS) ?? word(refusal?.text, ANSWER_WORDS) ?? word(reply.message, ANSWER_WORDS);
    if (words !== undefined) answer.error = words;
    if (refusal) {
        const cause = word(refusal.cause, 16);
        if (cause !== undefined) answer.cause = cause;
        const failed = refusal.error as { actionIndex?: unknown; service?: unknown; method?: unknown } | null | undefined;
        if (failed && typeof failed === "object") {
            const action: NonNullable<NotedAnswer["action"]> = {};
            if (typeof failed.actionIndex === "number" && Number.isSafeInteger(failed.actionIndex) && failed.actionIndex >= 0) action.index = failed.actionIndex;
            const service = word(failed.service, 32);
            if (service !== undefined) action.service = service;
            const method = word(failed.method, 64);
            if (method !== undefined) action.method = method;
            if (Object.keys(action).length > 0) answer.action = action;
        }
    }
    return noted;
};

/** The node's word of an answer, alone (`replyOf`). Never throws. */
export const answerOf = (status: number, body: unknown, at: number): NotedAnswer => replyOf(status, body, at).answer;

/**
 * THE NODE ANSWERED (any status: a refusal is an answer): written to the note at once, then the note is folded into
 * the rows. `status` 0: the request failed and nothing was answered. NEVER THROWS.
 */
export const noteAnswered = (sent: Sent | undefined, status: number, body?: unknown, now: number = Date.now()): void => {
    if (!sent) return;
    try {
        const { answer, proof, proofOver } = replyOf(status, body, now);
        sent.note.answer = answer;
        // (What an earlier answer to this push carried is not this answer's.)
        delete sent.note.proof;
        delete sent.note.proofOver;
        if (proof !== undefined) sent.note.proof = proof;
        if (proofOver !== undefined) sent.note.proofOver = proofOver;
        write(sent.name, sent.note);
    } catch (e) {
        complain("an answer could not be noted", e);
    }
    foldSoon();
};

/**
 * The same for a `fetch`'s answer: its status, and its body read from A COPY (the caller reads the answer itself).
 * Returns at once; NEVER THROWS and never rejects.
 */
export const noteResponse = (sent: Sent | undefined, res: { status: number; clone(): { text(): Promise<string> } } | undefined): void => {
    if (!sent) return;
    if (!res) return noteAnswered(sent, 0);
    const status = res.status;
    let text: Promise<string>;
    try {
        text = res.clone().text();
    } catch {
        text = Promise.resolve("");
    }
    void text.then(
        (body) => noteAnswered(sent, status, body),
        () => noteAnswered(sent, status, ""),
    );
};

/** Reads one note from the store; undefined: not there, or not a note. */
export const readNote = (name: string, store: Pick<Storage, "getItem"> | undefined = storage()): Note | undefined => {
    try {
        const text = store?.getItem(HOST_SIGNED_PENDING_PREFIX + name);
        if (!text) return undefined;
        const note = JSON.parse(text) as Note;
        if (!note || typeof note !== "object" || note.v !== 1 || typeof note.at !== "number" || typeof note.path !== "string" || typeof note.size !== "number") return undefined;
        return note;
    } catch {
        return undefined;
    }
};

/** Removes a note from the store (it was folded, or is not a note). Never throws. */
export const removeNote = (name: string, store: Pick<Storage, "removeItem"> | undefined = storage()): void => {
    try {
        store?.removeItem(HOST_SIGNED_PENDING_PREFIX + name);
    } catch (e) {
        complain("a folded note could not be removed", e);
    }
};
