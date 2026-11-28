import { describe, expect, it } from "vitest";

import { noteFor, notesOnChain } from "./passkey";

const A = "00".repeat(31) + "0a";
const B = "00".repeat(31) + "0b";

describe("a passkey's notes name the chain of every account", () => {
    it("writes an account as name@chain, from hex or bytes", () => {
        expect(noteFor("alice", A)).toBe(`alice@${A}`);
        const bytes = new Uint8Array(32);
        bytes[31] = 0x0a;
        expect(noteFor("alice", bytes)).toBe(`alice@${A}`);
    });

    it("offers only the names noted for this chain and keeps the rest as written", () => {
        const notes = { accounts: [`alice@${A}`, `bob@${B}`, `carol@${A}`] };
        expect(notesOnChain(notes, A)).toEqual({ names: ["alice", "carol"], elsewhere: [`bob@${B}`] });
        expect(notesOnChain(notes, B)).toEqual({
            names: ["bob"],
            elsewhere: [`alice@${A}`, `carol@${A}`],
        });
    });

    it("does not use a name that says no chain", () => {
        expect(notesOnChain({ accounts: ["alice", `bob@${A}`, "@", `@${A}`] }, A)).toEqual({
            names: ["bob"],
            elsewhere: [],
        });
    });

    it("has nothing to offer when the passkey carries no notes", () => {
        expect(notesOnChain(undefined, A)).toEqual({ names: [], elsewhere: [] });
    });
});
