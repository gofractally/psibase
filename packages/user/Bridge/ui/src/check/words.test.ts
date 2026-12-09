import { describe, expect, it } from "vitest";

import { type Asked, answerWords, askView, askWhat, postView, fromWords, hostsToAllow, isNotAllowed, plainWords, postFrom, postWhat, posted } from "./words";

const from = { chain: "aa".repeat(32), name: "alphanet", name_time: 1796688000, same_name: false, provider: "chaina.example", problem: "" };
const asked: Asked = { ok: true, why: "", token_name: "wrapped CFE", amount: "10.00", receiver: "bob", sender: "alice", from, here: "bb".repeat(32) };

describe("the check window's words", () => {
    it("says what is asked, and from where, never by a chain's id alone", () => {
        expect(askWhat(asked)).toBe("Can alice send 10.00 wrapped CFE to bob here?");
        expect(fromWords(from)).toBe("From: calls itself alphanet, as of 2026-12-08 · chaina.example");
        expect(fromWords({ ...from, name: "", name_time: 0, provider: "" })).toBe("From: name not proven yet · no provider entered");
        expect(fromWords({ ...from, same_name: true })).toBe("From: chaina.example · id aaaaaaaa… · calls itself alphanet, as of 2026-12-08 (another chain here uses the same name)");
        expect(fromWords(from)).not.toContain("aaaaaaaa");
    });

    it("answers yes or no, and keeps the reason in the window", () => {
        expect(answerWords(asked, "bridge.chaina.example")).toBe("Yes: bob can receive it here. Go back to bridge.chaina.example to send.");
        expect(answerWords({ ...asked, ok: false, why: "its receiver is not an account here" }, "bridge.chaina.example")).toBe(
            "No: its receiver is not an account here. bridge.chaina.example was told no, and not why.",
        );
    });

    it("says what is posted and what the receiver will see", () => {
        expect(postWhat(asked)).toBe("10.00 wrapped CFE for bob");
        expect(postFrom(asked, "7")).toBe("Sent as number 7. From: calls itself alphanet, as of 2026-12-08 · chaina.example");
        expect(posted(asked)).toBe("Posted. bob's wallet here shows it as held for them by the bridge.");
    });

    it("names the two hosts to allow, and shows a refusal without its kind", () => {
        expect(hostsToAllow("chaina.example:8835")).toContain("relay.chaina.example:8835 and merkle.chaina.example:8835");
        expect(plainWords(new Error("not-allowed: relay.x is not on your list"))).toBe("relay.x is not on your list");
        expect(plainWords(new Error("its receiver is not an account here"))).toBe("its receiver is not an account here");
        expect(isNotAllowed(new Error("not-allowed: x"))).toBe(true);
        expect(isNotAllowed(new Error("no-provider: x"))).toBe(false);
    });

    it("shows, for the question: nothing to press for a site answered before, a press for a new one, and without an account a press each time", () => {
        const now = { starting: false, signedIn: true, known: false, answered: null, seen: asked, site: "bridge.chaina.example" };
        const nothing = { signIn: false, without: false, yes: false, first: "", note: "", kind: "note" };
        // Still connecting, or what is asked not read yet: nothing to press.
        expect(askView({ ...now, starting: true })).toEqual(nothing);
        expect(askView({ ...now, seen: null })).toEqual(nothing);
        // Signed in, a site not answered before: said, and "Answer it".
        expect(askView(now)).toEqual({ ...nothing, yes: true, first: "You have not answered this site before. It learns from the answer whether that account can receive this here." });
        // Signed in, answered before: it is answered at once.
        expect(askView({ ...now, known: true })).toEqual(nothing);
        // NOT SIGNED IN: sign in, or answer without an account; never by itself, whatever was known.
        expect(askView({ ...now, signedIn: false, known: true })).toEqual({
            ...nothing,
            signIn: true,
            without: true,
            first: "No account here? It can still be answered, and the tokens can still be sent.",
            note: "Sign in here to answer: the answer is given as you, on this chain.",
        });
        // Answered: the answer and no button. Without an account, yes says what then has to happen.
        expect(askView({ ...now, answered: true })).toEqual({ ...nothing, note: "Yes: bob can receive it here. Go back to bridge.chaina.example to send.", kind: "good" });
        expect(askView({ ...now, signedIn: false, answered: true })).toEqual({
            ...nothing,
            note: "Yes: bob can receive it here. Go back to bridge.chaina.example to send. Once sent, it is not received until someone with an account here posts the receipt.",
            kind: "good",
        });
        const no = { ...asked, ok: false, why: "bob is not an account here" };
        expect(askView({ ...now, signedIn: false, answered: false, seen: no })).toEqual({ ...nothing, note: "No: bob is not an account here. bridge.chaina.example was told no, and not why.", kind: "bad" });
    });

    it("lets the receipt be posted only with somebody signed in and the proof in hand, and says which is missing", () => {
        const now = { starting: false, signedIn: true, proof: true, site: "bridge.chaina.example" };
        expect(postView(now)).toEqual({ go: true, signIn: false, note: "" });
        expect(postView({ ...now, starting: true })).toEqual({ go: false, signIn: false, note: "" });
        expect(postView({ ...now, proof: false })).toEqual({ go: false, signIn: false, note: "Waiting for bridge.chaina.example to show that it was sent: about 2 seconds after a send." });
        // Nobody signed in: that first, whether or not the proof is here.
        expect(postView({ ...now, signedIn: false })).toEqual({
            go: false,
            signIn: true,
            note: "Sign in to post the receipt: it is posted as you, on this chain. Anyone with an account here can post it. Until someone does, it is not received.",
        });
        expect(postView({ ...now, signedIn: false, proof: false }).signIn).toBe(true);
    });
});
