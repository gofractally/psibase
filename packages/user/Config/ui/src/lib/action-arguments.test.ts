import { describe, expect, it } from "vitest";

import { LONG_VALUE, NO_SCHEMA, type PublishedSchema, bytesWords, cut, readArguments } from "./action-arguments";
import tokens from "./fixtures/tokens.schema.json";
import { TRANSFER } from "./fixtures/transfer";

// The schema the tokens service publishes, as its build writes it (tokens.schema.json), and one `transfer`
// packed against it: token 1, alice to bob, the largest amount, a memo and 18 bytes of data.
const published: PublishedSchema = { state: "published", text: JSON.stringify(tokens) };

describe("an action's arguments, read with the schema its service publishes", () => {
    // THE FAULT: somebody asked to accept a proposal saw "N packed bytes, could not be shown" and nothing of what it does.
    it("are shown by name with their values: accounts by name, numbers as text, a byte string as its length and first 16 bytes", () => {
        expect(readArguments(published, "transfer", TRANSFER)).toEqual({
            shown: true,
            arguments: [
                { name: "token_id", value: "1" },
                { name: "from", value: 'trustee: alice, beneficiary: alice, kind: 0, tag: ""' },
                { name: "to", value: 'trustee: bob, beneficiary: bob, kind: 0, tag: ""' },
                { name: "amount", value: "18446744073709551615" },
                { name: "memo", value: "rent for December" },
                { name: "data", value: "18 bytes: 00112233445566778899aabbccddeeff…" },
                { name: "flags", value: "0" },
                { name: "terms", value: "0" },
            ],
        });
    });
    it("are not shown, with the reason, where the service publishes no schema or the schema could not be asked for", () => {
        expect(readArguments({ state: "none" }, "transfer", TRANSFER)).toEqual({ shown: false, why: NO_SCHEMA });
        expect(readArguments({ state: "failed", why: "the node did not answer" }, "transfer", TRANSFER)).toEqual({ shown: false, why: "The service's schema could not be read: the node did not answer" });
        expect(readArguments({ state: "loading" }, "transfer", TRANSFER).shown).toBe(false);
    });
    it("are not shown, with the reason, where the schema has no such action, the bytes are not that action's, or the schema is no schema", () => {
        expect(readArguments(published, "noSuchAction", TRANSFER)).toEqual({ shown: false, why: 'The service\'s schema has no action "noSuchAction".' });
        // (A name every object has is not an action.)
        expect(readArguments(published, "constructor", TRANSFER)).toEqual({ shown: false, why: 'The service\'s schema has no action "constructor".' });
        const cutShort = readArguments(published, "transfer", TRANSFER.slice(0, 40));
        expect(cutShort.shown).toBe(false);
        expect(!cutShort.shown && cutShort.why).toMatch(/^The arguments do not read as the schema's "transfer": /);
        // Bytes of another action are not shown as this one's.
        expect(readArguments(published, "transfer", "0a0b0c").shown).toBe(false);
        expect(readArguments(published, "transfer", "xyz")).toEqual({ shown: false, why: "The arguments are not bytes written as hex." });
        const noSchema = readArguments({ state: "published", text: "<html>not found</html>" }, "transfer", TRANSFER);
        expect(!noSchema.shown && noSchema.why).toMatch(/^The service's schema could not be read: /);
    });
});

describe("what is shown of a value", () => {
    it("a byte string is its length and at most its first 16 bytes; hex is for the eye only", () => {
        expect(bytesWords(new Uint8Array([]))).toBe("0 bytes");
        expect(bytesWords(new Uint8Array([7]))).toBe("1 byte: 07");
        expect(bytesWords(new Uint8Array(16).fill(0xab))).toBe(`16 bytes: ${"ab".repeat(16)}`);
        expect(bytesWords(new Uint8Array(17).fill(0xab))).toBe(`17 bytes: ${"ab".repeat(16)}…`);
    });
    it("a long value is cut, and says so; one that fits is whole", () => {
        expect(cut("a".repeat(LONG_VALUE))).toEqual({ text: "a".repeat(LONG_VALUE), cut: false });
        expect(cut("a".repeat(LONG_VALUE + 1))).toEqual({ text: `${"a".repeat(LONG_VALUE)}…`, cut: true });
    });
});
