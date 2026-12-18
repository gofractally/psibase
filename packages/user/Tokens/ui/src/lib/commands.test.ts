import { describe, expect, it, vi } from "vitest";

// (The library needs a browser; nothing of it is called here: a command's
// arguments are made without it.)
vi.mock("@psibase/common-lib", () => ({ account: { callAs: vi.fn() } }));

import { type AddressArg, commands, ownAddress } from "./commands";

// WHAT A COMMAND OF THE PAGE HANDS THE PLUGIN, by the names and in the
// forms the plugin's interface takes (Tokens/client-plugin/api).

/** A tag past 2^53, and the one after it: as floats they are one number. */
const BIG = "18369338455114121223";
const NEXT = "18369338455114121224";

describe("a tag in a command", () => {
    // FAULT: a tag handed over as a float: the command is then for
    // another address (or for none).
    it("is handed over exactly: a bare number where JavaScript is exact, else its digits", () => {
        expect(commands.accept.args([7, "bob", BIG, "1.0000", "thanks"])).toEqual({
            token: 7,
            creditor: "bob",
            tag: BIG,
            memo: "thanks",
        });
        expect(commands.accept.args([7, "bob", NEXT, "1.0000"])).toMatchObject({ tag: NEXT });
        expect(commands.decline.args([7, "bob", "161", "1.0000"])).toEqual({
            token: 7,
            creditor: "bob",
            tag: 161,
            memo: "",
        });
        expect(commands.cancel.args([7, "bob", BIG, "1.0000"])).toMatchObject({ debitor: "bob", tag: BIG });
        expect(commands.withdraw.args([7, "exchange", 16, "0", "2.0000"])).toEqual({
            token: 7,
            custodian: "exchange",
            kind: 16,
            tag: 0,
            amount: "2.0000",
        });
        expect(commands.withdraw.args([7, "exchange", 16, BIG, "2.0000"])).toMatchObject({ tag: BIG });
        const terms = {
            trusteeWithdraws: true,
            beneficiaryWithdraws: false,
            strangersDeposit: false,
            keptAtZero: true,
            allOrNothing: false,
        };
        expect(commands.setUpEscrow.args([7, "bob", 16, BIG, terms, false])).toMatchObject({
            beneficiary: "bob",
            kind: 16,
            tag: BIG,
        });
    });

    it("is exact in an address too, and no tag is 0", () => {
        expect(ownAddress("alice")).toEqual({ trustee: "alice", beneficiary: "alice", kind: 0, tag: "0" });
        const at: AddressArg = { trustee: "alice", beneficiary: "alice", kind: 16, tag: BIG };
        expect(commands.freeze.args([7, at, true])).toEqual({
            token: 7,
            address: { trustee: "alice", beneficiary: "alice", kind: 16, tag: BIG, name: "" },
            frozen: true,
        });
        expect(commands.transfer.args([7, ownAddress("alice"), at, "1.00", ""])).toMatchObject({
            from: { tag: 0 },
            to: { tag: BIG },
        });
        expect(commands.sweep.args([7, [at, ownAddress("bob")], [], false])).toMatchObject({
            rows: [{ tag: BIG }, { tag: 0 }],
        });
    });
});

describe("what an issuer records for an account", () => {
    // FAULT: one command with a word for which (`set_holder`, which is gone).
    it("is three commands, each its own method of the plugin", () => {
        expect(commands.allowHolder.method).toBe("allow_holder");
        expect(commands.denyHolder.method).toBe("deny_holder");
        expect(commands.forgetHolder.method).toBe("forget_holder");
        for (const command of [commands.allowHolder, commands.denyHolder, commands.forgetHolder])
            expect(command.args([7, "bob"])).toEqual({ token: 7, account: "bob" });
        expect(Object.values(commands).map((c) => c.method)).not.toContain("set_holder");
    });
});

describe("a right an issuer gives up", () => {
    // FAULT: a control that turns one of them off again (the plugin
    // refuses it; the page must not offer it).
    it("is only ever given up: no command of the page says off for one", () => {
        for (const flag of ["unrecallable", "unfreezable", "uncancellable", "open-to-all"] as const)
            expect(commands.giveUp.args([7, flag])).toEqual({ token: 7, flag, enabled: true });
        // The one setting that goes both ways.
        expect(commands.setApprovesHolders.args([7, false])).toEqual({
            token: 7,
            flag: "approves-holders",
            enabled: false,
        });
        expect(commands.setApprovesHolders.args([7, true])).toMatchObject({ enabled: true });
        // Nothing else of the page reaches `set_flag`.
        expect(
            Object.entries(commands)
                .filter(([, c]) => c.method === "set_flag")
                .map(([name]) => name)
                .sort(),
        ).toEqual(["giveUp", "setApprovesHolders"]);
    });
});

describe("a token's icon", () => {
    // FAULT (met in the browser: "the arguments of set_icon(token: u32,
    // image: hex, mime: string)"): the bytes handed over as a list of
    // numbers, which the plugin's door refuses, so no icon is ever set.
    it("is handed to the plugin as the image's bytes, in hex digits, and its type: the plugin does the storing", () => {
        expect(commands.setIcon.args([7, new Uint8Array([137, 80, 78, 71, 0, 10]), "image/png"])).toEqual({
            token: 7,
            image: "89504e47000a",
            mime: "image/png",
        });
        expect(commands.removeIcon.args([7])).toEqual({ token: 7 });
    });
});
