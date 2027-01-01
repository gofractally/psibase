// HOW THE KEY STORE'S MESSAGES CARRY BYTES (the `ks/...` messages between Supervisor's frame and the vault's frame;
// keystore.ts `KeyStoreOp`).
//
// A digest, a public key, a signature, a sealed block: each travels as BYTES, a Uint8Array, as a browser hands one
// from window to window. The number of a child key travels as a number (a bigint: it goes up to 2^64 - 1). Four
// things are here, and nothing of the browser or of the vault's store, so that Supervisor shares this file as it
// shares keystore-codec.ts:
//
//   THE READER      bytes are taken as bytes and held to their size. TEXT WHERE BYTES BELONG IS REFUSED IN WORDS,
//                   NEVER CONVERTED: no hex is read at this door.
//   THE TABLE       which member of which message is bytes, and of which sizes.
//   THE DOOR'S TEXT `toWire` and `fromWire`, for the one who makes a `ks/` request out of ANOTHER protocol's text (a
//                   plugin's arguments, a page's request, a key read from the chain as hex): turned once, there, and
//                   text that is not that protocol's is refused there, before anything is posted.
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

const HEX = /^(?:[0-9a-f]{2})*$/;
const DECIMAL = /^[1-9][0-9]{0,19}$/;
const bytesOfHex = (text: string): Uint8Array => Uint8Array.from(text.match(/../g) ?? [], (b) => parseInt(b, 16));
const hexOfBytes = (value: Uint8Array): string => Array.from(value, (b) => b.toString(16).padStart(2, "0")).join("");

/** A text member as the message carries it, or the door's refusal. `where`: the member's place in the request. */
const sent = (field: Field, value: unknown, where: string): unknown => {
    switch (field.is) {
        case "bytes":
            if (typeof value !== "string" || !HEX.test(value) || (field.lengths && !field.lengths.includes(value.length / 2)))
                throw new TextRefusal(`${where}: ${field.what} is hex text, two small letters a byte${field.lengths ? `, of ${sizes(field.lengths)} bytes` : ""}`);
            return bytesOfHex(value);
        case "child":
            if (typeof value !== "string" || !DECIMAL.test(value) || BigInt(value) > MOST_CHILD) throw new TextRefusal(`${where}: a child is a decimal number from 1 to 2^64 - 1`);
            return BigInt(value);
        case "list":
            // (What is no list is the vault's to refuse: how many items a request holds is its rule.)
            return Array.isArray(value) ? value.map((item, at) => sent(field.of, item, `${where}[${at}]`)) : value;
        case "members":
            return each(field.of, value, (inner, member, name) => sent(inner, member, `${where}.${name}`));
    }
};
/** (A member that is not there, undefined or null, is passed by: which members a request must have is the vault's rule.) */
const each = (fields: Record<string, Field>, value: unknown, turn: (field: Field, value: unknown, name: string) => unknown): unknown => {
    if (typeof value !== "object" || value === null || Array.isArray(value)) return value;
    const out: Record<string, unknown> = { ...(value as Record<string, unknown>) };
    for (const [name, field] of Object.entries(fields)) if (out[name] !== undefined && out[name] !== null) out[name] = turn(field, out[name], name);
    return out;
};
const fieldsOf = (op: unknown): { request?: Record<string, Field>; answer?: Record<string, Field> } | undefined =>
    typeof op === "string" && Object.prototype.hasOwnProperty.call(KS_FIELDS, op) ? (KS_FIELDS as Record<string, { request?: Record<string, Field>; answer?: Record<string, Field> }>)[op] : undefined;

/**
 * The request as the message carries it: every member the table names, from its hex or its decimal. A new object;
 * the one handed in is not changed. THROWS A `TextRefusal` where a member the table names is not that member's
 * text: the door answers its caller with it and posts nothing.
 */
export const toWire = (request: Record<string, unknown>): Record<string, unknown> => {
    const fields = fieldsOf(request.op)?.request;
    return fields ? (each(fields, request, sent) as Record<string, unknown>) : { ...request };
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
 * An answer as the door's protocol has it: every member the table names, as hex. A MEMBER THAT SHOULD BE BYTES AND
 * IS NOT (text; bytes of another size) IS LEFT OUT, never converted: whoever reads the answer then says it was not
 * understood, in its own words.
 */
export const fromWire = (op: string, value: unknown): unknown => {
    const fields = fieldsOf(op)?.answer;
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
