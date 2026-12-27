// The dock's check of an envelope (./peer-schema.ts) and its records (./peer-schema-codec.ts). THE BYTES are the
// ones the Rust definition packs (rust/psibase_client_plugin/tests/message.rs writes them, and fails if they
// change): one definition, proved the same on both sides.
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

import { PEER_SCHEMA_STRICT, REFETCH_MS, schemaCheck } from "./peer-schema";
import { MessageEnvelope, schemaCodec } from "./peer-schema-codec";

const vectors = Object.fromEntries(
    readFileSync(new URL("../../../../../rust/psibase_client_plugin/tests/data/message-envelope.hex", import.meta.url), "utf8")
        .trim()
        .split("\n")
        .map((line) => {
            const [name, hex] = line.split(" ");
            return [name, Uint8Array.from(hex.match(/../g) ?? [], (h) => parseInt(h, 16))];
        }),
) as Record<string, Uint8Array>;

describe("the records are the Rust ones", () => {
    it("reads the header of the envelopes Rust packed", () => {
        expect(schemaCodec.header(vectors["envelope-clear"])).toEqual({ app: "notes", type: "ping", version: 2, sealed: false });
        expect(schemaCodec.header(vectors["envelope-sealed"])).toEqual({ app: "notes", type: "note", version: 2, sealed: true });
        expect(schemaCodec.header(vectors["envelope-request"])).toEqual({ app: "notes", type: "ping", version: 2, sealed: false, id: 41n });
        expect(schemaCodec.header(vectors["envelope-reply"])).toEqual({ app: "notes", type: "pong", version: 2, sealed: false, id: 41n });
        expect(schemaCodec.header(new Uint8Array([1, 2, 3]))).toBeNull();
    });

    it("packs the same bytes Rust does", () => {
        const { body } = MessageEnvelope.decode(vectors["envelope-sealed"]);
        expect(MessageEnvelope.encodeChecked({ app: "notes", type: "note", version: 2, sealed: true, body, id: null })).toEqual(vectors["envelope-sealed"]);
        const asked = MessageEnvelope.decode(vectors["envelope-request"]);
        expect(MessageEnvelope.encodeChecked({ ...asked, id: 41n })).toEqual(vectors["envelope-request"]);
    });

    it("reads the schema Rust published: names, clear or sealed, what is inside what, the calls; never a type's own schema", () => {
        expect(schemaCodec.published(vectors.schema)).toEqual({
            app: "notes",
            version: 2,
            messages: [
                { name: "ping", sealed: false, inside: "" },
                { name: "pong", sealed: false, inside: "" },
                { name: "note", sealed: true, inside: "" },
                { name: "text", sealed: false, inside: "note" },
            ],
            calls: [{ name: "ping", request: "ping", reply: "pong" }],
        });
        expect(schemaCodec.published(vectors["envelope-clear"])).toBeNull();
    });
});

describe("the check", () => {
    const made = (more: { strict?: boolean; none?: boolean; fails?: boolean } = {}) => {
        const warned: string[] = [];
        let fetched = 0;
        let now = 0;
        const check = schemaCheck({
            fetch: async () => {
                fetched++;
                if (more.fails) throw new Error("no node");
                return more.none ? null : vectors.schema;
            },
            codec: async () => schemaCodec,
            now: () => now,
            warn: (text) => warned.push(text),
            strict: more.strict,
        });
        return { check, warned, fetched: () => fetched, pass: (ms: number) => void (now += ms) };
    };

    it("is strict by default (the owner has not ruled: one constant)", () => {
        expect(PEER_SCHEMA_STRICT).toBe(true);
    });

    it("passes Rust's own envelopes and says which half of a call one is", async () => {
        const { check, fetched } = made();
        expect(await check.check("notes", vectors["envelope-clear"])).toMatchObject({ ok: true });
        expect(await check.check("notes", vectors["envelope-sealed"])).toMatchObject({ ok: true });
        expect(await check.check("notes", vectors["envelope-request"])).toMatchObject({ ok: true, call: { half: "request", call: "ping", id: 41n, reply: "pong" } });
        expect(await check.check("notes", vectors["envelope-reply"])).toMatchObject({ ok: true, call: { half: "reply", call: "ping", id: 41n } });
        expect(fetched()).toBe(1);
    });

    it("refuses the wrong app's label: the dock is the witness of the app", async () => {
        const { check, fetched } = made();
        expect(await check.check("chat", vectors["envelope-clear"])).toMatchObject({ ok: false, code: "bad-envelope" });
        // (Nothing was fetched for it: the label is checked first.)
        expect(fetched()).toBe(0);
    });

    it("a schema that says it is another app's is no schema of this one", async () => {
        const { check } = made();
        const forged = MessageEnvelope.encodeChecked({ app: "chat", type: "ping", version: 2, sealed: false, body: new Uint8Array(), id: null });
        expect(await check.check("chat", forged)).toMatchObject({ ok: false, code: "no-schema" });
    });

    it("no schema: refused, and asked for again only after a while; a node that cannot be asked is asked again at once", async () => {
        const none = made({ none: true });
        expect(await none.check.check("notes", vectors["envelope-clear"])).toMatchObject({ ok: false, code: "no-schema" });
        expect(await none.check.check("notes", vectors["envelope-clear"])).toMatchObject({ ok: false, code: "no-schema" });
        expect(none.fetched()).toBe(1);
        none.pass(REFETCH_MS);
        await none.check.check("notes", vectors["envelope-clear"]);
        expect(none.fetched()).toBe(2);
        const fails = made({ fails: true });
        expect(await fails.check.check("notes", vectors["envelope-clear"])).toMatchObject({ ok: false, code: "no-schema" });
        await Promise.resolve();
        await fails.check.check("notes", vectors["envelope-clear"]);
        expect(fails.fetched()).toBe(2);
    });

    it("WARN (the other setting of the one constant): the same verdicts, logged and passed", async () => {
        const { check, warned } = made({ strict: false });
        const unknown = MessageEnvelope.encodeChecked({ app: "notes", type: "nope", version: 2, sealed: false, body: new Uint8Array(), id: null });
        expect(await check.check("notes", unknown)).toEqual({ ok: true });
        expect(await check.check("notes", new Uint8Array([9]))).toEqual({ ok: true });
        expect(warned).toHaveLength(2);
        expect(warned[0]).toContain("unknown-type");
        // What passes anyway is not logged.
        expect(await check.check("notes", vectors["envelope-clear"])).toMatchObject({ ok: true });
        expect(warned).toHaveLength(2);
    });
});
