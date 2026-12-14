import { describe, expect, it } from "vitest";
import { ASK_AGAIN, CREATE, answerOf, closedWords, createsAccounts, newHereOf } from "./new-here";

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
    it("NOT ANSWERED YET: nothing is offered and nothing is said, least of all that the host gives no invitations", () => {
        expect(newHereOf(undefined, HOST, NET)).toEqual({ is: "asking" });
    });
    it("ANSWERED, INVITING: the one way to the sign-up service", () => {
        expect(newHereOf({ asked: true, status: open }, HOST, NET)).toEqual({ is: "offered", providers: [CREATE] });
        expect(CREATE.label).toBe("Create an account");
    });
    it("ANSWERED, NOT INVITING: the sign-up service's own sentence, naming the network and this node's host", () => {
        const shown = newHereOf({ asked: true, status: closed }, HOST, NET);
        expect(shown).toEqual({
            is: "closed",
            words: "New accounts on net are made by invitation, and node-b.example is not giving invitations. If you have an account, log in. If you do not, ask someone who has one to invite you.",
        });
        expect(closedWords(HOST, NET)).toBe((shown as { words: string }).words);
    });
    it("where the page knows the network only by this node's host, the host is said once, and is \"this host\" after that", () => {
        expect(closedWords(HOST, HOST)).toBe(
            "New accounts on node-b.example are made by invitation, and this host is not giving invitations. If you have an account, log in. If you do not, ask someone who has one to invite you.",
        );
    });
    it("COULD NOT BE ASKED: said as that, with a way to ask again; NOT the sentence about invitations, and no button to create an account", () => {
        const shown = newHereOf({ asked: false }, HOST, NET);
        expect(shown.is).toBe("unasked");
        expect(shown).toEqual({ is: "unasked", words: "node-b.example could not be asked whether it is making new accounts.", again: ASK_AGAIN });
        expect(JSON.stringify(shown)).not.toContain("invitation");
    });
    it("the service's reply: its answer when it is one; a refusal, a reply that is not JSON or not an object, and no reply at all are each \"could not be asked\"", async () => {
        expect(await answerOf(Promise.resolve({ ok: true, json: async () => closed }))).toEqual({ asked: true, status: closed });
        expect(await answerOf(Promise.resolve({ ok: false, json: async () => closed }))).toEqual({ asked: false });
        expect(await answerOf(Promise.resolve({ ok: true, json: async () => Promise.reject(new Error("not JSON")) }))).toEqual({ asked: false });
        expect(await answerOf(Promise.resolve({ ok: true, json: async () => "open" }))).toEqual({ asked: false });
        expect(await answerOf(Promise.reject(new Error("no reply")))).toEqual({ asked: false });
    });
});
