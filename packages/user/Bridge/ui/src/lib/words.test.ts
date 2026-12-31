import { describe, expect, it } from "vitest";

import { STATE, sameTag } from "./plugin";
import {
    SIGN_IN,
    allowCommand,
    chainNameWords,
    couldNotLoadMore,
    dayOf,
    hostsToAllow,
    kindOf,
    linkParts,
    noRowCame,
    notAllowed,
    openedBy,
    providerKept,
    providerWords,
    APPROVED_NOT_SIGNED,
    NOT_SIGNED,
    hostCannotConfirm,
    sentState,
    steps,
    takeBackAfter,
    waitingAbout,
    waitingNote,
    waitingState,
    waitingWhat,
    momentOf,
    notGranted,
    untilWhen,
    youHave,
    why,
} from "./words";

import { backToSend, keepDraft, takeDraft } from "./ask";

import { HERE, SAID, progress, waiting } from "@/test/fake-plugin";

describe("a transfer's link", () => {
    const parts = { from: HERE, seq: 7, body: SAID };
    it("is read from a whole address, a bare path, or what follows the question mark", () => {
        expect(linkParts(`https://bridge.chain-b.example/receive?from=${HERE}&n=7&body=${SAID}`)).toEqual(parts);
        expect(linkParts(`/receive?from=${HERE}&n=7&body=${SAID}`)).toEqual(parts);
        expect(linkParts(`from=${HERE}&n=7&body=${SAID}`)).toEqual(parts);
    });
    it("is read with a space or a line end around it, and with its parts in another order", () => {
        expect(linkParts(`  /receive?from=${HERE}&n=7&body=${SAID}\n`)).toEqual(parts);
        expect(linkParts(`/receive?body=${SAID}&n=7&from=${HERE}`)).toEqual(parts);
    });
    it("may lack what the transfer is", () => {
        expect(linkParts(`/receive?from=${HERE}&n=7`)).toEqual({ from: HERE, seq: 7, body: "" });
        expect(linkParts(`/receive?from=${HERE}&n=7&body=`)).toEqual({ from: HERE, seq: 7, body: "" });
    });
    it("is not one without a number, with a number that is none, without a chain, or as any other text", () => {
        expect(linkParts(`/receive?from=${HERE}&body=${SAID}`)).toBeNull();
        expect(linkParts(`/receive?from=${HERE}&n=seven`)).toBeNull();
        expect(linkParts(`/receive?from=${HERE}&n=-1`)).toBeNull();
        expect(linkParts(`/receive?from=${HERE}&n=1.5`)).toBeNull();
        expect(linkParts(`/receive?from=${HERE}&n=99999999999999999999`)).toBeNull();
        expect(linkParts(`/receive?n=7&body=${SAID}`)).toBeNull();
        expect(linkParts("the link bob sent me")).toBeNull();
        expect(linkParts("")).toBeNull();
    });
    it("passes on a chain as it is written: the plugin says what a chain's id must be", () => {
        expect(linkParts("/receive?from=bbbb&n=1")).toEqual({ from: "bbbb", seq: 1, body: "" });
    });
    it("is what the page was opened by only at /receive", () => {
        expect(openedBy({ pathname: "/receive", search: `?from=${HERE}&n=7&body=${SAID}` })).toEqual(parts);
        expect(openedBy({ pathname: "/receive/", search: `?from=${HERE}&n=7` })).toEqual({ from: HERE, seq: 7, body: "" });
        expect(openedBy({ pathname: "/", search: `?from=${HERE}&n=7` })).toBeNull();
        expect(openedBy({ pathname: "/receive", search: "" })).toBeNull();
    });

});

describe("a chain", () => {
    it("is said by the name it has proven, or that it has proven none", () => {
        expect(chainNameWords()).toBe("name not confirmed yet");
        expect(chainNameWords("", 0)).toBe("name not confirmed yet");
        // The day is the other chain's clock's, in seconds since 1970.
        expect(chainNameWords("ChainB", 1_797_000_000)).toBe("calls itself ChainB, as of 2026-12-11");
        expect(chainNameWords("ChainB", "1797000000")).toBe("calls itself ChainB, as of 2026-12-11");
        expect(chainNameWords("ChainB", 0)).toBe("calls itself ChainB");
        expect(dayOf(86_400)).toBe("1970-01-02");
    });
    it("is said by the host the person entered for it, or that none is entered", () => {
        expect(providerWords("")).toBe("address not known");
        expect(providerWords("chain-b.example")).toBe("chain-b.example");
    });
    it("has two hosts to allow, and a command for each", () => {
        expect(hostsToAllow(" chain-b.example:8443 ")).toEqual(["relay.chain-b.example:8443", "merkle.chain-b.example:8443"]);
        expect(allowCommand("relay.chain-b.example")).toBe("psicl outside allow bridge relay.chain-b.example --via relay");
    });
    it("says what became of a provider entered", () => {
        expect(providerKept(" chain-b.example ")).toBe("Kept: that network is at chain-b.example.");
        expect(providerKept("  ")).toBe("No address is kept for that network now.");
    });
});

describe("the sentences of a waiting transfer", () => {
    it("say each state", () => {
        const said = (state: string, problem = "") => waitingState(waiting(1, state, { problem }));
        expect(said(STATE.received)).toBe("Arrived.");
        expect(said(STATE.ready)).toBe("Ready to receive.");
        expect(said(STATE.waiting)).toBe("Sent a moment ago: it can be received shortly.");
        expect(said(STATE.expired)).toBe("Too late: it was not received in time. Cancel it here, and its sender can take it back.");
        expect(said(STATE.voided)).toBe("Cancelled: it was not received in time. Its sender takes it back.");
        expect(said(STATE.lost)).toBe("Too late, and it can no longer be cancelled here.");
        expect(said(STATE.notSent)).toBe("That network knows no such transfer.");
        expect(said(STATE.notReceived)).toBe("Not received here yet.");
        expect(said(STATE.unknown, "no provider of that chain is entered")).toBe("Not known: no provider of that chain is entered");
    });
    it("say what the link says, or why it says nothing", () => {
        expect(waitingWhat(waiting(1, STATE.ready))).toBe("10.00 cfe for bob");
        expect(waitingAbout(waiting(1, STATE.ready))).toBeNull();
        const bare = waiting(1, STATE.ready, { has_body: false, receiver: "", amount: "", token_name: "" });
        expect(waitingWhat(bare)).toBeNull();
        expect(waitingAbout(bare)).toBe("This link is incomplete: it does not say what the transfer is, so it cannot be received from here.");
        const notice = waiting(1, STATE.ready, { receiver: "" });
        expect(waitingWhat(notice)).toBeNull();
        expect(waitingAbout(notice)).toBe("Not a transfer: that network's word that a transfer sent from here did not arrive in time.");
    });
    it("say what the bridge would refuse in place of the state", () => {
        expect(waitingNote(waiting(1, STATE.ready, { refused: "its receiver is not an account here" }))).toBe("The bridge would refuse it: its receiver is not an account here.");
        expect(waitingNote(waiting(1, STATE.ready))).toBe("Ready to receive.");
    });
});

describe("the sentences of a transfer sent", () => {
    it("say each state", () => {
        const said = (state: string, more = {}) => sentState(progress(0, state, more));
        expect(said(STATE.sent)).toBe("On its way. It arrives when it is opened on the other network.");
        expect(said(STATE.canTakeBack)).toBe("It did not arrive in time and was cancelled there. You can take it back.");
        expect(said(STATE.canTakeBack, { has_body: false })).toBe("It did not arrive in time and was cancelled there. To take it back you need the device it was sent from.");
        expect(said(STATE.takenBack)).toBe("It did not arrive in time, and you took it back.");
        expect(said(STATE.notSent)).toBe("Not shown as sent yet.");
        expect(said(STATE.unknown, { problem: "no such app: relay" })).toBe("Could not be read: no such app: relay");
    });
    it("say the two steps", () => {
        expect(steps(progress(0, STATE.sent))).toEqual([["Held here", "done"], ["Arrived on the other network", "not known here"]]);
        expect(steps(progress(0, STATE.canTakeBack))).toEqual([["Held here", "done"], ["Arrived on the other network", "not in time"]]);
        expect(steps(progress(0, STATE.notSent, { locked: false }))).toEqual([["On its way home from here", "not known"], ["Arrived on the other network", "not known here"]]);
    });
    it("say until when it can be received, while it is shown as sent", () => {
        // 2026-12-11 14:40 UTC.
        expect(momentOf(1_797_000_000)).toBe("2026-12-11 14:40 UTC");
        expect(untilWhen(progress(0, STATE.sent, { expires: 1_797_000_000 }))).toBe("It can be received until 2026-12-11 14:40 UTC.");
        expect(untilWhen(progress(0, STATE.sent, { expires: "1797000000", expired: true }))).toBe(
            "It could be received until 2026-12-11. If it was not, it is cancelled on the other network first; then you can take it back here.",
        );
        // Not known; and once this chain was told, the other sentences say it.
        expect(untilWhen(progress(0, STATE.sent))).toBeNull();
        expect(untilWhen(progress(0, STATE.canTakeBack, { expires: 1_797_000_000, expired: true }))).toBeNull();
        expect(untilWhen(progress(0, STATE.takenBack, { expires: 1_797_000_000, expired: true }))).toBeNull();
    });
    it("say a token of the send form by its name and what the person has", () => {
        expect(youHave("cfe", "120.00")).toBe("cfe   you have 120.00");
    });
    it("say when it can be taken back", () => {
        expect(takeBackAfter("7")).toBe("If it does not arrive in 7 days you can take it back.");
        expect(takeBackAfter("1")).toBe("If it does not arrive in 1 day you can take it back.");
        expect(takeBackAfter(" ")).toBe("If it does not arrive in 7 days you can take it back.");
    });
});

describe("a refusal", () => {
    it("is the sentence without the kind of failure before it", () => {
        expect(why(new Error("chain: insufficient balance"))).toBe("insufficient balance");
        expect(why(new Error("declined: you did not approve the transaction"))).toBe("you did not approve the transaction");
        expect(why(new Error("a chain is named by its id: 64 hex digits"))).toBe("a chain is named by its id: 64 hex digits");
    });
    it("keeps a word the relay app puts before its own sentences", () => {
        expect(why(new Error("no-provider: no provider of chain bbbbbbbb is entered"))).toBe("no-provider: no provider of chain bbbbbbbb is entered");
        expect(kindOf(new Error("no-provider: x"))).toBe("");
    });
    it("says to sign in where nobody is", () => {
        expect(why(new Error("not-signed-in: sign in first"))).toBe(SIGN_IN);
    });
    it("is known as the wallet's, where it has not let the bridge see the balances", () => {
        expect(notGranted(new Error("not-granted: the bridge may not read your balances"))).toBe(true);
        expect(notGranted(new Error("chain: not-granted: no"))).toBe(false);
        expect(notGranted(new Error("the wallet could not be asked"))).toBe(false);
    });
    it("is known as a host that is not allowed by how it begins", () => {
        const refusal = new Error("not-allowed: relay.chain-b.example is not on your list of outside hosts for bridge");
        expect(notAllowed(refusal)).toBe(true);
        expect(why(refusal)).toBe("relay.chain-b.example is not on your list of outside hosts for bridge");
        expect(notAllowed(new Error("chain: not-allowed: no"))).toBe(false);
    });
    it("of a press for more is given a full stop only where the reason does not end its own sentence", () => {
        expect(couldNotLoadMore("the node did not answer")).toBe("Could not load more: the node did not answer.");
        expect(couldNotLoadMore("the node did not answer.")).toBe("Could not load more: the node did not answer.");
        expect(couldNotLoadMore("is the node still there?")).toBe("Could not load more: is the node still there?");
        expect(couldNotLoadMore("the node is gone! ")).toBe("Could not load more: the node is gone!");
    });
});

describe("when the wallet needs the person", () => {
    it("the page knows the address the wallet returns to", () => {
        expect(backToSend({ pathname: "/", search: "?back=send" })).toBe(true);
        expect(backToSend({ pathname: "/", search: "?back=send&status=approved" })).toBe(true);
        expect(backToSend({ pathname: "/", search: "" })).toBe(false);
        expect(backToSend({ pathname: "/", search: "?back=received" })).toBe(false);
        expect(backToSend({ pathname: "/receive", search: "?back=send" })).toBe(false);
    });
    it("what was entered is kept for the account, and read back once", () => {
        const held = new Map<string, string>();
        const kept = { getItem: (k: string) => held.get(k) ?? null, setItem: (k: string, v: string) => void held.set(k, v), removeItem: (k: string) => void held.delete(k) };
        const draft = { token: "cfe", id: 7, amount: "10", chain: "bb".repeat(32), provider: "chain-b.example", receiver: "bob", days: "3", from: { trustee: "alice", kind: 16, tag: "8243122538396811264" }, label: "cfe" };
        keepDraft("alice", draft, 1000, kept);
        expect(takeDraft("bob", 2000, kept)).toBeNull();
        expect(takeDraft("alice", 2000, kept)).toEqual({ draft: { ...draft, again: false }, fresh: true });
        expect(takeDraft("alice", 2000, kept)).toBeNull();
        keepDraft("alice", { ...draft, again: true }, 1000, kept);
        expect(takeDraft("alice", 2000, kept)).toEqual({ draft: { ...draft, again: true }, fresh: true });
        held.set("bridge:send-draft:alice", "not json");
        expect(takeDraft("alice", 2000, kept)).toBeNull();
    });
    // THE FAULT this keeps out: a tag is a 64-bit number; read as a JS number it loses its last digits above 2^53
    // and the send would be paid from another place (or from none).
    it("the place it is paid from keeps its tag exact, in either form it crosses in; a tag that is no 64-bit number is no place", () => {
        const held = new Map<string, string>();
        const kept = { getItem: (k: string) => held.get(k) ?? null, setItem: (k: string, v: string) => void held.set(k, v), removeItem: (k: string) => void held.delete(k) };
        const draft = { token: "cfe", amount: "10", chain: "bb".repeat(32), provider: "chain-b.example", receiver: "bob", days: "3", label: "cfe" };
        const through = (tag: unknown) => {
            held.set("bridge:send-draft:alice", JSON.stringify({ ...draft, from: { trustee: "alice", kind: 16, tag }, at: 1000 }));
            return takeDraft("alice", 2000, kept)!.draft.from;
        };
        // The largest, and the first a JS number does not hold: their digits, as they came.
        expect(through("18446744073709551615")).toEqual({ trustee: "alice", kind: 16, tag: "18446744073709551615" });
        expect(through("9007199254740993")).toEqual({ trustee: "alice", kind: 16, tag: "9007199254740993" });
        expect(through(7)).toEqual({ trustee: "alice", kind: 16, tag: 7 });
        expect(through("7")).toEqual({ trustee: "alice", kind: 16, tag: "7" });
        expect(through(0)).toEqual({ trustee: "alice", kind: 16, tag: 0 });
        // Not a tag: hex text, nothing, a fraction, a negative, more than 64 bits, a number that already lost digits.
        for (const bad of ["72656e74000000000000000000000000", "", "07", "1.5", 1.5, -1, "18446744073709551616", 2 ** 53, null, undefined, {}])
            expect(through(bad), String(bad)).toEqual({ trustee: "", kind: 0, tag: 0 });
        expect(sameTag(7, "7")).toBe(true);
        expect(sameTag("18446744073709551615", "18446744073709551614")).toBe(false);
    });
});

describe("what this browser cannot sign yet", () => {
    const HOSTS = "declined: this needs your confirmation, which this client cannot ask for yet";
    it("is known by the host's sentence", () => {
        expect(hostCannotConfirm(new Error(HOSTS))).toBe(true);
        expect(hostCannotConfirm(new Error("declined: You declined it in your wallet. Nothing was sent."))).toBe(false);
        expect(hostCannotConfirm(new Error("chain: insufficient balance"))).toBe(false);
    });
    it("is said plainly, with where it does work", () => {
        expect(APPROVED_NOT_SIGNED).toBe("Your wallet approved it, but this browser cannot sign it yet: a transaction that two apps add to. It works in the terminal client today.");
        expect(NOT_SIGNED).toBe("This browser cannot sign it yet: a transaction that two apps add to. It works in the terminal client today.");
    });
});

describe("a press for more that brought no row", () => {
    it("is said by the rows shown: no more just now where rows are shown, none so far where none is", () => {
        expect(noRowCame(100)).toBe("No more among the tokens looked at just now. There may be more than these 100: press Show more again.");
        expect(noRowCame(0)).toBe("None among the tokens looked at so far. There may be more: press Show more again.");
    });
});
