// THE ASK, on the host's side (packages/user/KeyRoots/APP-KEYS-DESIGN.md, 6C; the host services `key_ask`,
// `key_answer` and `key_answer_open` of rust/psibase_client_plugin/src/host.rs).
//
// An account's privately derived key in an app is learned from that account's own vault by two values that ride
// in messages the two people send anyway: the ask beside the first message, the answer beside the reply. The key
// directory's plugin decides when (its `key_of` and `key_reply`); the vault's frame does the three operations
// (packages/user/Vault/ui/src/ask.ts). What is decided HERE and nowhere else:
//
//   - WHO ASKS: the broker let only the key directory's plugin through; this side checks it again.
//   - WHICH ACCOUNT'S VAULT: the host's own user's. No argument is one.
//   - THE OTHER ACCOUNT'S PUBLISHED KEY: read from the chain here (`firstContactOf`), never an argument.
//   - THE ASK'S RANDOM BYTES: 16, made here, fresh for every ask. An answer is opened only if it names the ask.
//   - REMOVE'S HOLD: no answer is made for an app whose published key the person removed and holds
//     (./publications.ts `answerKind`): the asker stays on the public child, as before the ask existed.
//   - WHEN: an answer is made only inside a call that a page of that app began (the person is doing something
//     there), never when a message arrives.
//   - WHICH KIND OF KEY IS ANSWERED: the one the app declared on this device (`app_publish`), or the kind this
//     device knows it published. NOT KNOWN: no answer is made; a kind is never guessed. The plugin does not choose it.
//   - HOW OFTEN THE VAULT IS ASKED for somebody else's bytes (`AskBounds`, THIS HOST'S: the vault has no bound of
//     its own): an ask and an answer arrive in messages, so whoever writes to the person decides how many there are.
//
// Every value in and out is public: keys, and boxes of keys.
//
// BYTES: an ask and an answer in a call's arguments are made bytes at once (./call-bytes.ts), the other account's
// key is made bytes where the chain's text is read, and the vault's frame is asked with them as they are. What it
// answers is read as bytes; hex is made only where the call is answered.
import { accountNamePattern, appNamePattern } from "../../../../../shared-ui/lib/account-form.ts";
import { answeredBytes, sameBytes } from "./app-keys";
import { bytesOfCall, hexOfBytes } from "./call-bytes";
import { failure } from "./failure";
import type { VaultSaid } from "./seal";

export type KeyAskMethod = "key_ask" | "key_answer" | "key_answer_open";

/**
 * What the vault's frame is asked (packages/user/Vault/ui/src/keystore.ts), less the account: the frame that asks
 * says whose it is. AS THE VAULT'S MESSAGE CARRIES IT: a key, the random bytes, an ask and an answer are each a
 * Uint8Array of its size (packages/user/Vault/ui/src/keystore-wire.ts `KS_FIELDS`).
 */
export type KeyAskRequest =
    | { op: "ks/key-ask"; to: string; firstContact: Uint8Array; app: string; nonce: Uint8Array }
    | { op: "ks/key-answer"; app: string; kind: 1 | 2; ask: Uint8Array }
    | { op: "ks/key-answer-open"; from: string; firstContact: Uint8Array; app: string; answer: Uint8Array };

/** What the plugin is answered, its bytes as hex: the ask or the answer, or what an answer said (`OpenedAnswer`). */
export type KeyAskAnswer = { ask: string; first_contact: string } | string | { opened: boolean; kind: number; key: string; first_contact: string };

/** The one app whose plugin asks these (rust/psibase_broker/src/broker.rs `KEY_DIRECTORY`). */
export const KEY_DIRECTORY = "key-roots";
/** The failure kind of `key_answer` for an app whose key the person removed and holds (rust/psibase_client_plugin/src/host.rs `KEY_HELD`). */
export const KEY_HELD = "key-held";

const NAME = accountNamePattern;
/** The bytes of a call's argument, or of the chain's text (hex, or a list of numbers), of exactly one of `sizes`; undefined: not that. */
const bytesOf = (value: unknown, sizes: number[]): Uint8Array | undefined => {
    const bytes = bytesOfCall(value);
    return bytes !== undefined && sizes.includes(bytes.length) ? bytes : undefined;
};
/** An ask's random bytes: its first 16, which an answer to it begins with. */
const NONCE = 16;

/** Who is named in the arguments (the other account, the app), or (a string) why they are not names. */
export const keyAskNames = (method: KeyAskMethod, args: unknown): { other: string; app: string } | string => {
    const { to, from, app } = (args ?? {}) as Record<string, unknown>;
    const other = method === "key_ask" ? to : from;
    if (typeof other !== "string" || !NAME.test(other)) return "the other account is not named";
    if (typeof app !== "string" || !appNamePattern.test(app)) return "the app is not named";
    return { other, app };
};

/**
 * The request for the vault's frame, or (a string) why the arguments are not one.
 * `firstContact`: the other account's published first-contact key AS THIS HOST READ IT from the chain (65 bytes);
 * no argument is one. `kind`: the kind of key the app declared on this device. `nonce`: 16 fresh random bytes of
 * this host's, as it made them; no argument is one. An answer is opened only if it names the ask the plugin says
 * this device made (its first 16 bytes).
 */
export const keyAskRequest = (method: KeyAskMethod, args: unknown, given: { firstContact?: Uint8Array; kind?: 1 | 2; nonce?: Uint8Array }): KeyAskRequest | string => {
    const names = keyAskNames(method, args);
    if (typeof names === "string") return names;
    const { other, app } = names;
    const { ask, answer } = (args ?? {}) as Record<string, unknown>;
    const asked = method === "key_ask" ? new Uint8Array(0) : bytesOf(ask, [49]);
    if (asked === undefined) return "an ask is 49 bytes";
    if (method === "key_answer") return given.kind === 1 || given.kind === 2 ? { op: "ks/key-answer", app, kind: given.kind, ask: asked } : "no kind of key";
    const firstContact = given.firstContact;
    if (!(firstContact instanceof Uint8Array) || firstContact.length !== 65) return "a published first-contact key is 65 bytes";
    if (method === "key_ask") {
        const random = given.nonce;
        return !(random instanceof Uint8Array) || random.length !== NONCE ? "no random bytes" : { op: "ks/key-ask", to: other, firstContact, app, nonce: random };
    }
    const answered = bytesOf(answer, [66, 98]);
    if (answered === undefined) return "an answer is 66 or 98 bytes";
    if (!sameBytes(answered.subarray(0, NONCE), asked.subarray(0, NONCE))) return "not an answer to that ask";
    return { op: "ks/key-answer-open", from: other, firstContact, app, answer: answered };
};

/**
 * AN ACCOUNT'S PUBLISHED FIRST-CONTACT KEY, read from the directory by this host (65 bytes, made of the chain's hex
 * where it is read); undefined: it has published none, or the answer is not one. `query`: the directory's answer to
 * a query text, as text.
 */
export const firstContactOf = async (query: (text: string) => Promise<string>, account: string): Promise<Uint8Array | undefined> => {
    if (!NAME.test(account)) return undefined;
    const said = JSON.parse(await query(`query { account(account: ${JSON.stringify(account)}) { account state firstContact } }`)) as { data?: { account?: { account?: unknown; state?: unknown; firstContact?: unknown } } };
    const row = said?.data?.account;
    return row?.account === account && row.state === "first-contact" ? bytesOf(row.firstContact, [65]) : undefined;
};

/**
 * What the plugin is answered from what the vault's frame said: bytes of exactly the size the operation makes, AS
 * THE HEX THE CALL IS ANSWERED WITH (made here and nowhere before), and nothing else of the answer. A refusal
 * THROWS the failure in this side's own words.
 */
export const keyAskAnswer = (request: KeyAskRequest, said: VaultSaid): KeyAskAnswer => {
    const not = () => new Error(failure("host", "the vault's answer was not understood"));
    if (!said.ok) {
        if (said.code === "locked" || said.code === "not-here") throw new Error(failure("vault-locked", "your vault is locked or not on this device: no ask is made, answered or opened"));
        throw new Error(failure("host", said.code === "invalid-input" ? "the vault refused the request as malformed" : "the vault could not be asked"));
    }
    const value = (said.value ?? {}) as Record<string, unknown>;
    if (request.op === "ks/key-ask") {
        const ask = answeredBytes(value.ask, 49);
        if (ask && sameBytes(ask.subarray(0, NONCE), request.nonce)) return { ask: hexOfBytes(ask), first_contact: hexOfBytes(request.firstContact) };
        throw not();
    }
    if (request.op === "ks/key-answer") {
        // (An answer names the ask it answers: its first 16 bytes are the ask's.)
        const answer = answeredBytes(value.answer, request.kind === 1 ? 66 : 98);
        if (answer && sameBytes(answer.subarray(0, NONCE), request.ask.subarray(0, NONCE))) return hexOfBytes(answer);
        throw not();
    }
    if (value.opened === false) return { opened: false, kind: 0, key: "", first_contact: "" };
    const { kind } = value;
    // (The kind is the answer's length, and the key is of that kind's size: the vault checked the point.)
    const key = (kind === 1 || kind === 2) && kind === (request.answer.length === 66 ? 1 : 2) ? answeredBytes(value.key, kind === 1 ? 33 : 65) : undefined;
    if (value.opened === true && (kind === 1 || kind === 2) && key) return { opened: true, kind, key: hexOfBytes(key), first_contact: hexOfBytes(request.firstContact) };
    throw not();
};

/** At most one new question a (kind of question, other account, app) in this long. */
export const ASK_EVERY_MS = 60_000;
/** And in an hour: this many a (kind of question, other account, app), and this many an app. */
export const ASKS_AN_HOUR_OF_ONE = 6;
export const ASKS_AN_HOUR = 60;
const HOUR_MS = 3_600_000;
const MOST_KEPT = 512;

/**
 * HOW OFTEN THE VAULT IS ASKED FOR SOMEBODY ELSE'S BYTES. An ask to answer and an answer to open arrive in messages
 * anybody may send, so: an answer already made for the same ask and kind, and an answer already opened, are said
 * again from memory (the vault makes the same bytes each time). Otherwise the vault is asked, for answering and for
 * opening each: at most once a (sender, app) a minute; at most 6 times a (sender, app) an hour, so that one sender
 * cannot spend the app's hour; and at most 60 times AN APP an hour, so that one app (which names the sender it
 * likes) cannot spend another app's. The rest is refused, the plugin drops it in silence, and the next message
 * brings it again. THESE ARE THIS HOST'S BOUNDS, in its memory (the host of the user and network, for every tab;
 * a new host starts them again): the vault itself has none.
 */
export class AskBounds {
    private readonly last = new Map<string, number>();
    private readonly times = new Map<string, number[]>();
    private readonly made = new Map<string, KeyAskAnswer>();
    constructor(private readonly now: () => number = () => Date.now()) {}

    /** (A Map's key is text: the request's bytes are written as hex for it, and that text is used for nothing else.) */
    private key(request: KeyAskRequest): string | undefined {
        if (request.op === "ks/key-answer") return `${request.app}/${request.kind}/${hexOfBytes(request.ask)}`;
        if (request.op === "ks/key-answer-open") return `${request.from}/${request.app}/${hexOfBytes(request.firstContact)}/${hexOfBytes(request.answer)}`;
        return undefined;
    }

    /** What was answered to this very request before, if anything. */
    said(request: KeyAskRequest): KeyAskAnswer | undefined {
        const key = this.key(request);
        return key === undefined ? undefined : this.made.get(key);
    }

    /** The times in the last hour counted under `key`. */
    private recent(key: string, now: number): number[] {
        const times = (this.times.get(key) ?? []).filter((at) => now - at < HOUR_MS);
        if (times.length) this.times.set(key, times);
        else this.times.delete(key);
        return times;
    }

    /** Whether the vault may be asked this now; if so it counts as asked. `other`: who the bytes came from. An ask of the user's own making is not bounded here. */
    allow(request: KeyAskRequest, other: string): boolean {
        if (request.op === "ks/key-ask") return true;
        const now = this.now();
        const [ofApp, ofOne] = [`${request.op}/${request.app}`, `${request.op}/${other}/${request.app}`];
        const before = this.last.get(ofOne);
        if (before !== undefined && now - before < ASK_EVERY_MS) return false;
        const [app, one] = [this.recent(ofApp, now), this.recent(ofOne, now)];
        if (app.length >= ASKS_AN_HOUR || one.length >= ASKS_AN_HOUR_OF_ONE) return false;
        if (this.last.size >= MOST_KEPT) for (const [key, at] of this.last) if (now - at >= ASK_EVERY_MS) this.last.delete(key);
        if (this.times.size >= MOST_KEPT) for (const key of [...this.times.keys()]) this.recent(key, now);
        // (Still full of live counts: nothing more is asked until some lapse. What is bounded stays bounded.)
        if (this.last.size >= MOST_KEPT || this.times.size >= MOST_KEPT) return false;
        this.times.set(ofApp, [...app, now]);
        this.times.set(ofOne, [...one, now]);
        this.last.set(ofOne, now);
        return true;
    }

    /** The vault's answer to it, kept to be said again. */
    keep(request: KeyAskRequest, answer: KeyAskAnswer): void {
        const key = this.key(request);
        if (key === undefined) return;
        if (this.made.size >= MOST_KEPT) this.made.clear();
        this.made.set(key, answer);
    }
}
