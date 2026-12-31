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
import { accountNamePattern, appNamePattern } from "../../../../../shared-ui/lib/account-form.ts";
import { failure } from "./failure";
import type { VaultSaid } from "./seal";

export type KeyAskMethod = "key_ask" | "key_answer" | "key_answer_open";

/**
 * What the door to the vault's frame is asked (packages/user/Vault/ui/src/keystore.ts), less the account: the frame
 * that asks says whose it is. A PLUGIN'S TEXT: hex throughout, which the door turns into the bytes the vault's
 * message carries (../vault-door.ts).
 */
export type KeyAskRequest =
    | { op: "ks/key-ask"; to: string; firstContact: string; app: string; nonce: string }
    | { op: "ks/key-answer"; app: string; kind: 1 | 2; ask: string }
    | { op: "ks/key-answer-open"; from: string; firstContact: string; app: string; answer: string };

/** What the plugin is answered: the ask or the answer (hex), or what an answer said (`OpenedAnswer`). */
export type KeyAskAnswer = { ask: string; first_contact: string } | string | { opened: boolean; kind: number; key: string; first_contact: string };

/** The one app whose plugin asks these (rust/psibase_broker/src/broker.rs `KEY_DIRECTORY`). */
export const KEY_DIRECTORY = "key-roots";
/** The failure kind of `key_answer` for an app whose key the person removed and holds (rust/psibase_client_plugin/src/host.rs `KEY_HELD`). */
export const KEY_HELD = "key-held";

const HEX = /^(?:[0-9a-f]{2})*$/;
const NAME = accountNamePattern;
/** Bytes as a plugin's arguments carry them (hex, or a list of numbers), as lowercase hex of exactly one of `sizes` bytes. */
const hexOf = (value: unknown, sizes: number[]): string | undefined => {
    const hex =
        typeof value === "string"
            ? value.toLowerCase()
            : Array.isArray(value) && value.every((b) => Number.isInteger(b) && b >= 0 && b <= 255)
              ? (value as number[]).map((b) => b.toString(16).padStart(2, "0")).join("")
              : undefined;
    return hex !== undefined && HEX.test(hex) && sizes.includes(hex.length / 2) ? hex : undefined;
};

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
 * `firstContact`: the other account's published first-contact key AS THIS HOST READ IT from the chain (hex, 65
 * bytes); no argument is one. `kind`: the kind of key the app declared on this device. `nonce`: 16 fresh random
 * bytes of this host's, as hex; no argument is one. An answer is opened only if it names the ask the plugin says
 * this device made (its first 16 bytes).
 */
export const keyAskRequest = (method: KeyAskMethod, args: unknown, given: { firstContact?: string; kind?: 1 | 2; nonce?: string }): KeyAskRequest | string => {
    const names = keyAskNames(method, args);
    if (typeof names === "string") return names;
    const { other, app } = names;
    const { ask, answer } = (args ?? {}) as Record<string, unknown>;
    const asked = method === "key_ask" ? "" : hexOf(ask, [49]);
    if (asked === undefined) return "an ask is 49 bytes";
    if (method === "key_answer") return given.kind === 1 || given.kind === 2 ? { op: "ks/key-answer", app, kind: given.kind, ask: asked } : "no kind of key";
    const firstContact = hexOf(given.firstContact, [65]);
    if (firstContact === undefined) return "a published first-contact key is 65 bytes";
    if (method === "key_ask") {
        const random = hexOf(given.nonce, [16]);
        return random === undefined ? "no random bytes" : { op: "ks/key-ask", to: other, firstContact, app, nonce: random };
    }
    const answered = hexOf(answer, [66, 98]);
    if (answered === undefined) return "an answer is 66 or 98 bytes";
    if (!answered.startsWith(asked.slice(0, 32))) return "not an answer to that ask";
    return { op: "ks/key-answer-open", from: other, firstContact, app, answer: answered };
};

/**
 * AN ACCOUNT'S PUBLISHED FIRST-CONTACT KEY, read from the directory by this host (hex, 65 bytes); undefined: it has
 * published none, or the answer is not one. `query`: the directory's answer to a query text, as text.
 */
export const firstContactOf = async (query: (text: string) => Promise<string>, account: string): Promise<string | undefined> => {
    if (!NAME.test(account)) return undefined;
    const said = JSON.parse(await query(`query { account(account: ${JSON.stringify(account)}) { account state firstContact } }`)) as { data?: { account?: { account?: unknown; state?: unknown; firstContact?: unknown } } };
    const row = said?.data?.account;
    return row?.account === account && row.state === "first-contact" ? hexOf(row.firstContact, [65]) : undefined;
};

/**
 * What the plugin is answered from what the vault's frame said: a value of exactly the size the operation makes,
 * and nothing else of the answer. A refusal THROWS the failure in this side's own words.
 */
export const keyAskAnswer = (request: KeyAskRequest, said: VaultSaid): KeyAskAnswer => {
    const not = () => new Error(failure("host", "the vault's answer was not understood"));
    if (!said.ok) {
        if (said.code === "locked" || said.code === "not-here") throw new Error(failure("vault-locked", "your vault is locked or not on this device: no ask is made, answered or opened"));
        throw new Error(failure("host", said.code === "invalid-input" ? "the vault refused the request as malformed" : "the vault could not be asked"));
    }
    const value = (said.value ?? {}) as Record<string, unknown>;
    if (request.op === "ks/key-ask") {
        if (typeof value.ask === "string" && value.ask.length === 98 && HEX.test(value.ask) && value.ask.startsWith(request.nonce)) return { ask: value.ask, first_contact: request.firstContact };
        throw not();
    }
    if (request.op === "ks/key-answer") {
        // (An answer names the ask it answers: its first 16 bytes are the ask's.)
        const size = request.kind === 1 ? 132 : 196;
        if (typeof value.answer === "string" && value.answer.length === size && HEX.test(value.answer) && value.answer.startsWith(request.ask.slice(0, 32))) return value.answer;
        throw not();
    }
    if (value.opened === false) return { opened: false, kind: 0, key: "", first_contact: "" };
    const { kind, key } = value;
    // (The kind is the answer's length, and the key is of that kind's size: the vault checked the point.)
    if (value.opened === true && (kind === 1 || kind === 2) && kind === (request.answer.length === 132 ? 1 : 2) && typeof key === "string" && key.length === (kind === 1 ? 66 : 130) && HEX.test(key))
        return { opened: true, kind, key, first_contact: request.firstContact };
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

    private key(request: KeyAskRequest): string | undefined {
        if (request.op === "ks/key-answer") return `${request.app}/${request.kind}/${request.ask}`;
        if (request.op === "ks/key-answer-open") return `${request.from}/${request.app}/${request.firstContact}/${request.answer}`;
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
