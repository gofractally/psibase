import { describe, expect, it } from "vitest";
import { ASK_AGAIN, CREATE, answerOf, createsAccounts, newHereOf } from "./new-here";

const HOST = "node-b.example";
const NET = "net";
const open = { open: true, providers: [{ name: "github", label: "Continue with GitHub" }] };
const closed = { open: false, providers: [] };

describe('"New here?" on the sign-in page', () => {
    it("a host creates accounts only where it plainly says it is inviting and offers a way", () => {
        expect(createsAccounts(open)).toBe(true);
        expect(createsAccounts(closed)).toBe(false);
        expect(createsAccounts({ open: true, providers: [] })).toBe(false);
        expect(createsAccounts({ open: false, providers: open.providers })).toBe(false);
        expect(createsAccounts({ open: "yes", providers: open.providers })).toBe(false);
        expect(createsAccounts({ open: true, providers: [{ name: "x" }] })).toBe(false);
        expect(createsAccounts(null)).toBe(false);
        expect(createsAccounts("open")).toBe(false);
    });
    it("NOT ANSWERED YET: nothing is offered and nothing is said", () => {
        expect(newHereOf(undefined, HOST, NET)).toEqual({ is: "asking" });
    });
    it("ANSWERED, INVITING: the one way to the sign-up service", () => {
        expect(newHereOf({ asked: true, status: open }, HOST, NET)).toEqual({ is: "offered", providers: [CREATE] });
        expect(CREATE.label).toBe("Create an account");
    });
    it("ANSWERED, NOT OPEN: one plain sentence, naming the network", () => {
        // FAULT (the sentence of before back; a word of this one changed; the host given where the network belongs): red here.
        expect(newHereOf({ asked: true, status: closed }, HOST, NET)).toEqual({ is: "closed", words: "To get an account on net, ask its administrator." });
    });
    it("COULD NOT BE ASKED: said as that, with a way to ask again; NOT the sentence of a node that is not open, and no button to create an account", () => {
        const shown = newHereOf({ asked: false }, HOST, NET);
        expect(shown.is).toBe("unasked");
        expect(shown).toEqual({ is: "unasked", words: "node-b.example could not be asked whether it is making new accounts.", again: ASK_AGAIN });
    });
    it("the service's reply: its answer when it is one; a refusal, a reply that is not JSON or not an object, and no reply at all are each \"could not be asked\"", async () => {
        expect(await answerOf(Promise.resolve({ ok: true, json: async () => closed }))).toEqual({ asked: true, status: closed });
        expect(await answerOf(Promise.resolve({ ok: false, json: async () => closed }))).toEqual({ asked: false });
        expect(await answerOf(Promise.resolve({ ok: true, json: async () => Promise.reject(new Error("not JSON")) }))).toEqual({ asked: false });
        expect(await answerOf(Promise.resolve({ ok: true, json: async () => "open" }))).toEqual({ asked: false });
        expect(await answerOf(Promise.reject(new Error("no reply")))).toEqual({ asked: false });
    });
});
