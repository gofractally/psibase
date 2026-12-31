// @vitest-environment node
// HOW THE KEY STORE'S MESSAGES CARRY BYTES (keystore-wire.ts), each part by itself: the reader, the child's number,
// the table, the door's text, the way out. What the vault's door does with them is held in keystore-strict.test.ts
// and ks-text-form-record.test.ts; what the frame posts, in frame.test.ts.
import { runInNewContext } from "node:vm";

import { describe, expect, it } from "vitest";

import { EITHER_CASE, type Field, KEY_LENGTHS, KS_FIELDS, MOST_CHILD, TextRefusal, WALLET_FIELDS, WireRefusal, bytesExactly, bytesOfAnySize, childOf, forPost, fromWire, isWalletRequest, toWire } from "./keystore-wire";

const hex = (bytes: Uint8Array) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
/** `length` bytes, each different from the one before it and none of them `ee`. */
const some = (length: number, from = 1) => Uint8Array.from({ length }, (_, i) => (from + i * 7) % 0xe0);
/** What lies beside an answer in a buffer it was cut out of. */
const BESIDE = 0xee;
/** `bytes` as an array that is a window onto a larger buffer: 16 other bytes before it and 8 after. */
const cutOut = (bytes: Uint8Array): Uint8Array => {
    const whole = new Uint8Array(bytes.length + 24).fill(BESIDE);
    whole.set(bytes, 16);
    return whole.subarray(16, 16 + bytes.length);
};
/** An array made in another window: `instanceof Uint8Array` says no of it here. */
const ofAnotherWindow = (bytes: number[]): Uint8Array => runInNewContext(`new Uint8Array(${JSON.stringify(bytes)})`) as Uint8Array;
/** The words `run` is refused with. */
const refusal = (run: () => unknown): string => {
    try {
        run();
    } catch (e) {
        if (e instanceof WireRefusal) return e.message;
        throw e;
    }
    return "NOT REFUSED";
};
/** Every typed array in `value`, at any depth. */
const arraysIn = (value: unknown): Uint8Array[] => {
    if (ArrayBuffer.isView(value)) return [value as Uint8Array];
    if (value === null || typeof value !== "object") return [];
    return (Array.isArray(value) ? value : Object.values(value)).flatMap(arraysIn);
};
/** Whether the array has a buffer of its own, of exactly its size. */
const ownBuffer = (array: Uint8Array) => array.byteOffset === 0 && array.buffer.byteLength === array.byteLength;

describe("THE READER: bytes are taken as bytes and held to their size", () => {
    it("an array that is a window onto a larger buffer is taken by ITS OWN BYTES, into a new array of exactly that size", () => {
        const bytes = some(32);
        const view = cutOut(bytes);
        const read = bytesExactly(view, 32, "a digest");
        expect(hex(read)).toBe(hex(bytes));
        expect(ownBuffer(read)).toBe(true);
        expect(hex(bytesOfAnySize(cutOut(some(5)), "the data"))).toBe(hex(some(5)));
    });

    it("an array made in another window is read as the bytes it is, into an array of this window", () => {
        const other = ofAnotherWindow([1, 2, 3, 4]);
        // (What makes this a test of anything: this window's `instanceof` does not know the array.)
        expect(other instanceof Uint8Array).toBe(false);
        const read = bytesExactly(other, 4, "an ask");
        expect(read instanceof Uint8Array).toBe(true);
        expect(hex(read)).toBe("01020304");
    });

    it("TEXT WHERE BYTES BELONG IS REFUSED IN WORDS AND NEVER CONVERTED, and so is everything else that is no Uint8Array of the size", () => {
        const digest = (value: unknown) => refusal(() => bytesExactly(value, 32, "a digest"));
        // (Hex of the right size is text all the same.)
        expect(digest("11".repeat(32))).toBe("a digest is text: it is sent as 32 bytes");
        expect(digest("")).toBe("a digest is text: it is sent as 32 bytes");
        expect(digest(new ArrayBuffer(32))).toBe("a digest is an ArrayBuffer: it is sent as a Uint8Array");
        expect(digest(new SharedArrayBuffer(32))).toBe("a digest is a SharedArrayBuffer: it is sent as a Uint8Array");
        for (const other of [Array.from(some(32)), new Uint16Array(16), new Uint8ClampedArray(32), new DataView(new ArrayBuffer(32)), { length: 32 }, 7, 7n, null, undefined]) expect(digest(other)).toBe("a digest is not bytes");
        expect(digest(some(31))).toBe("a digest is 32 bytes: 31 came");
        expect(digest(some(33))).toBe("a digest is 32 bytes: 33 came");
        expect(digest(new Uint8Array(0))).toBe("a digest is 32 bytes: 0 came");
        expect(refusal(() => bytesExactly(some(57), KEY_LENGTHS, "a public key"))).toBe("a public key is 56, 59, 88 or 91 bytes: 57 came");
        expect(refusal(() => bytesExactly(some(66), [66, 98], "an answer"))).toBe("NOT REFUSED");
        expect(refusal(() => bytesExactly(some(67), [66, 98], "an answer"))).toBe("an answer is 66 or 98 bytes: 67 came");
        expect(refusal(() => bytesOfAnySize("00", "the data"))).toBe("the data is text: it is sent as bytes");
        expect(refusal(() => bytesOfAnySize(new Uint8Array(0), "the data"))).toBe("NOT REFUSED");
    });
});

describe("THE CHILD'S NUMBER: one form, a bigint from 1 to 2^64 - 1", () => {
    it("is taken as it is", () => {
        expect([childOf(1n), childOf(7n), childOf(MOST_CHILD)]).toEqual([1n, 7n, 18446744073709551615n]);
    });
    it("its decimal text and a plain number are refused in words, and so is a number outside 1 to 2^64 - 1", () => {
        const child = (value: unknown) => refusal(() => childOf(value));
        expect(child("7")).toBe("a child is text: it is sent as a number (a bigint) from 1 to 2^64 - 1");
        expect(child(7)).toBe("a child is a plain number: it is sent as a bigint from 1 to 2^64 - 1");
        for (const other of [0n, -1n, MOST_CHILD + 1n, null, undefined, {}, some(8)]) expect(child(other)).toBe("a child is a number from 1 to 2^64 - 1");
    });
});

// ------------------------------------------------------------ by the table
//
// A message made by the table, twice: as it is carried (bytes, a bigint) and as the text another protocol has it in
// (hex, decimal). The bytes of each member differ from every other member's, so that two members changing places show.

type Made = { carried: unknown; text: unknown };
const maker = () => {
    let n = 0;
    const make = (field: Field): Made => {
        switch (field.is) {
            case "bytes": {
                const bytes = some(field.lengths?.[0] ?? 5, ++n);
                return { carried: bytes, text: hex(bytes) };
            }
            case "child":
                return { carried: MOST_CHILD - 3n, text: "18446744073709551612" };
            case "list": {
                const items = [make(field.of), make(field.of)];
                return { carried: items.map((item) => item.carried), text: items.map((item) => item.text) };
            }
            case "members":
                return all(field.of);
        }
    };
    const all = (fields: Record<string, Field>): Made => {
        const made = Object.entries(fields).map(([name, field]) => [name, make(field)] as const);
        return { carried: Object.fromEntries(made.map(([name, m]) => [name, m.carried])), text: Object.fromEntries(made.map(([name, m]) => [name, m.text])) };
    };
    return all;
};
/** Both tables: the key store's messages, and a wallet's three requests. */
const TABLE = { ...KS_FIELDS, ...WALLET_FIELDS } as Record<string, { request?: Record<string, Field>; answer?: Record<string, Field> }>;
const REQUESTS = Object.entries(TABLE).flatMap(([op, fields]) => (fields.request ? [[op, fields.request] as const] : []));
const ANSWERS = Object.entries(TABLE).flatMap(([op, fields]) => (fields.answer ? [[op, fields.answer] as const] : []));

describe("THE TABLE: which member of which message is bytes or the child's number", () => {
    it("names 52 members: 32 of a request and 20 of an answer; 2 of them are the child's number, the others bytes", () => {
        const leaves = (field: Field): string[] => (field.is === "list" ? leaves(field.of) : field.is === "members" ? Object.values(field.of).flatMap(leaves) : [field.is]);
        const of = (side: (readonly [string, Record<string, Field>])[]) => side.flatMap(([, fields]) => Object.values(fields).flatMap(leaves));
        expect({ request: of(REQUESTS).length, answer: of(ANSWERS).length, child: [...of(REQUESTS), ...of(ANSWERS)].filter((is) => is === "child").length }).toEqual({ request: 32, answer: 20, child: 2 });
    });
});

describe("THE DOOR'S TEXT: a request made out of another protocol's text is turned once, by the table (`toWire`)", () => {
    it.each(REQUESTS)("%s: every member the table names becomes bytes or a bigint, at any depth; nothing else of the request changes, and the one handed in is not changed", (op, fields) => {
        const made = maker()(fields);
        // (`note`: text that is hex, in a member the table does not name.)
        const rest = { op, account: "bob", note: "11" };
        const text = { ...rest, ...(made.text as object) };
        const before = structuredClone(text);
        expect(toWire(text)).toEqual({ ...rest, ...(made.carried as object) });
        expect(text).toEqual(before);
    });

    it("a member that is not there (undefined, null) is passed by, and so is what is no list where a list belongs: those are the vault's to refuse", () => {
        expect(toWire({ op: "ks/app-sign", expected: undefined, items: "11" })).toEqual({ op: "ks/app-sign", expected: undefined, items: "11" });
        expect(toWire({ op: "ks/app-public", roots: null })).toEqual({ op: "ks/app-public", roots: null });
        expect(toWire({ op: "ks/app-sign", items: [null, { digest: null, context: "11" }] })).toEqual({ op: "ks/app-sign", items: [null, { digest: null, context: new Uint8Array([0x11]) }] });
    });

    it("a request the table does not name is handed on as it is, in a new object", () => {
        const request = { op: "ks/import", privateKey: "11", publicKey: "22" };
        const sent = toWire(request);
        expect(sent).toEqual(request);
        expect(sent).not.toBe(request);
        expect(toWire({ op: 7, digest: "11" })).toEqual({ op: 7, digest: "11" });
    });
});

// ----------------------------------------------- text that is not the member's
//
// THE DOOR READS A MEMBER'S TEXT ONE WAY: bytes as hex in small letters, two a byte, of the member's size; a child as
// a decimal number from 1 to 2^64 - 1 with no zero in front. Each form of text below is answered as its last column
// says: "taken" with what was read, or the code it is refused with. No message is made of a text the door refuses.

type Member = { asked: (text: unknown) => Record<string, unknown>; read: (sent: Record<string, unknown>) => unknown };
const items = (sent: Record<string, unknown>) => (sent.items as Record<string, unknown>[])[0];
/** A member of one size (32 bytes), one of no one size, and the child's number. */
const DIGEST: Member = { asked: (text) => ({ op: "ks/app-sign", items: [{ digest: text, context: "" }] }), read: (sent) => items(sent).digest };
const CONTEXT: Member = { asked: (text) => ({ op: "ks/app-sign", items: [{ digest: "ab".repeat(32), context: text }] }), read: (sent) => items(sent).context };
const CHILD: Member = { asked: (text) => ({ op: "ks/child-public", xpub: "ab".repeat(65), child: text }), read: (sent) => sent.child };

/** What the door makes of a request: how its member was taken, or the code the door refused with. */
const door = (request: Record<string, unknown>, read: Member["read"] = () => "the request"): string => {
    try {
        const got = read(toWire(request));
        if (typeof got === "bigint") return `taken: the number ${got}`;
        return got instanceof Uint8Array ? `taken: ${got.length} bytes, the first ${hex(got.subarray(0, 1)) || "none"}` : `taken: ${String(got)}`;
    } catch (e) {
        if (e instanceof TextRefusal) return e.code;
        throw e;
    }
};

const FORMS: [form: string, member: Member, text: string, said: string][] = [
    ["small letters, the member's size", DIGEST, "ab".repeat(32), "taken: 32 bytes, the first ab"],
    ["small letters, a member of no one size", CONTEXT, "ab".repeat(31), "taken: 31 bytes, the first ab"],
    ["capital letters", DIGEST, "AB".repeat(32), "invalid-input"],
    ["capital letters, a member of no one size", CONTEXT, "AB".repeat(32), "invalid-input"],
    ["one capital letter among small ones", DIGEST, `aB${"ab".repeat(31)}`, "invalid-input"],
    ["an odd number of letters", DIGEST, "ab".repeat(32).slice(1), "invalid-input"],
    ["an odd number of letters, a member of no one size", CONTEXT, "abc", "invalid-input"],
    ["a letter that is no hex", DIGEST, `zz${"ab".repeat(31)}`, "invalid-input"],
    ["a letter that is no hex, a member of no one size", CONTEXT, "zz", "invalid-input"],
    ["0x in front, the letters the member's size", DIGEST, `0x${"ab".repeat(31)}`, "invalid-input"],
    ["0x in front of the member's bytes", DIGEST, `0x${"ab".repeat(32)}`, "invalid-input"],
    ["a space in front, a member of no one size", CONTEXT, " abc", "invalid-input"],
    ["a space after, a member of no one size", CONTEXT, "abc ", "invalid-input"],
    ["the right letters, a byte too few", DIGEST, "ab".repeat(31), "invalid-input"],
    ["the right letters, a byte too many", DIGEST, "ab".repeat(33), "invalid-input"],
    ["the empty text", DIGEST, "", "invalid-input"],
    ["the empty text, a member of no one size", CONTEXT, "", "taken: 0 bytes, the first none"],
    ["a child, the least", CHILD, "1", "taken: the number 1"],
    ["a child, the most", CHILD, "18446744073709551615", "taken: the number 18446744073709551615"],
    ["a child 0", CHILD, "0", "invalid-input"],
    ["a child with zeros in front", CHILD, "007", "invalid-input"],
    ["a child one above 2^64 - 1", CHILD, "18446744073709551616", "invalid-input"],
    ["a child of twenty nines", CHILD, "99999999999999999999", "invalid-input"],
    ["a child of 21 digits", CHILD, "100000000000000000000", "invalid-input"],
    ["a child with a plus", CHILD, "+1", "invalid-input"],
    ["a child with a minus", CHILD, "-1", "invalid-input"],
    ["a child with a space in front", CHILD, " 1", "invalid-input"],
    ["a child with a space after", CHILD, "1 ", "invalid-input"],
    ["a child with a point", CHILD, "1.0", "invalid-input"],
    ["a child with an exponent", CHILD, "1e3", "invalid-input"],
    ["a child in hex", CHILD, "0x10", "invalid-input"],
    ["a child, the empty text", CHILD, "", "invalid-input"],
];

/** A public key's text of a right size (88 bytes): the door looks at its letters and its size, not at the key. */
const KEY_TEXT = "ab".repeat(88);
// THE MEMBERS NO DOOR HANDS SUCH A TEXT: a page's seal door lets nothing but small-letter hex through, and a signing
// request and a key's deletion are made of bytes by the code that holds them, through no door. They are read like
// every other member all the same: one reading, one code.
const NO_DOOR_REACHES: [form: string, request: Record<string, unknown>][] = [
    ["ks/sign, the digest in capital letters", { op: "ks/sign", digest: "AB".repeat(32), publicKey: KEY_TEXT }],
    ["ks/sign, the public key in capital letters", { op: "ks/sign", digest: "ab".repeat(32), publicKey: KEY_TEXT.toUpperCase() }],
    ["ks/seal, the data in capital letters", { op: "ks/seal", data: "AB" }],
    ["ks/open, the sealed data in capital letters", { op: "ks/open", sealed: "AB" }],
    ["ks/delete, the public key in capital letters", { op: "ks/delete", publicKey: KEY_TEXT.toUpperCase() }],
    ["ks/sign, a digest of an odd number of letters", { op: "ks/sign", digest: "ab".repeat(32).slice(1), publicKey: KEY_TEXT }],
    ["ks/sign, a digest with a letter that is no hex", { op: "ks/sign", digest: `zz${"ab".repeat(31)}`, publicKey: KEY_TEXT }],
    ["ks/delete, a public key of an odd number of letters", { op: "ks/delete", publicKey: KEY_TEXT.slice(1) }],
    ["ks/delete, a public key with a letter that is no hex", { op: "ks/delete", publicKey: `zz${KEY_TEXT.slice(2)}` }],
];

/** The door's refusal of a request, whole. */
const refused = (request: Record<string, unknown>): { code: string; words: string } => {
    try {
        toWire(request);
    } catch (e) {
        if (e instanceof TextRefusal) return { code: e.code, words: e.message };
        throw e;
    }
    return { code: "NOT REFUSED", words: "" };
};

describe("THE DOOR'S TEXT: text that is not the member's is refused BY THE DOOR, and no message is made of it", () => {
    it("ONE ROW A FORM: small-letter hex of the member's size and a child's decimal number are taken; every other form is `invalid-input`", () => {
        const now = FORMS.map(([form, member, text]) => [form, door(member.asked(text), member.read)]);
        expect(now).toEqual(FORMS.map(([form, , , said]) => [form, said]));
    });

    it("THE MEMBERS NO DOOR HANDS SUCH A TEXT (a signing request's, a seal's, a deletion's) are read the same: capital letters, an odd number of letters and a letter that is no hex are `invalid-input`", () => {
        const now = NO_DOOR_REACHES.map(([form, request]) => [form, door(request)]);
        expect(now).toEqual(NO_DOOR_REACHES.map(([form]) => [form, "invalid-input"]));
    });

    it("the words name the member's place and say what its text must be, and are the same whatever came: they never repeat it", () => {
        const words = (member: Member, text: unknown) => refused(member.asked(text)).words;
        expect(words(DIGEST, "AB".repeat(32))).toBe("items[0].digest: a digest is hex text, two small letters a byte, of 32 bytes");
        expect(words(CONTEXT, "zz")).toBe("items[0].context: a context is hex text, two small letters a byte");
        expect(words(CHILD, "007")).toBe("child: a child is a decimal number from 1 to 2^64 - 1");
        expect(refused({ op: "ks/sign", digest: "ab".repeat(32), publicKey: "AB" }).words).toBe("publicKey: a public key is hex text, two small letters a byte, of 56, 59, 88 or 91 bytes");
        expect(refused({ op: "ks/key-answer-open", firstContact: "ab".repeat(65), answer: "ab".repeat(67) }).words).toBe("answer: an answer is hex text, two small letters a byte, of 66 or 98 bytes");
        expect(refused({ op: "ks/app-decap", key: { kind: "child", label: "a", child: "0" }, items: [] }).words).toBe("key.child: a child is a decimal number from 1 to 2^64 - 1");
        expect(refused({ op: "ks/app-public", roots: { enc: "ab".repeat(65), sig: "AB" } }).words).toBe("roots.sig: a root is hex text, two small letters a byte, of 65 bytes");
        expect(refused({ op: "ks/sealed-run", hash: "ab".repeat(32), records: ["", "ab", "abc"], args: "" }).words).toBe("records[2]: a record is hex text, two small letters a byte");
        // (Every refused form of a member, in the same words.)
        for (const [, member, text, said] of FORMS) if (said === "invalid-input") expect(words(member, text)).toBe(words(member, member === CHILD ? "x" : "XY"));
    });

    it("WHAT IS NO TEXT AT ALL where a member's text belongs is refused the same: bytes, a number, a list, an object, true", () => {
        for (const not of [new Uint8Array(32), 17, 17n, ["ab"], { 0: "ab" }, true]) {
            expect(refused(DIGEST.asked(not))).toEqual({ code: "invalid-input", words: "items[0].digest: a digest is hex text, two small letters a byte, of 32 bytes" });
            // (A member of no one size: a number, or a list of one text, written out is hex of a sort, and is no text.)
            expect(refused(CONTEXT.asked(not))).toEqual({ code: "invalid-input", words: "items[0].context: a context is hex text, two small letters a byte" });
            expect(refused(CHILD.asked(not))).toEqual({ code: "invalid-input", words: "child: a child is a decimal number from 1 to 2^64 - 1" });
        }
    });

    it("A REQUEST WITH ONE MEMBER REFUSED GIVES NO MESSAGE AT ALL, whatever its other members are", () => {
        const request = { op: "ks/app-sign", expected: "ab".repeat(33), items: [{ digest: "ab".repeat(32), context: "" }, { digest: "ab".repeat(32), context: "AB" }] };
        expect(refused(request)).toEqual({ code: "invalid-input", words: "items[1].context: a context is hex text, two small letters a byte" });
        expect(door({ ...request, items: [request.items[0]] })).toBe("taken: the request");
    });
});

describe("THE DOOR'S TEXT: an answer is read as strictly as the vault reads a request, and handed on as hex (`fromWire`)", () => {
    it.each(ANSWERS)("%s: every member the table names becomes its hex, at any depth; nothing else of the answer changes, and the one handed in is not changed", (op, fields) => {
        const made = maker()(fields);
        const rest = { opened: true, kind: 2, note: some(3) };
        const carried = { ...rest, ...(made.carried as object) };
        expect(fromWire({ op }, carried)).toEqual({ ...rest, ...(made.text as object) });
        expect(carried).toEqual({ ...rest, ...(made.carried as object) });
    });

    it.each(ANSWERS)("%s: A MEMBER THAT SHOULD BE BYTES AND CAME AS TEXT, or as bytes of another size, IS LEFT OUT: never handed on, never converted", (op, fields) => {
        for (const name of Object.keys(fields)) {
            const made = maker()(fields);
            const others = Object.fromEntries(Object.entries(made.text as object).filter(([member]) => member !== name));
            // As text: the hex of the very bytes.
            expect(fromWire({ op }, { ...(made.carried as object), [name]: (made.text as Record<string, unknown>)[name] }), `${name} as text`).toEqual(others);
            // A byte too many, in the member or in one of the members it is a list of.
            const longer = (value: unknown): unknown => (Array.isArray(value) ? [value[0], longer(value[1])] : Uint8Array.from([...(value as Uint8Array), 0]));
            const field = fields[name];
            const sized = field.is === "bytes" ? field.lengths : field.is === "list" && field.of.is === "bytes" ? field.of.lengths : undefined;
            if (sized) expect(fromWire({ op }, { ...(made.carried as object), [name]: longer((made.carried as Record<string, unknown>)[name]) }), `${name} a byte longer`).toEqual(others);
            // One of a list as text.
            if (field.is === "list") expect(fromWire({ op }, { ...(made.carried as object), [name]: [((made.carried as Record<string, unknown[]>)[name])[0], "11"] }), `${name} with one of them text`).toEqual(others);
        }
    });

    it("what is no answer of the table's is handed on as it is", () => {
        for (const value of [null, undefined, "11", 7, [some(2)]]) expect(fromWire({ op: "ks/sign" }, value)).toEqual(value);
        const other = { publicKey: "K1:abc", signature: some(64) };
        expect(fromWire({ op: "ks/import" }, other)).toBe(other);
    });
});

// ---------------------------------------------------- a wallet's requests
//
// What an app asks about the keys under its own sub-seeds (answer.ts): three requests that are no `ks/` message, and
// `ks/own`, which carries one of them for the app's client plugin.

const WALLET_KEY = { seed: "bitcoin", suite: "bip39-bip32-k1-v1", path: [1, 2] };
const TWEAK = some(32, 3);
const EXPECTED = some(33, 5);
const SIGNED = [some(32, 9), some(32, 11)];
/** A signing request with every byte member a wallet's request has, as text and as it is carried. */
const signing = (text: boolean) => {
    const as = (bytes: Uint8Array) => (text ? hex(bytes) : bytes);
    return {
        op: "sign",
        items: [
            { kind: "ecdsa", key: { ...WALLET_KEY, tweak: as(TWEAK), expected: as(EXPECTED) }, digest: as(SIGNED[0]) },
            { kind: "schnorr", key: WALLET_KEY, message: as(SIGNED[1]) },
        ],
    };
};

describe("A WALLET'S REQUESTS, and `ks/own` that carries one", () => {
    it("`ks/own` IS READ BY THE REQUEST IT CARRIES, one level in: its bytes are made there and nowhere else, and its answer is that request's", () => {
        const own = (request: Record<string, unknown>) => ({ op: "ks/own", account: "bob", app: "btc", request });
        expect(toWire(own(signing(true)))).toEqual(own(signing(false)));
        const signatures = [some(64, 1), some(64, 2)];
        expect(fromWire(own(signing(true)), { signatures })).toEqual({ signatures: signatures.map(hex) });
        // THE EXTENDED KEY: `ks/own` answers its 78 bytes (`key`); the app itself is answered its text, which is no bytes.
        const extended = { op: "extended-public", key: { ...WALLET_KEY, expected: hex(EXPECTED) } };
        expect(toWire(own(extended))).toEqual(own({ op: "extended-public", key: { ...WALLET_KEY, expected: EXPECTED } }));
        expect(fromWire(own(extended), { key: some(78) })).toEqual({ key: hex(some(78)) });
        expect(fromWire(own(extended), { key: some(77) })).toEqual({});
        expect(fromWire(extended, { extendedPublic: "xpub6C" })).toEqual({ extendedPublic: "xpub6C" });
    });

    it("`ks/own` carries a wallet's request and no other: one of the key store's inside it, or none, is not read by any row", () => {
        for (const inner of [{ op: "ks/sign", digest: "ab".repeat(32), publicKey: "ab".repeat(88) }, { op: "status" }, null, "sign"]) {
            const request = { op: "ks/own", account: "bob", app: "btc", request: inner };
            expect(toWire(request)).toEqual(request);
            expect(fromWire(request, { signature: some(64), signatures: [some(64)], key: some(78) })).toEqual({ signature: some(64), signatures: [some(64)], key: some(78) });
        }
    });

    it("`isWalletRequest`: the three that hold bytes, and nothing of the key store's", () => {
        const asked = (op: unknown) => isWalletRequest({ op });
        expect(["public-key", "extended-public", "sign"].map(asked)).toEqual([true, true, true]);
        expect(["ks/sign", "ks/own", "status", "export-ticket", "toString", "", undefined, 7].map(asked)).toEqual([false, false, false, false, false, false, false, false]);
        expect([null, undefined, "sign"].map(isWalletRequest)).toEqual([false, false, false]);
    });

    describe("THE OLDER PLUGIN INTERFACE'S HEX (`EITHER_CASE`): capitals are read, and nothing else is read that small letters are not", () => {
        const digest = (text: unknown) => ({ op: "sign", items: [{ kind: "ecdsa", key: WALLET_KEY, digest: text }] });
        const read = (text: unknown, how?: typeof EITHER_CASE) => {
            try {
                return hex((toWire(digest(text), how).items as { digest: Uint8Array }[])[0].digest);
            } catch (e) {
                if (e instanceof TextRefusal) return `${e.code}: ${e.message}`;
                throw e;
            }
        };

        it("capital letters, small ones and both in one text are the same bytes; the strict reading refuses a capital", () => {
            const small = hex(Uint8Array.from({ length: 32 }, (_, i) => 0xa0 + i));
            const mixed = small.slice(0, 31).toUpperCase() + small.slice(31);
            expect([read(small, EITHER_CASE), read(small.toUpperCase(), EITHER_CASE), read(mixed, EITHER_CASE)]).toEqual([small, small, small]);
            expect(read(small)).toBe(small);
            expect(read(small.toUpperCase())).toBe("invalid-input: items[0].digest: a digest is hex text, two small letters a byte, of 32 bytes");
        });

        it("what is no hex of the member's size is refused in words that never repeat it: half a byte, a letter that is no hex, another size, `0x`, a list of numbers, bytes", () => {
            const words = "invalid-input: items[0].digest: a digest is hex text, two digits a byte, of 32 bytes";
            for (const not of ["AB".repeat(32).slice(1), `ZZ${"AB".repeat(31)}`, "AB".repeat(31), "AB".repeat(33), `0x${"AB".repeat(31)}`, "", Array.from(some(32)), some(32), 7, true]) expect(read(not, EITHER_CASE)).toBe(words);
        });
    });
});

// ------------------------------------------------------------ the way out

describe("THE WAY OUT (`forPost`): a browser copies THE WHOLE BUFFER a typed array is a window onto, so what is posted holds no such window", () => {
    it("EVERY TYPED ARRAY IN A MESSAGE, AT ANY DEPTH, leaves as a new array of exactly its own size and of its own kind; nothing else of the message changes", () => {
        const words = new Uint16Array(new Uint8Array(16).fill(BESIDE).buffer, 4, 3);
        words.set([1, 2, 3]);
        const large = new BigUint64Array(new Uint8Array(32).fill(BESIDE).buffer, 8, 1);
        large.set([5n]);
        const message = {
            type: "vault-reply",
            id: "1",
            ok: true,
            value: { a: cutOut(some(8)), list: [cutOut(some(3, 40)), { deep: { deeper: [[cutOut(some(5, 80))]] } }], words, large, text: "x", count: 7, child: MOST_CHILD, none: null, not: undefined, yes: true },
        };
        const out = forPost(message);
        expect(out).toEqual(message);
        const arrays = arraysIn(out);
        expect(arrays.length).toBe(5);
        expect(arrays.map(ownBuffer)).toEqual([true, true, true, true, true]);
        // What lay beside each of them is in nothing that leaves.
        for (const array of arrays) expect(Array.from(new Uint8Array(array.buffer))).not.toContain(BESIDE);
        expect(arrays.map((array) => Object.prototype.toString.call(array))).toEqual(["[object Uint8Array]", "[object Uint8Array]", "[object Uint8Array]", "[object Uint16Array]", "[object BigUint64Array]"]);
        // (The message handed in is as it was: its arrays are the windows they were.)
        expect(arraysIn(message).map(ownBuffer)).toEqual([false, false, false, false, false]);
    });

    it("an array made in another window, and one over a shared buffer, leave as arrays of this window over a buffer of their own", () => {
        const shared = new Uint8Array(new SharedArrayBuffer(8)).fill(9).subarray(2, 6);
        const out = forPost({ value: { other: ofAnotherWindow([1, 2, 3]), shared } });
        expect(out.value.other instanceof Uint8Array).toBe(true);
        expect(hex(out.value.other)).toBe("010203");
        expect(Object.prototype.toString.call(out.value.shared.buffer)).toBe("[object ArrayBuffer]");
        expect([hex(out.value.shared), ownBuffer(out.value.shared)]).toEqual(["09090909", true]);
    });

    it("A BARE ArrayBuffer, A DataView OR A SharedArrayBuffer ANYWHERE IN A MESSAGE IS REFUSED IN WORDS, and so is whatever the walk cannot look into", () => {
        const at = (value: unknown) => refusal(() => forPost({ type: "vault-reply", value: { later: [some(2), value] } }));
        expect(at(new ArrayBuffer(4))).toBe("the message.value.later[1] is an ArrayBuffer: bytes are posted as a Uint8Array of their own size, and nothing was posted");
        expect(at(new DataView(new ArrayBuffer(4)))).toBe("the message.value.later[1] is a DataView: bytes are posted as a Uint8Array of their own size, and nothing was posted");
        expect(at(new SharedArrayBuffer(4))).toBe("the message.value.later[1] is a SharedArrayBuffer: bytes are posted as a Uint8Array of their own size, and nothing was posted");
        expect(at(runInNewContext("new ArrayBuffer(4)"))).toBe("the message.value.later[1] is an ArrayBuffer: bytes are posted as a Uint8Array of their own size, and nothing was posted");
        expect(at(new Map([["a", some(2)]]))).toBe("the message.value.later[1] is neither a plain value, a list, a plain object nor a typed array (it is: Map), and nothing was posted");
        expect(at(new Set([some(2)]))).toMatch(/it is: Set/);
        expect(at(new Date(0))).toMatch(/it is: Date/);
        const inItself: Record<string, unknown> = {};
        inItself.again = { inItself };
        expect(at(inItself)).toBe("the message.value.later[1].again.inItself holds itself: nothing was posted");
        expect(refusal(() => forPost(new ArrayBuffer(4)))).toMatch(/^the message is an ArrayBuffer/);
    });

    it("the same value twice in a message, not inside itself, is no refusal", () => {
        const twice = { bytes: cutOut(some(4)) };
        const out = forPost({ one: twice, two: [twice] });
        expect(arraysIn(out).map(ownBuffer)).toEqual([true, true]);
    });
});
