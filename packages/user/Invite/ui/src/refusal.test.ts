// A CREATION THE CHAIN TRIED AND DID NOT APPLY, for a reason this page has no sentence for: the chain's own words
// are kept for "Details", and a refusal that has a code is as it was.
import { describe, expect, it } from "vitest";

import { type Drawn, drawFailure } from "./failure";
import { MAX_DETAIL, NOT_IN_TIME, OUT_OF_FUEL, codeOf, detailFor, failedReply, pushAnswer, pushReader, refusalDetail } from "./create";

const SECRET = "c2VjcmV0LW9mLXRoZS1saW5r";

describe("the answer to the creating push", () => {
    it("applied: nothing more", () => {
        expect(pushAnswer({ outcome: "ok", error: null })).toEqual({ ok: true });
    });
    it("TRIED AND NOT APPLIED, with words this page has no code for: the words are kept, outcome first", () => {
        const sent = pushAnswer({ outcome: "trial_failed", error: "service 'invite' aborted: assertion failed at row 7" });
        expect(sent).toEqual({ ok: false, why: "service 'invite' aborted: assertion failed at row 7", detail: "trial_failed: service 'invite' aborted: assertion failed at row 7" });
        expect(failedReply(sent as { why: string; detail?: string })).toEqual({ created: false, code: "refused", detail: "trial_failed: service 'invite' aborted: assertion failed at row 7" });
    });
    it("an answer that says nothing at all is a refusal with no words", () => {
        expect(pushAnswer({})).toEqual({ ok: false, why: "refused" });
        expect(pushAnswer(null)).toEqual({ ok: false, why: "refused" });
        expect(failedReply({ why: "refused" })).toEqual({ created: false, code: "refused" });
        expect(pushAnswer({ outcome: "trial_failed" })).toEqual({ ok: false, why: "refused", detail: "trial_failed" });
    });
});

describe("a refusal that HAS a code is as it was: its own sentence, and no words carried", () => {
    const coded: [string, string, string][] = [
        ["the transaction's time, twice", NOT_IN_TIME, "not-confirmed"],
        ["a name taken a moment ago", "account alice already exists", "name-taken"],
        ["a dead invitation", "This credential cannot be used to create more accounts", "ticket-unknown"],
        ["an invitation that ran out", "invite expired", "ticket-unknown"],
        ["a network that takes nothing", "closed", "closed"],
        ["no answer", "unreachable", "not-confirmed"],
        ["a name no account can have", "invalid account name", "name-invalid"],
    ];
    for (const [what, why, code] of coded)
        it(what, () => {
            expect(codeOf(why)).toBe(code);
            expect(failedReply({ why, detail: `trial_failed: ${why}` })).toEqual({ created: false, code });
        });
    it("the invitation's fuel: the fuel's own sentence, no words carried", () => {
        expect(failedReply({ why: OUT_OF_FUEL, detail: "trial_failed: cred-sys.5 has insufficient resource balance" })).toEqual({ created: false, code: "refused" });
    });
});

describe("the chain's words, as they are kept", () => {
    it("are cut at the bound", () => {
        const long = refusalDetail("trial_failed", "x".repeat(3000))!;
        expect(long.length).toBe(MAX_DETAIL);
        expect(long.endsWith("…")).toBe(true);
        expect(refusalDetail("trial_failed", "x".repeat(MAX_DETAIL - 14))!.length).toBe(MAX_DETAIL);
        expect(refusalDetail("trial_failed", "x".repeat(MAX_DETAIL - 14))!.endsWith("x")).toBe(true);
    });
    it("have NOTHING OF THE INVITATION'S SECRET, of a private key, or of an address's fragment", () => {
        const said = refusalDetail("trial_failed", `could not use ${SECRET} from https://invite.example/i/1z#${SECRET} or ${encodeURIComponent("a b")} with PVT_K1_abcDEF123 at https://home.example/@forum/c/x?y=1#invite=zzz`, [SECRET])!;
        expect(said).not.toContain(SECRET);
        expect(said).not.toContain("PVT_K1");
        expect(said).not.toContain("invite=zzz");
        expect(said.endsWith("at https://home.example/@forum/c/x?y=1")).toBe(true);
        expect(said).toContain("from https://invite.example/i/1z or");
        expect(pushAnswer({ outcome: "trial_failed", error: `bad ${SECRET}` }, [SECRET])).toEqual({ ok: false, why: `bad ${SECRET}`, detail: "trial_failed: bad [not shown]" });
    });
    it("are one line of plain text: no control or direction marks", () => {
        expect(refusalDetail("trial_failed", "a\n\tb‮c\u0000d")).toBe("trial_failed: a b c d");
        expect(refusalDetail(undefined, null)).toBeUndefined();
        expect(refusalDetail(7, { toString: () => "x" })).toBeUndefined();
    });
});

describe("the invite's page (what accept.ts calls)", () => {
    it("reads the push's answer with the link's secret named in both its spellings, and warns ONCE, with the kept words only (`pushReader`)", () => {
        // (A secret as a link can carry it: the same characters, and percent-encoded.)
        const secret = "se cret+/=";
        const warnings: unknown[][] = [];
        const read = pushReader((...said) => void warnings.push(said));
        expect([read({ outcome: "ok", error: null }, secret), warnings]).toEqual([{ ok: true }, []]);
        const refused = read({ outcome: "trial_failed", error: `bad ${secret} or ${encodeURIComponent(secret)}` }, secret);
        expect(refused).toEqual({ ok: false, why: `bad ${secret} or ${encodeURIComponent(secret)}`, detail: "trial_failed: bad [not shown] or [not shown]" });
        expect(warnings).toEqual([["The chain did not apply the transaction:", "trial_failed: bad [not shown] or [not shown]"]]);
        // (A second one that was not applied is answered the same way and written nowhere.)
        expect([read({ outcome: "trial_failed", error: "row 7" }, secret), warnings.length]).toEqual([{ ok: false, why: "row 7", detail: "trial_failed: row 7" }, 1]);
    });
    it("an answer that says nothing at all is warned of as that", () => {
        const warnings: unknown[][] = [];
        pushReader((...said) => void warnings.push(said))({}, "");
        expect(warnings).toEqual([["The chain did not apply the transaction:", "(it said nothing)"]]);
    });
    it("tells the vault's window the code and the words (failedReply), and shows the words under its own sentence only for `refused` that is not the fuel's", () => {
        // (What the page keeps of a creation, `failedReply`, and what it shows when the vault's window tells that code back, `detailFor`.)
        const shown = (sent: { why: string; detail?: string }) => {
            const last = failedReply(sent);
            return detailFor(last.code, last);
        };
        expect(shown({ why: "service 'invite' aborted: assertion failed at row 7", detail: "trial_failed: service 'invite' aborted: assertion failed at row 7" })).toBe("trial_failed: service 'invite' aborted: assertion failed at row 7");
        expect(shown({ why: OUT_OF_FUEL, detail: "trial_failed: cred-sys.5 has insufficient resource balance" })).toBeUndefined();
    });
});

describe("how a failure is drawn (failure.ts)", () => {
    interface Fake extends Drawn {
        tag: string;
        kids: Fake[];
        open?: boolean;
        innerHTML?: string;
    }
    const put = (into: Fake, ...parts: Fake[]) => void into.kids.push(...parts);
    const fake = (tag: string): Fake => {
        return { tag, kids: [], id: "", textContent: null };
    };
    const SENTENCE = "The account was not created. Press again, or ask for a new invitation.";
    const WORDS = "trial_failed: <b>service</b> said no";
    it("the sentence alone when the chain said nothing", () => {
        const alert = fake("div");
        drawFailure(alert, SENTENCE, undefined, fake, put);
        expect(alert.textContent).toBe(SENTENCE);
        expect(alert.kids).toEqual([]);
    });
    it("the chain's words as TEXT behind a Details nothing opened, and not in the sentence", () => {
        const alert = fake("div");
        drawFailure(alert, SENTENCE, WORDS, fake, put);
        expect(alert.textContent).toBe(SENTENCE);
        expect(alert.kids.length).toBe(1);
        const why = alert.kids[0];
        expect([why.tag, why.id, why.open, why.innerHTML]).toEqual(["details", "why", undefined, undefined]);
        expect(why.kids.map((k) => [k.tag, k.id, k.textContent, k.innerHTML])).toEqual([
            ["summary", "", "Details", undefined],
            ["p", "why-text", WORDS, undefined],
        ]);
    });
});
