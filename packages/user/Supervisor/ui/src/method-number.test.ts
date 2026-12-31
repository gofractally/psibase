// @vitest-environment node
import { describe, expect, it } from "vitest";

import { actionsOf, numbered, packTransaction, sentBy } from "./host/transaction";
import { methodName, methodNumber } from "./method-number";

const TOKENS = numbered({ service: "tokens", method: "credit", data: new Uint8Array() }).service;
/** One action of `tokens` sent by alice, packed: its method BY NAME (numbered as the host numbers one) or BY NUMBER (packed as it is). */
const pack = (method: string | bigint) =>
    packTransaction(sentBy("alice", [typeof method === "bigint" ? { service: TOKENS, method, data: new Uint8Array() } : numbered({ service: "tokens", method, data: new Uint8Array() })]));

describe("MethodNumber in the browser host", () => {
    it("folds case but keeps digits and underscores distinct through a transaction", () => {
        for (const name of ["closeP2P", "admin_create", "refresh_res", "getSymbolType"]) {
            const [action] = actionsOf(pack(name));
            expect(action.method).toBe(methodNumber(name.toLowerCase()));
            expect(methodName(action.method)).toBe(name.toLowerCase());
            expect(pack(action.method)).toEqual(pack(name));
        }
        expect(methodNumber("closeP2P")).not.toBe(methodNumber("closepip"));
        expect(methodNumber("admin_create")).not.toBe(methodNumber("adminqcreate"));
    });

    it("retains every bit of a tagged method number and its diagnostic form", () => {
        const name = "x".repeat(256);
        const [action] = actionsOf(pack(name));
        // The hash of the canonical spelling is independent of the probability table.
        expect(action.method).toBe(0x826c8b9bc5af4750n);
        expect(methodName(action.method)).toBe("#ie3eltpc26r2q");
        expect(pack(name.toUpperCase())).toEqual(pack(name));
        expect(pack(methodName(action.method))).toEqual(pack(name));
    });

    it("reserves zero for an empty field and refuses malformed actions", () => {
        expect(methodName(0n)).toBe("");
        expect(methodNumber("")).toBe(0n);
        // A number that is no name's code has a text and reads back from it (PSIO 3a5821a: no number prints as nothing).
        expect(methodName(1n)).toBe("#aaaaaaaaaaaab");
        expect(methodNumber("#aaaaaaaaaaaab")).toBe(1n);
        expect(pack(1n)).toEqual(pack("#aaaaaaaaaaaab"));
        for (const method of ["", 0n, "#aaaaaaaaaaaaa", "#0000000000000000", "#FFFFFFFFFFFFFFFF", "a-b", "\0", "α", "a".repeat(257)]) {
            expect(() => pack(method)).toThrow(/method/);
        }
    });
});
