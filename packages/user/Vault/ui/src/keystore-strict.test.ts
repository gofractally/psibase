// @vitest-environment node
// THE KEY STORE'S DOOR READS BYTES AS BYTES (keystore.ts `keyStoreOp`, by the table of keystore-wire.ts): for every
// member of every request that is bytes or the child's number, what is NOT that is refused as `invalid-input`, in
// words that name the member, BEFORE the vault is opened or a key looked up.
//
// The browser here keeps nothing: no vault was ever made in it and no key is kept. So a request that got as far as
// the vault or a kept key would be answered `locked` or `no-key`, which is what each request below is answered once
// it is well formed; and what is refused as `invalid-input` in the reader's words was refused before that.
import { bytesToHex } from "@noble/hashes/utils";
import { afterAll, beforeAll, describe, expect, it, vi } from "vitest";

import { fakeIndexedDBOver } from "./browser.testkit";
import { publicSpki } from "./keystore-codec";
import { type BytesField, type ChildField, type Field, KS_FIELDS } from "./keystore-wire";

const CHAIN = new Uint8Array(32).fill(7);
const B = (length: number) => new Uint8Array(length).fill(0x11);
/** The public key of a key made up here, which no browser keeps. */
const NOT_KEPT = publicSpki({ curve: "k1", secret: new Uint8Array(32).fill(0x21) });

let answer: typeof import("./answer").answer;
beforeAll(async () => {
    vi.resetModules();
    vi.stubGlobal("fetch", async () => new Response(JSON.stringify(bytesToHex(CHAIN))));
    // (The vault's own page: its storage is worked on directly. place.ts.)
    const w: Record<string, unknown> = {};
    w.top = w;
    vi.stubGlobal("window", w);
    vi.stubGlobal("indexedDB", fakeIndexedDBOver(new Map()));
    answer = (await import("./answer")).answer;
});
afterAll(() => vi.unstubAllGlobals());
const ask = (request: Record<string, unknown>) => answer("host", "host", request as never);
/** How `run` ended: `answered`, or the code and the words it was refused with. */
const ending = (run: Promise<unknown>): Promise<string> =>
    run.then(
        () => "answered",
        (e: { code?: unknown; message?: unknown }) => `${String(e.code)}: ${String(e.message)}`,
    );

/**
 * EACH REQUEST THE TABLE NAMES, WELL FORMED (every member bytes of a right size), and how far it gets in a browser
 * that keeps nothing. (`ks/app-public` and `ks/child-public` use no secret and open nothing: their bytes are of the
 * right size and are no point of the curve, which is refused in other words than the reader's.)
 */
const WELL_FORMED: Record<keyof typeof KS_FIELDS, { request: Record<string, unknown>; ends: RegExp } | undefined> = {
    "ks/sign": { request: { op: "ks/sign", digest: B(32), publicKey: NOT_KEPT }, ends: /^no-key: / },
    "ks/seal": { request: { op: "ks/seal", account: "bob", app: "notes", name: "settings", data: B(3) }, ends: /^locked: / },
    "ks/open": { request: { op: "ks/open", account: "bob", app: "notes", name: "settings", sealed: B(3) }, ends: /^locked: / },
    "ks/roots": undefined,
    "ks/app-public": { request: { op: "ks/app-public", account: "bob", app: "notes", roots: { enc: B(65), sig: B(65) } }, ends: /^invalid-input: (?!a root is)/ },
    "ks/app-decap": { request: { op: "ks/app-decap", account: "bob", app: "notes", expected: B(33), key: { kind: "child", label: "in", child: 7n }, items: [{ eph: B(33), context: B(6) }] }, ends: /^locked: / },
    "ks/account-keys": undefined,
    "ks/made-keys": undefined,
    "ks/key-ask": { request: { op: "ks/key-ask", account: "bob", to: "alice", firstContact: B(65), app: "chat", nonce: B(16) }, ends: /^locked: / },
    "ks/key-answer": { request: { op: "ks/key-answer", account: "bob", app: "chat", kind: 1, ask: B(49) }, ends: /^locked: / },
    "ks/key-answer-open": { request: { op: "ks/key-answer-open", account: "bob", from: "alice", firstContact: B(65), app: "chat", answer: B(66) }, ends: /^locked: / },
    "ks/app-pub": undefined,
    "ks/app-xpub": undefined,
    "ks/child-public": { request: { op: "ks/child-public", xpub: B(65), child: 7n }, ends: /^invalid-input: (?!an extended public key is|a child is)/ },
    "ks/app-sign": { request: { op: "ks/app-sign", account: "bob", app: "notes", expected: B(33), items: [{ digest: B(32), context: B(6) }] }, ends: /^locked: / },
    "ks/sealed-run": { request: { op: "ks/sealed-run", account: "bob", app: "notes", hash: B(32), method: "wrap", records: [B(40)], args: B(2) }, ends: /^locked: / },
    "ks/delete": { request: { op: "ks/delete", publicKey: NOT_KEPT }, ends: /^answered$/ },
};

type Leaf = { path: (string | number)[]; field: BytesField | ChildField };
/** Every member under `fields` that is bytes or the child's number, with the way to it (of a list: its first). */
const leavesOf = (fields: Record<string, Field>, at: (string | number)[] = []): Leaf[] => Object.entries(fields).flatMap(([name, field]) => under(field, [...at, name]));
const under = (field: Field, path: (string | number)[]): Leaf[] => (field.is === "list" ? under(field.of, [...path, 0]) : field.is === "members" ? leavesOf(field.of, path) : [{ path, field }]);
/** `request` with the member at `path` replaced. */
const withMember = (request: Record<string, unknown>, path: (string | number)[], value: unknown): Record<string, unknown> => {
    const out = structuredClone(request);
    let at = out as Record<string | number, unknown>;
    for (const step of path.slice(0, -1)) at = at[step] as Record<string | number, unknown>;
    at[path[path.length - 1]] = value;
    return out;
};
const sizes = (lengths: readonly number[]) => (lengths.length === 1 ? `${lengths[0]}` : `${lengths.slice(0, -1).join(", ")} or ${lengths[lengths.length - 1]}`);

const REQUESTS = Object.entries(KS_FIELDS as Record<string, { request?: Record<string, Field> }>).flatMap(([op, fields]) => (fields.request ? [[op, leavesOf(fields.request)] as const] : []));

describe("IN A BROWSER THAT KEEPS NOTHING: a well-formed request gets as far as the vault or the kept key, and what is not bytes where bytes belong is refused before that", () => {
    it.each(REQUESTS)("%s", async (op, leaves) => {
        const { request, ends } = WELL_FORMED[op as keyof typeof KS_FIELDS]!;
        expect(await ending(ask(request)), "well formed").toMatch(ends);
        expect(leaves.length).toBeGreaterThan(0);
        for (const { path, field } of leaves) {
            const where = `${op} ${path.join(".")}`;
            const refused = async (value: unknown) => ending(ask(withMember(request, path, value)));
            if (field.is === "child") {
                expect(await refused("7"), where).toBe("invalid-input: a child is text: it is sent as a number (a bigint) from 1 to 2^64 - 1");
                expect(await refused(7), where).toBe("invalid-input: a child is a plain number: it is sent as a bigint from 1 to 2^64 - 1");
                for (const outside of [0n, 1n << 64n, null]) expect(await refused(outside), where).toBe("invalid-input: a child is a number from 1 to 2^64 - 1");
                continue;
            }
            const sent = field.lengths ? `${sizes(field.lengths)} bytes` : "bytes";
            const one = field.lengths?.[0] ?? 3;
            // TEXT: hex of the member's own size is text all the same.
            expect(await refused("11".repeat(one)), where).toBe(`invalid-input: ${field.what} is text: it is sent as ${sent}`);
            expect(await refused(new ArrayBuffer(one)), where).toBe(`invalid-input: ${field.what} is an ArrayBuffer: it is sent as a Uint8Array`);
            for (const other of [Array.from(B(one)), new Uint16Array(one), null]) expect(await refused(other), where).toBe(`invalid-input: ${field.what} is not bytes`);
            // A BYTE SHORT AND A BYTE LONG of each size the member has.
            for (const length of field.lengths ?? [])
                for (const came of [length - 1, length + 1]) if (!field.lengths!.includes(came)) expect(await refused(B(came)), where).toBe(`invalid-input: ${field.what} is ${sent}: ${came} came`);
        }
    });

    it("the words name the member and both sizes, and never repeat what came", async () => {
        const sign = WELL_FORMED["ks/sign"]!.request;
        expect(await ending(ask({ ...sign, digest: "5a".repeat(32) }))).toBe("invalid-input: a digest is text: it is sent as 32 bytes");
        expect(await ending(ask({ ...sign, digest: B(31) }))).toBe("invalid-input: a digest is 32 bytes: 31 came");
        expect(await ending(ask({ ...sign, publicKey: B(57) }))).toBe("invalid-input: a public key is 56, 59, 88 or 91 bytes: 57 came");
        expect(await ending(ask({ ...sign, publicKey: "5a".repeat(56) }))).toBe("invalid-input: a public key is text: it is sent as 56, 59, 88 or 91 bytes");
        const decap = WELL_FORMED["ks/app-decap"]!.request;
        expect(await ending(ask({ ...decap, items: [{ eph: B(33), context: "6e6f74652f31" }] }))).toBe("invalid-input: a context is text: it is sent as bytes");
        expect(await ending(ask({ ...decap, items: [{ eph: B(33), context: B(6) }, { eph: B(32), context: B(6) }] }))).toBe("invalid-input: a one-time key is 33 bytes: 32 came");
    });
});
