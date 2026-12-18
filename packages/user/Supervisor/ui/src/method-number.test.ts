// @vitest-environment node
import { describe, expect, it } from "vitest";

import { actionsOf, packTransaction } from "./host/transaction";
import { methodName, methodNumber } from "./method-number";

const pack = (method: string | bigint) => packTransaction([
    { sender: "alice", service: "tokens", method, data: new Uint8Array() },
]);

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
        expect(action.method).toBe(0x9211fa51b4e6693an);
        expect(methodName(action.method)).toBe("#9211fa51b4e6693a");
        expect(pack(name.toUpperCase())).toEqual(pack(name));
        expect(pack(methodName(action.method))).toEqual(pack(name));
    });

    it("reserves zero for an empty field and refuses malformed actions", () => {
        expect(methodName(0n)).toBe("");
        expect(methodNumber("")).toBe(0n);
        for (const method of ["", 0n, 1n, "#0000000000000000", "#FFFFFFFFFFFFFFFF", "a-b", "\0", "α", "a".repeat(257)]) {
            expect(() => pack(method)).toThrow(/method/);
        }
    });
});
