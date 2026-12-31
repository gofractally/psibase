// HOW THE KEY STORE'S MESSAGES CARRY BYTES (the `ks/...` messages between Supervisor's frame and the vault's frame;
// keystore.ts `KeyStoreOp`), and an app's requests about the keys under its own sub-seeds (answer.ts `Op`).
//
// A digest, a public key, a signature, a sealed block: each travels as BYTES, a Uint8Array, as a browser hands one
// from window to window. The number of a child key travels as a number (a bigint: it goes up to 2^64 - 1). Four
// things are here, and nothing of the browser or of the vault's store, so that Supervisor shares this file as it
// shares keystore-codec.ts:
//
//   THE READER      bytes are taken as bytes and held to their size. TEXT WHERE BYTES BELONG IS REFUSED IN WORDS,
//                   NEVER CONVERTED: no hex is read at this door.
//   THE TABLE       which member of which message is bytes, and of which sizes.
//   THE DOOR'S TEXT `toWire` and `fromWire`, for the one who makes a request out of ANOTHER protocol's text (a
//                   page's request, the older plugin interface's JSON): turned once, there, and text that is not
//                   that protocol's is refused there, before anything is posted.
//   THE WAY OUT     `forPost`: what a frame posts to the other origin holds no typed array that is a window onto a
//                   larger buffer.

/** What this file refuses: the vault says it as `invalid-input`. The words never repeat the value. */
export class WireRefusal extends Error {
    constructor(message: string) {
        super(message);
        this.name = "WireRefusal";
    }
}

const typedArrayTag = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(Uint8Array.prototype), Symbol.toStringTag)!.get as (this: unknown) => string | undefined;
/**
 * Which kind of typed array `value` is ("Uint8Array", ...), or undefined: it is none. READ FROM THE VALUE ITSELF, so
 * an array made in another window of the same origin is known for what it is, where `instanceof` says no.
 */
export const typedArrayKind = (value: unknown): string | undefined => typedArrayTag.call(value);
export const isBytes = (value: unknown): value is Uint8Array => typedArrayKind(value) === "Uint8Array";
const kindOf = (value: unknown): string => Object.prototype.toString.call(value).slice(8, -1);

const sizes = (lengths: readonly number[]) => (lengths.length === 1 ? `${lengths[0]}` : `${lengths.slice(0, -1).join(", ")} or ${lengths[lengths.length - 1]}`);

const read = (value: unknown, what: string, lengths?: readonly number[]): Uint8Array => {
    const sent = lengths ? `${sizes(lengths)} bytes` : "bytes";
    if (typeof value === "string") throw new WireRefusal(`${what} is text: it is sent as ${sent}`);
    if (!isBytes(value)) {
        const kind = kindOf(value);
        if (kind === "ArrayBuffer" || kind === "SharedArrayBuffer") throw new WireRefusal(`${what} is ${kind === "ArrayBuffer" ? "an" : "a"} ${kind}: it is sent as a Uint8Array`);
        throw new WireRefusal(`${what} is not bytes`);
    }
    if (lengths && !lengths.includes(value.length)) throw new WireRefusal(`${what} is ${sent}: ${value.length} came`);
    // A NEW ARRAY OF EXACTLY THESE BYTES, of this window: an array that is a window onto a larger buffer is taken by
    // its own bytes and nothing beside them is read (never `.buffer`).
    return new Uint8Array(value);
};

/**
 * EXACTLY N BYTES (or one of a few sizes): the bytes of `value` in a new array of their own, or a refusal in words.
 * Refused: text (hex of the right size too), an ArrayBuffer, anything that is not a Uint8Array, and a Uint8Array of
 * another size.
 */
export const bytesExactly = (value: unknown, lengths: number | readonly number[], what: string): Uint8Array => read(value, what, typeof lengths === "number" ? [lengths] : lengths);
/** Bytes of any size (whoever uses them holds them to their bound): the same refusals but the size. */
export const bytesOfAnySize = (value: unknown, what: string): Uint8Array => read(value, what);

/** The number of a child key: 1 to 2^64 - 1. */
export const MOST_CHILD = (1n << 64n) - 1n;
/** ONE FORM: a bigint. Its decimal text and a plain number (which is exact only to 2^53 - 1) are refused in words. */
export const childOf = (value: unknown): bigint => {
    if (typeof value === "string") throw new WireRefusal("a child is text: it is sent as a number (a bigint) from 1 to 2^64 - 1");
    if (typeof value === "number") throw new WireRefusal("a child is a plain number: it is sent as a bigint from 1 to 2^64 - 1");
    if (typeof value !== "bigint" || value < 1n || value > MOST_CHILD) throw new WireRefusal("a child is a number from 1 to 2^64 - 1");
    return value;
};

// ------------------------------------------------------------ the table

export type BytesField = { is: "bytes"; what: string; lengths?: readonly number[] };
export type ChildField = { is: "child" };
export type ListField<T extends Field = Field> = { is: "list"; of: T };
export type MembersField<T extends Record<string, Field> = Record<string, Field>> = { is: "members"; of: T };
export type Field = BytesField | ChildField | { is: "list"; of: Field } | { is: "members"; of: Record<string, Field> };

const bytes = (what: string, ...lengths: number[]): BytesField => ({ is: "bytes", what, ...(lengths.length ? { lengths } : {}) });
const list = <T extends Field>(of: T): ListField<T> => ({ is: "list", of });
const members = <T extends Record<string, Field>>(of: T): MembersField<T> => ({ is: "members", of });
const child: ChildField = { is: "child" };

/**
 * A public key as DER SubjectPublicKeyInfo, on secp256k1 or P-256, its point compressed or not: 23 or 26 bytes up
 * to the point (keystore-codec.ts `SPKI_UNCOMPRESSED`), and a point of 33 or 65.
 */
export const KEY_LENGTHS = [56, 59, 88, 91] as const;
const key = bytes("a public key", ...KEY_LENGTHS);
const root = bytes("a root", 65);
const context = bytes("a context");
const firstContact = bytes("a first-contact key", 65);
const expected = bytes("the expected key", 33);

/**
 * EVERY MEMBER OF A `ks/` MESSAGE THAT IS BYTES OR THE CHILD'S NUMBER, in the request and in the answer. A size is
 * said where the member has one (or a few); a member with a bound and no one size (a context, data, a sealed block,
 * a record) is held to it by whoever uses it. What is not named here is text or a small number by nature and
 * crosses as it is: names, labels, a PEM key, the signed statement, `kind`, a module's bytes (always bytes).
 */
export const KS_FIELDS = {
    "ks/sign": { request: { digest: bytes("a digest", 32), publicKey: key }, answer: { signature: bytes("a signature", 64) } },
    "ks/seal": { request: { data: bytes("the data") }, answer: { sealed: bytes("the sealed data") } },
    "ks/open": { request: { sealed: bytes("the sealed data") }, answer: { data: bytes("the data") } },
    "ks/roots": { answer: { enc: root, sig: root } },
    "ks/app-public": { request: { roots: members({ enc: root, sig: root }) }, answer: { enc: bytes("a public key", 33), sig: bytes("a public key", 33) } },
    "ks/app-decap": {
        request: { expected, key: members({ child }), items: list(members({ eph: bytes("a one-time key", 33), context })) },
        answer: { secrets: list(bytes("a box's secret", 32)) },
    },
    "ks/account-keys": { answer: { firstContact } },
    "ks/key-ask": { request: { firstContact, nonce: bytes("an ask's random bytes", 16) }, answer: { ask: bytes("an ask", 49) } },
    "ks/key-answer": { request: { ask: bytes("an ask", 49) }, answer: { answer: bytes("an answer", 66, 98) } },
    "ks/key-answer-open": { request: { firstContact, answer: bytes("an answer", 66, 98) }, answer: { key: bytes("a public key", 33, 65) } },
    "ks/app-pub": { answer: { key: bytes("a public key", 33) } },
    "ks/app-xpub": { answer: { key: bytes("an extended public key", 65) } },
    "ks/child-public": { request: { xpub: bytes("an extended public key", 65), child }, answer: { key: bytes("a public key", 33) } },
    "ks/app-sign": { request: { expected, items: list(members({ digest: bytes("a digest", 32), context })) }, answer: { signatures: list(bytes("a signature", 64)) } },
    "ks/sealed-run": {
        request: { hash: bytes("the module's hash", 32), records: list(bytes("a record")), args: bytes("the arguments") },
        answer: { result: bytes("the result"), sealed: list(bytes("a record")) },
    },
    "ks/delete": { request: { publicKey: key } },
} satisfies Record<string, { request?: Record<string, Field>; answer?: Record<string, Field> }>;

/** A key under one of an app's own sub-seeds, as a wallet's request names it (answer.ts `WireRef`): its two byte members. */
const walletKey = members({ tweak: bytes("a tweak", 32), expected });
/**
 * THE SAME FOR WHAT AN APP ASKS ABOUT THE KEYS UNDER ITS OWN SUB-SEEDS (answer.ts `Op`: a wallet's public key, its
 * extended key, its signatures). They are no `ks/` messages and cross between the same two frames, so their bytes
 * cross as every other: a tweak, the expected key, what is signed, a public key and a signature, each of its one
 * size. The extended key is answered to the app as its standard text, which carries its own check: no row here.
 */
export const WALLET_FIELDS = {
    "public-key": { request: { key: walletKey }, answer: { publicKey: bytes("a public key", 33) } },
    "extended-public": { request: { key: walletKey } },
    sign: {
        request: { items: list(members({ key: walletKey, digest: bytes("a digest", 32), message: bytes("a message", 32) })) },
        answer: { signatures: list(bytes("a signature", 64)) },
    },
} satisfies Record<string, Row>;
/** The extended key as `ks/own` answers it: BIP32's serialization, 78 bytes. */
export const OWN_EXTENDED = bytes("an extended public key", 78);

type Row = { request?: Record<string, Field>; answer?: Record<string, Field> };
const named = (table: Record<string, Row>, op: unknown): Row | undefined => (typeof op === "string" && Object.prototype.hasOwnProperty.call(table, op) ? table[op] : undefined);
/** Whether `request` is one of a wallet's that the table names: the ones that hold bytes. */
export const isWalletRequest = (request: unknown): boolean => named(WALLET_FIELDS, (request as { op?: unknown } | null | undefined)?.op) !== undefined;
/**
 * THE ROW OF A REQUEST: its own operation's, in either table. `ks/own` carries a wallet's request for the app's
 * client plugin (answer.ts): its row is that request's row one level in, and its answer that request's answer, but
 * for the extended key, which it answers as bytes (`key`).
 */
export const rowOf = (request: unknown): Row | undefined => {
    const { op, request: inner } = (typeof request === "object" && request !== null ? request : {}) as { op?: unknown; request?: unknown };
    if (op !== "ks/own") return named(KS_FIELDS, op) ?? named(WALLET_FIELDS, op);
    const innerOp = (inner as { op?: unknown } | null | undefined)?.op;
    const wallet = named(WALLET_FIELDS, innerOp);
    if (!wallet) return undefined;
    const answer = innerOp === "extended-public" ? { key: OWN_EXTENDED } : wallet.answer;
    return { ...(wallet.request ? { request: { request: members(wallet.request) } } : {}), ...(answer ? { answer } : {}) };
};

/** The bytes of a member the table names, read as the table says. */
export const bytesAs = (field: BytesField, value: unknown): Uint8Array => read(value, field.what, field.lengths);

// ------------------------------------------------------ the door's text
//
// FOR THE DOOR THAT MAKES A `ks/` REQUEST OUT OF ANOTHER PROTOCOL'S TEXT, and for nothing else. Behind such a door
// the request is written as that protocol has it: bytes as hex, the child's number in decimal.
//
// ONE STRICT READING, THE SAME FOR EVERY MEMBER THE TABLE NAMES. Bytes: hex in small letters, two a byte, of the
// member's size where it has one (the empty text is no bytes, for a member with no one size). A child: decimal
// digits, 1 to 2^64 - 1, with no sign, no space and no zero in front. Nothing is half-read: a capital letter is not
// made small, nothing is cut off the ends.
//
// WHAT IS NOT THAT TEXT IS REFUSED HERE, BY THE DOOR (`TextRefusal`), in words that name the member and say what its
// text must be, and never repeat what came. No message is made of such a request: nothing of it is posted.

/** What the door refuses of another protocol's text. The door answers its caller with `code` and these words. */
export class TextRefusal extends WireRefusal {
    readonly code = "invalid-input";
    constructor(message: string) {
        super(message);
        this.name = "TextRefusal";
    }
}

/**
 * HOW A DOOR'S PROTOCOL WRITES HEX. `SMALL_LETTERS` is the one strict reading above. `EITHER_CASE` is for the older
 * plugin interface alone (`host:vault`), whose JSON is written by apps' plugins outside this tree, in either case:
 * that door reads capitals too, and is as strict in everything else.
 */
export type HexText = { is: RegExp; said: string };
export const SMALL_LETTERS: HexText = { is: /^(?:[0-9a-f]{2})*$/, said: "two small letters a byte" };
export const EITHER_CASE: HexText = { is: /^(?:[0-9a-fA-F]{2})*$/, said: "two digits a byte" };
const DECIMAL = /^[1-9][0-9]{0,19}$/;
const bytesOfHex = (text: string): Uint8Array => Uint8Array.from(text.match(/../g) ?? [], (b) => parseInt(b, 16));
const hexOfBytes = (value: Uint8Array): string => Array.from(value, (b) => b.toString(16).padStart(2, "0")).join("");

/** A text member as the message carries it, or the door's refusal. `where`: the member's place in the request. */
const sent = (hex: HexText) => {
    const turn = (field: Field, value: unknown, where: string): unknown => {
        switch (field.is) {
            case "bytes":
                if (typeof value !== "string" || !hex.is.test(value) || (field.lengths && !field.lengths.includes(value.length / 2)))
                    throw new TextRefusal(`${where}: ${field.what} is hex text, ${hex.said}${field.lengths ? `, of ${sizes(field.lengths)} bytes` : ""}`);
                return bytesOfHex(value);
            case "child":
                if (typeof value !== "string" || !DECIMAL.test(value) || BigInt(value) > MOST_CHILD) throw new TextRefusal(`${where}: a child is a decimal number from 1 to 2^64 - 1`);
                return BigInt(value);
            case "list":
                // (What is no list is the vault's to refuse: how many items a request holds is its rule.)
                return Array.isArray(value) ? value.map((item, at) => turn(field.of, item, `${where}[${at}]`)) : value;
            case "members":
                return each(field.of, value, (inner, member, name) => turn(inner, member, `${where}.${name}`));
        }
    };
    return turn;
};
/** (A member that is not there, undefined or null, is passed by: which members a request must have is the vault's rule.) */
const each = (fields: Record<string, Field>, value: unknown, turn: (field: Field, value: unknown, name: string) => unknown): unknown => {
    if (typeof value !== "object" || value === null || Array.isArray(value)) return value;
    const out: Record<string, unknown> = { ...(value as Record<string, unknown>) };
    for (const [name, field] of Object.entries(fields)) if (out[name] !== undefined && out[name] !== null) out[name] = turn(field, out[name], name);
    return out;
};

/**
 * The request as the message carries it: every member the table names, from its hex or its decimal. A new object;
 * the one handed in is not changed. THROWS A `TextRefusal` where a member the table names is not that member's
 * text: the door answers its caller with it and posts nothing. `hex`: how the door's protocol writes hex.
 */
export const toWire = (request: Record<string, unknown>, hex: HexText = SMALL_LETTERS): Record<string, unknown> => {
    const fields = rowOf(request)?.request;
    return fields ? (each(fields, request, sent(hex)) as Record<string, unknown>) : { ...request };
};

/** A byte member of an answer as text, read as strictly as the vault reads a request; undefined: it is not what the table says. */
const said = (field: Field, value: unknown): unknown => {
    switch (field.is) {
        case "bytes":
            return isBytes(value) && (!field.lengths || field.lengths.includes(value.length)) ? hexOfBytes(value) : undefined;
        case "child":
            return typeof value === "bigint" ? value.toString() : undefined;
        case "list": {
            if (!Array.isArray(value)) return undefined;
            const out = value.map((item) => said(field.of, item));
            return out.some((item) => item === undefined) ? undefined : out;
        }
        case "members":
            return typeof value === "object" && value !== null && !Array.isArray(value) ? each(field.of, value, said) : undefined;
    }
};

/**
 * The answer to `request` as the door's protocol has it: every member the table names, as hex in small letters. A
 * MEMBER THAT SHOULD BE BYTES AND IS NOT (text; bytes of another size) IS LEFT OUT, never converted: whoever reads
 * the answer then says it was not understood, in its own words.
 */
export const fromWire = (request: unknown, value: unknown): unknown => {
    const fields = rowOf(request)?.answer;
    if (!fields || typeof value !== "object" || value === null || Array.isArray(value)) return value;
    const out: Record<string, unknown> = { ...(value as Record<string, unknown>) };
    for (const [name, field] of Object.entries(fields)) {
        if (out[name] === undefined) continue;
        const text = said(field, out[name]);
        if (text === undefined) delete out[name];
        else out[name] = text;
    }
    return out;
};

// ------------------------------------------------------------ the way out
//
// A browser that copies a typed array to another window copies the whole buffer the array is a window onto, so every
// typed array a frame posts to the other origin is a new one of exactly its own size.
//
// BY CONSTRUCTION, NOT BY A LIST OF MEMBERS: at the one place a frame posts to the other origin the WHOLE message is
// walked, at any depth, and every typed array in it is replaced. What the walk cannot make so is refused, and then
// nothing of the message is posted: a bare ArrayBuffer or SharedArrayBuffer, a DataView, and anything that is not a
// plain value, a list, a plain object or a typed array (a thing the walk cannot look into could hold an array).
// Whoever posts what this answers passes NO TRANSFER LIST.

const walk = (value: unknown, where: string, above: object[]): unknown => {
    if (value === null || typeof value !== "object") return value;
    const kind = typedArrayKind(value);
    // (A new array of this window, of the same kind, with the bytes this one shows and no others.)
    if (kind !== undefined) return new (globalThis as unknown as Record<string, new (from: unknown) => unknown>)[kind](value);
    const tag = kindOf(value);
    if (ArrayBuffer.isView(value) || tag === "ArrayBuffer" || tag === "SharedArrayBuffer") {
        const what = ArrayBuffer.isView(value) ? "a DataView" : tag === "ArrayBuffer" ? "an ArrayBuffer" : "a SharedArrayBuffer";
        throw new WireRefusal(`${where} is ${what}: bytes are posted as a Uint8Array of their own size, and nothing was posted`);
    }
    if (above.includes(value)) throw new WireRefusal(`${where} holds itself: nothing was posted`);
    const inside = [...above, value];
    if (Array.isArray(value)) return value.map((item, at) => walk(item, `${where}[${at}]`, inside));
    if (tag !== "Object") throw new WireRefusal(`${where} is neither a plain value, a list, a plain object nor a typed array (it is: ${tag}), and nothing was posted`);
    return Object.fromEntries(Object.entries(value).map(([name, member]) => [name, walk(member, `${where}.${name}`, inside)]));
};

/**
 * What is posted in `message`'s place: the same values, and every typed array at any depth a new one of exactly its
 * own size. Throws a refusal in words where the message holds what cannot be made so; then nothing of it is posted.
 */
export const forPost = <T>(message: T): T => walk(message, "the message", []) as T;

/**
 * THE WORDS FOR A MESSAGE THAT WAS NOT POSTED, for the one who asked. The walk's own refusal is said as it is: it
 * names the member and never repeats a value. WHERE THE BROWSER REFUSED THE POST the words are this file's: the walk
 * lets a plain value through, and a function or a symbol is one that no browser copies to another window; what the
 * browser says of it may repeat the value, and is not passed on.
 */
export const notPosted = (refusal: unknown): string => (refusal instanceof WireRefusal ? refusal.message : "the message cannot be copied to another window, and nothing was posted");
