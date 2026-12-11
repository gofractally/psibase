import { describe, expect, it } from "vitest";

import { amountOf, bornOut } from "./invited";

describe("who invited an account", () => {
    const record = { state: "used", account: "sat", inviter: "dan", fuel: "100.0000", gift: "100.0000", favor: "200.00000000", favorSymbol: "PSI", label: "PSI" };
    it("is the payer of a used invite that made this account", () => {
        expect(bornOut(record, "dan", "sat")).toBe(true);
    });
    it("is nobody when the invite is another's, is unused, or made another account", () => {
        expect(bornOut(record, "eve", "sat")).toBe(false);
        expect(bornOut(record, "dan", "eve")).toBe(false);
        expect(bornOut({ ...record, state: "open", account: "" }, "dan", "sat")).toBe(false);
        expect(bornOut({ ...record, state: "open", account: "" }, "dan", "")).toBe(false);
        expect(bornOut(null, "dan", "sat")).toBe(false);
        expect(bornOut({ ...record, inviter: "sat" }, "sat", "sat")).toBe(false);
    });
    it("writes an amount without the zeros after it", () => {
        expect(amountOf("100.0000", "PSI")).toBe("100 PSI");
        expect(amountOf("200.00000000", "PSI")).toBe("200 PSI");
        expect(amountOf("1.0225", "PSI")).toBe("1.0225 PSI");
        expect(amountOf("100", "PSI")).toBe("100 PSI");
        expect(amountOf("", "PSI")).toBe("");
    });
});
