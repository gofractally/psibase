// @vitest-environment node
// A WALLET'S REQUESTS ARE READ AS BYTES (answer.ts `readOf`, by the table of keystore-wire.ts `WALLET_FIELDS`), ON
// BOTH ROADS: asked by the app itself (what Supervisor posts for the older plugin interface, `host:vault`), and asked
// by Supervisor's host for the app's client plugin (`ks/own`). For every member that is bytes, what is NOT that is
// refused as `invalid-input`, in words that name the member, BEFORE a grant or the vault is opened. So is a request
// that names no key (none, what has no members, or a key whose sub-seed's name is no text: `{}` and `[]` among them),
// and a signing item that has no members, or whose kind is neither of the two words. AND SO IS A KEY WHOSE SUB-SEED'S
// NAME, SUITE OR PATH IS NOT ONE, in the words the rule has where a key is made (derive.ts).
//
// The browser here keeps nothing: no vault was ever made in it. So a request that got as far as the vault's keys is
// answered `locked`, which is what each request below is answered once it is well formed; and what is refused as
// `invalid-input` in the reader's words was refused before that.
import { bytesToHex } from "@noble/hashes/utils";
import { afterAll, beforeAll, describe, expect, it, vi } from "vitest";

import { fakeIndexedDBOver } from "./browser.testkit";
import { type BytesField, WALLET_FIELDS } from "./keystore-wire";

const CHAIN = new Uint8Array(32).fill(7);
const B = (length: number) => new Uint8Array(length).fill(0x11);

let answer: typeof import("./answer").answer;
const globals = globalThis as { indexedDB?: unknown };
const hadIndexedDB = "indexedDB" in globals;
const indexedDBBefore = globals.indexedDB;
beforeAll(async () => {
    vi.resetModules();
    vi.stubGlobal("fetch", async () => new Response(JSON.stringify(bytesToHex(CHAIN))));
    // (The vault's own page: its storage is worked on directly. place.ts.)
    const w: Record<string, unknown> = {};
    w.top = w;
    vi.stubGlobal("window", w);
    globals.indexedDB = fakeIndexedDBOver(new Map());
    answer = (await import("./answer")).answer;
});
afterAll(() => {
    vi.unstubAllGlobals();
    if (hadIndexedDB) globals.indexedDB = indexedDBBefore;
    else delete globals.indexedDB;
});

/** How `run` ended: `answered`, or the code and the words it was refused with. */
const ending = (run: Promise<unknown>): Promise<string> =>
    run.then(
        () => "answered",
        (e: { code?: unknown; message?: unknown }) => `${String(e.code)}: ${String(e.message)}`,
    );

type Road = (request: Record<string, unknown>) => Promise<unknown>;
const ROADS: [name: string, ask: Road, has: (op: string) => boolean][] = [
    ["asked by the app itself", (request) => answer("btc", "bob", request as never), () => true],
    // (`ks/own` carries no `public-key`: a wallet's plugin is answered the extended key.)
    ["asked by the host for the app's client plugin (`ks/own`)", (request) => answer("host", "host", { op: "ks/own", account: "bob", app: "btc", request } as never), (op) => op !== "public-key"],
];

const KEY = { seed: "bitcoin", suite: "bip39-bip32-k1-v1", path: [1, 2], tweak: B(32), expected: B(33) };
const SIGN = { op: "sign", items: [{ kind: "ecdsa", key: KEY, digest: B(32) }, { kind: "schnorr", key: KEY, message: B(32) }] };
const K = WALLET_FIELDS.sign.request.items.of.of;
/** EVERY BYTE MEMBER OF A WALLET'S REQUEST: the request it is in, well formed, the way to it, and what the table says of it. */
const MEMBERS: [name: string, request: Record<string, unknown>, path: (string | number)[], field: BytesField][] = [
    ["public-key key.tweak", { op: "public-key", key: KEY }, ["key", "tweak"], WALLET_FIELDS["public-key"].request.key.of.tweak],
    ["public-key key.expected", { op: "public-key", key: KEY }, ["key", "expected"], WALLET_FIELDS["public-key"].request.key.of.expected],
    ["extended-public key.tweak", { op: "extended-public", key: KEY }, ["key", "tweak"], WALLET_FIELDS["extended-public"].request.key.of.tweak],
    ["extended-public key.expected", { op: "extended-public", key: KEY }, ["key", "expected"], WALLET_FIELDS["extended-public"].request.key.of.expected],
    ["sign items[0].key.tweak", SIGN, ["items", 0, "key", "tweak"], K.key.of.tweak],
    ["sign items[0].key.expected", SIGN, ["items", 0, "key", "expected"], K.key.of.expected],
    ["sign items[0].digest", SIGN, ["items", 0, "digest"], K.digest],
    ["sign items[1].key.tweak", SIGN, ["items", 1, "key", "tweak"], K.key.of.tweak],
    ["sign items[1].key.expected", SIGN, ["items", 1, "key", "expected"], K.key.of.expected],
    ["sign items[1].message", SIGN, ["items", 1, "message"], K.message],
];
/** `request` with the member at `path` replaced. */
const withMember = (request: Record<string, unknown>, path: (string | number)[], value: unknown): Record<string, unknown> => {
    const out = structuredClone(request);
    let at = out as Record<string | number, unknown>;
    for (const step of path.slice(0, -1)) at = at[step] as Record<string | number, unknown>;
    at[path[path.length - 1]] = value;
    return out;
};

describe.each(ROADS)("IN A BROWSER THAT KEEPS NOTHING, a wallet's request %s", (_road, ask, has) => {
    it.each(MEMBERS.filter(([, request]) => has(String(request.op))))("%s: well formed it gets as far as the vault's keys; text, a bare buffer, what is no Uint8Array, a byte short and a byte long are refused before that", async (_name, request, path, field) => {
        expect(await ending(ask(request)), "well formed").toBe("locked: the vault is locked");
        const refused = (value: unknown) => ending(ask(withMember(request, path, value)));
        const size = field.lengths![0];
        // TEXT: hex of the member's own size is text all the same.
        expect(await refused("11".repeat(size))).toBe(`invalid-input: ${field.what} is text: it is sent as ${size} bytes`);
        expect(await refused(new ArrayBuffer(size))).toBe(`invalid-input: ${field.what} is an ArrayBuffer: it is sent as a Uint8Array`);
        expect(await refused(new SharedArrayBuffer(size))).toBe(`invalid-input: ${field.what} is a SharedArrayBuffer: it is sent as a Uint8Array`);
        for (const other of [Array.from(B(size)), new Uint16Array(size), null]) expect(await refused(other)).toBe(`invalid-input: ${field.what} is not bytes`);
        for (const came of [size - 1, size + 1]) expect(await refused(B(came))).toBe(`invalid-input: ${field.what} is ${size} bytes: ${came} came`);
    });

    it("a tweak and an expected key that are not there are not asked for", async () => {
        const bare = { seed: "bitcoin", suite: "bip39-bip32-k1-v1", path: [1, 2] };
        expect(await ending(ask({ op: "extended-public", key: bare }))).toBe("locked: the vault is locked");
        expect(await ending(ask({ op: "sign", items: [{ kind: "ecdsa", key: { ...bare, tweak: undefined, expected: undefined }, digest: B(32) }] }))).toBe("locked: the vault is locked");
    });

    const ITEM = SIGN.items[0];
    /** Requests that name no key: none at all, what has no members, or a key whose sub-seed's name is no text (so `{}` and `[]`). */
    const NO_KEY: [name: string, request: Record<string, unknown>][] = [
        ["public-key with no key", { op: "public-key" }],
        ["public-key whose key is null", { op: "public-key", key: null }],
        ["public-key whose key is `{}`", { op: "public-key", key: {} }],
        ["public-key whose key is `[]`", { op: "public-key", key: [] }],
        ["extended-public with no key", { op: "extended-public" }],
        ["extended-public whose key is text", { op: "extended-public", key: "bitcoin" }],
        ["extended-public whose key is `{}`", { op: "extended-public", key: {} }],
        ["extended-public whose key is `[]`", { op: "extended-public", key: [] }],
        ["extended-public whose key names its sub-seed by a number", { op: "extended-public", key: { ...KEY, seed: 7 } }],
        ["extended-public whose key names no sub-seed beside its suite and path", { op: "extended-public", key: { ...KEY, seed: undefined } }],
        ["sign, the second item with no key", { op: "sign", items: [ITEM, { kind: "schnorr", message: B(32) }] }],
        ["sign, the second item's key null", { op: "sign", items: [ITEM, { kind: "ecdsa", key: null, digest: B(32) }] }],
        ["sign, the second item's key `{}`", { op: "sign", items: [ITEM, { kind: "ecdsa", key: {}, digest: B(32) }] }],
        ["sign, the second item's key `[]`", { op: "sign", items: [ITEM, { kind: "schnorr", key: [], message: B(32) }] }],
        ["sign, the second item's key naming its sub-seed by bytes", { op: "sign", items: [ITEM, { kind: "ecdsa", key: { ...KEY, seed: B(7) }, digest: B(32) }] }],
    ];
    it.each(NO_KEY.filter(([, request]) => has(String(request.op))))("%s: refused before the vault's keys, as `invalid-input` in the reader's own words", async (_name, request) => {
        expect(await ending(ask(request))).toBe("invalid-input: the key is not named");
    });

    it.each([
        ["null", null],
        ["not there", undefined],
        ["text", "sign"],
        ["a number", 7],
    ])("sign, an item that is %s beside one that is well formed: refused before the vault's keys, as `invalid-input` in the reader's own words", async (_what, item) => {
        expect(await ending(ask({ op: "sign", items: [ITEM, item] }))).toBe("invalid-input: an item names its key and what it signs");
    });

    it("sign, AN ITEM'S KIND IS ONE OF THE TWO WORDS: a third word, with a key and a 32-byte message beside an item that is well formed, is refused before the vault's keys, as `invalid-input`, in one sentence that names the member; so are the word in capitals, a number and no kind; THE KIND IS JUDGED BEFORE THE ITEM'S KEY IS READ: a third word with a key that names no sub-seed is refused in the kind's sentence, not in the key's; `ecdsa` with its digest and `schnorr` with its message each get as far as the vault's keys", async () => {
        const KIND = "invalid-input: an item's kind is ecdsa or schnorr";
        const withKind = (kind: unknown, key: Record<string, unknown> = KEY) => ending(ask({ op: "sign", items: [ITEM, { kind, key, message: B(32) }] }));
        expect({
            aThirdWord: await withKind("ed25519"),
            theWordInCapitals: await withKind("SCHNORR"),
            aNumber: await withKind(1),
            noKind: await withKind(undefined),
            aThirdWordWithAKeyThatNamesNoSubSeed: await withKind("ed25519", { ...KEY, seed: undefined }),
            ecdsa: await ending(ask({ op: "sign", items: [{ kind: "ecdsa", key: KEY, digest: B(32) }] })),
            schnorr: await withKind("schnorr"),
        }).toEqual({
            aThirdWord: KIND,
            theWordInCapitals: KIND,
            aNumber: KIND,
            noKind: KIND,
            aThirdWordWithAKeyThatNamesNoSubSeed: KIND,
            ecdsa: "locked: the vault is locked",
            schnorr: "locked: the vault is locked",
        });
    });

    const NAME = "a sub-seed's name is 1 to 32 bytes";
    const NO_SUITE = "a key names its suite";
    const NO_LIST = "a path is a list of whole numbers";
    const PATH = "a path has at most 32 components";
    const STEP = "a path component is a 32-bit number";
    /**
     * KEYS WHOSE SUB-SEED'S NAME, SUITE OR PATH IS NOT ONE, each with the words it is refused in: those the rule has where a key is made (derive.ts).
     * EACH SENTENCE IS TRUE OF WHAT CAME: only a text that is not empty is called an unsupported suite, and only a list is told how many components a path may have.
     * ANY TEXT THAT IS NOT EMPTY AND NEITHER OF THE TWO WORDS IS NAMED AS IT CAME: one blank is named as a word is, and a word of 200 letters is named whole.
     * A LIST IS AN ARRAY, AND NOTHING ELSE IS ONE TO THE RULE: a typed array of whole numbers is told that a path is a list, as what has numbered members is.
     */
    const NOT_A_KEY: [name: string, key: Record<string, unknown>, words: string][] = [
        ["a sub-seed's name that is empty", { ...KEY, seed: "" }, NAME],
        ["a sub-seed's name of 33 bytes", { ...KEY, seed: "b".repeat(33) }, NAME],
        ["a sub-seed's name of 17 letters that are 33 bytes", { ...KEY, seed: `${"é".repeat(16)}b` }, NAME],
        ["an erasable sub-seed's name of 33 bytes", { ...KEY, seed: `erasable/${"b".repeat(24)}` }, NAME],
        ["a suite that is neither word", { ...KEY, suite: "ed25519-v1" }, "unsupported suite ed25519-v1"],
        ["a suite that is one blank", { ...KEY, suite: " " }, "unsupported suite  "],
        ["a suite that is a word of 200 letters", { ...KEY, suite: "x".repeat(200) }, `unsupported suite ${"x".repeat(200)}`],
        ["no suite", { ...KEY, suite: undefined }, NO_SUITE],
        ["a suite that is null", { ...KEY, suite: null }, NO_SUITE],
        ["a suite that is an empty text", { ...KEY, suite: "" }, NO_SUITE],
        ["a suite that is a number", { ...KEY, suite: 1 }, NO_SUITE],
        ["a suite that is a list of one of the two words", { ...KEY, suite: ["bip39-bip32-k1-v1"] }, NO_SUITE],
        ["a path that is text", { ...KEY, path: "1/2" }, NO_LIST],
        ["no path", { ...KEY, path: undefined }, NO_LIST],
        ["a path that is null", { ...KEY, path: null }, NO_LIST],
        ["a path that is one number", { ...KEY, path: 7 }, NO_LIST],
        ["a path that has numbered members and is no list", { ...KEY, path: { 0: 1, length: 1 } }, NO_LIST],
        ["a path that is a typed array of two whole numbers", { ...KEY, path: new Uint32Array([44, 0]) }, NO_LIST],
        ["a path of 33 components", { ...KEY, path: Array.from({ length: 33 }, () => 1) }, PATH],
        ["a path component that is no whole number", { ...KEY, path: [1, 1.5] }, STEP],
        ["a path component below zero", { ...KEY, path: [-1] }, STEP],
        ["a path component of 2^32", { ...KEY, path: [0x100000000] }, STEP],
        ["a path component that is text", { ...KEY, path: [1, "2"] }, STEP],
    ];
    it.each(NOT_A_KEY)("a key with %s: refused before the vault's keys, as `invalid-input`, in the words the rule has where a key is made; as the key of `extended-public`, of `public-key`, and of a signing item beside one that is well formed", async (_name, key, words) => {
        const asked = [
            { op: "extended-public", key },
            { op: "public-key", key },
            { op: "sign", items: [ITEM, { kind: "schnorr", key, message: B(32) }] },
        ].filter((request) => has(request.op));
        for (const request of asked) expect(await ending(ask(request)), request.op).toBe(`invalid-input: ${words}`);
    });

    it("WHAT IS WITHIN THOSE RULES IS READ: a name of 32 bytes, the other suite's word, a path of 32 components, a component of 2^32 - 1 and an empty path each get as far as the vault's keys", async () => {
        const reads = (key: Record<string, unknown>) => ending(ask({ op: "extended-public", key }));
        expect({
            nameOf32Bytes: await reads({ ...KEY, seed: "b".repeat(32) }),
            theOtherSuite: await reads({ ...KEY, suite: "slip10-p256-v1" }),
            pathOf32: await reads({ ...KEY, path: Array.from({ length: 32 }, () => 1) }),
            componentOf2To32Less1: await reads({ ...KEY, path: [0xffffffff] }),
            emptyPath: await reads({ ...KEY, path: [] }),
        }).toEqual({
            nameOf32Bytes: "locked: the vault is locked",
            theOtherSuite: "locked: the vault is locked",
            pathOf32: "locked: the vault is locked",
            componentOf2To32Less1: "locked: the vault is locked",
            emptyPath: "locked: the vault is locked",
        });
    });

    it("AN IMPORTED PHRASE'S NAME IS NOT HELD TO THE NAME'S RULE (no sub-seed is made from it: it is looked up as it is written): one of 21 letters that are 33 bytes gets as far as the vault's keys", async () => {
        expect(await ending(ask({ op: "extended-public", key: { ...KEY, seed: `imported/${"é".repeat(12)}` } }))).toBe("locked: the vault is locked");
    });

    it("what is no list of at most 256 items is refused before that too; 256 are read", async () => {
        const item = { kind: "ecdsa", key: KEY, digest: B(32) };
        for (const items of ["11", undefined, { 0: item }, Array.from({ length: 257 }, () => item)]) expect(await ending(ask({ op: "sign", items }))).toBe("invalid-input: at most 256 signatures at once");
        expect(await ending(ask({ op: "sign", items: Array.from({ length: 256 }, () => item) }))).toBe("locked: the vault is locked");
        // (One item of the 256 not well formed refuses them all.)
        expect(await ending(ask({ op: "sign", items: [...Array.from({ length: 255 }, () => item), { ...item, digest: B(31) }] }))).toBe("invalid-input: a digest is 32 bytes: 31 came");
    });
});
