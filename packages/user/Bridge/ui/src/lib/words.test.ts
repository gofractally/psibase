import { describe, expect, it } from "vitest";

import { STATE } from "./plugin";
import {
    SIGN_IN,
    allowCommand,
    chainNameWords,
    dayOf,
    hostsToAllow,
    kindOf,
    linkParts,
    notAllowed,
    openedBy,
    providerKept,
    providerWords,
    APPROVED_NOT_SIGNED,
    NOT_SIGNED,
    hostCannotConfirm,
    receivedNotTaken,
    receivedSaid,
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

import { approvalPage, askHost, backToSend, keepDraft, needOf, takeDraft } from "./ask";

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
        expect(chainNameWords()).toBe("name not proven yet");
        expect(chainNameWords("", 0)).toBe("name not proven yet");
        // The day is the other chain's clock's, in seconds since 1970.
        expect(chainNameWords("ChainB", 1_797_000_000)).toBe("calls itself ChainB, as of 2026-12-11");
        expect(chainNameWords("ChainB", "1797000000")).toBe("calls itself ChainB, as of 2026-12-11");
        expect(chainNameWords("ChainB", 0)).toBe("calls itself ChainB");
        expect(dayOf(86_400)).toBe("1970-01-02");
    });
    it("is said by the host the person entered for it, or that none is entered", () => {
        expect(providerWords("")).toBe("no provider entered");
        expect(providerWords("chain-b.example")).toBe("chain-b.example");
    });
    it("has two hosts to allow, and a command for each", () => {
        expect(hostsToAllow(" chain-b.example:8443 ")).toEqual(["relay.chain-b.example:8443", "merkle.chain-b.example:8443"]);
        expect(allowCommand("relay.chain-b.example")).toBe("clpsi outside allow bridge relay.chain-b.example --via relay");
    });
    it("says what became of a provider entered", () => {
        expect(providerKept(" chain-b.example ")).toBe("Kept: that chain is reached through chain-b.example.");
        expect(providerKept("  ")).toBe("No provider is kept for that chain now.");
    });
});

describe("the sentences of a waiting transfer", () => {
    it("say each state", () => {
        const said = (state: string, problem = "") => waitingState(waiting(1, state, { problem }));
        expect(said(STATE.received)).toBe("Received.");
        expect(said(STATE.ready)).toBe("Ready.");
        expect(said(STATE.waiting)).toBe("Sent only a moment ago: it can be received shortly.");
        expect(said(STATE.expired)).toBe("Expired, not received. Void it; its sender then takes it back.");
        expect(said(STATE.voided)).toBe("Voided: it was not received in time. Its sender takes it back.");
        expect(said(STATE.lost)).toBe("Expired, and the time to void it has passed.");
        expect(said(STATE.notSent)).toBe("That chain knows no such transfer.");
        expect(said(STATE.notReceived)).toBe("Not received here yet. Enter where that chain is reached under “Other chains”, to see more and to receive it.");
        expect(said(STATE.unknown, "no provider of that chain is entered")).toBe("Not known: no provider of that chain is entered");
    });
    it("say what the link says, or why it says nothing", () => {
        expect(waitingWhat(waiting(1, STATE.ready))).toBe("10.00 wrapped CFE for bob");
        expect(waitingAbout(waiting(1, STATE.ready))).toBeNull();
        const bare = waiting(1, STATE.ready, { has_body: false, receiver: "", amount: "", token_name: "" });
        expect(waitingWhat(bare)).toBeNull();
        expect(waitingAbout(bare)).toBe("This link is incomplete: it does not say what the transfer is, so it cannot be received from here.");
        const notice = waiting(1, STATE.ready, { receiver: "" });
        expect(waitingWhat(notice)).toBeNull();
        expect(waitingAbout(notice)).toBe("Not a transfer: that chain's word that a transfer sent from here was not received in time.");
    });
    it("say what the bridge would refuse in place of the state", () => {
        expect(waitingNote(waiting(1, STATE.ready, { refused: "its receiver is not an account here" }))).toBe("The bridge would refuse it: its receiver is not an account here.");
        expect(waitingNote(waiting(1, STATE.ready))).toBe("Ready.");
    });
});

describe("the sentences of a transfer sent", () => {
    it("say each state", () => {
        const said = (state: string, more = {}) => sentState(progress(0, state, more));
        expect(said(STATE.sent)).toBe("Sent. It arrives when somebody receives it there with the link below. This chain is not told when it has: ask the receiver.");
        expect(said(STATE.canTakeBack)).toBe("It was not received in time and was voided there.");
        expect(said(STATE.canTakeBack, { has_body: false })).toBe("It was not received in time and was voided there. To take it back this device needs the transfer's link, which it does not have: the device it was sent from has it.");
        expect(said(STATE.takenBack)).toBe("It was not received in time, and you took it back.");
        expect(said(STATE.notSent)).toBe("This chain does not show this transfer as sent yet.");
        expect(said(STATE.unknown, { problem: "no such app: relay" })).toBe("Whether it was sent could not be read: no such app: relay");
    });
    it("say the two steps", () => {
        expect(steps(progress(0, STATE.sent))).toEqual([["Locked here", "done"], ["Received on that chain", "this chain is not told"]]);
        expect(steps(progress(0, STATE.canTakeBack))).toEqual([["Locked here", "done"], ["Received on that chain", "not received in time"]]);
        expect(steps(progress(0, STATE.notSent, { locked: false }))).toEqual([["Wrapped token on its way home from here", "not known"], ["Received on that chain", "this chain is not told"]]);
    });
    it("say until when it can be received, while it is shown as sent", () => {
        // 2026-12-11 14:40 UTC.
        expect(momentOf(1_797_000_000)).toBe("2026-12-11 14:40 UTC");
        expect(untilWhen(progress(0, STATE.sent, { expires: 1_797_000_000 }))).toBe("It can be received until 2026-12-11 14:40 UTC.");
        expect(untilWhen(progress(0, STATE.sent, { expires: "1797000000", expired: true }))).toBe(
            "It could be received until 2026-12-11. If it was not, it is first voided on the other chain; this chain is then told, and you take it back here.",
        );
        // Not known; and once this chain was told, the other sentences say it.
        expect(untilWhen(progress(0, STATE.sent))).toBeNull();
        expect(untilWhen(progress(0, STATE.canTakeBack, { expires: 1_797_000_000, expired: true }))).toBeNull();
        expect(untilWhen(progress(0, STATE.takenBack, { expires: 1_797_000_000, expired: true }))).toBeNull();
    });
    it("say a token of the send form by its name and what the person has", () => {
        expect(youHave("CFE", "120.00")).toBe("CFE   you have 120.00");
    });
    it("say when it can be taken back", () => {
        expect(takeBackAfter("7")).toBe("If it is not received in 7 days you can take it back.");
        expect(takeBackAfter("1")).toBe("If it is not received in 1 day you can take it back.");
        expect(takeBackAfter(" ")).toBe("If it is not received in 7 days you can take it back.");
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
});

describe("when the wallet needs the person", () => {
    const at = { protocol: "https:", host: "bridge.chain-a.example:8443" };
    const failure = new Error("needs-user: tokens Zq3_k-81AbCdEfGh: bridge asks to move 10.00 CFE: that is yours to decide, in tokens");
    it("the failure names the app, the request and the wallet's own sentence", () => {
        expect(needOf(failure)).toEqual({ app: "tokens", id: "Zq3_k-81AbCdEfGh", words: "bridge asks to move 10.00 CFE: that is yours to decide, in tokens" });
        expect(needOf("needs-user: tokens r41: bridge asks to read your balances")).toEqual({ app: "tokens", id: "r41", words: "bridge asks to read your balances" });
    });
    it("no other failure is one", () => {
        for (const text of [
            "needs-user: relay r41: something",
            "needs-user: tokens r/41: x",
            "needs-user: alice's vault is locked. Use your passkey to unlock it, then try again.",
            "needs-user: this needs a question the supervisor cannot ask from here",
            "not-granted: no",
            "declined: You declined it in your wallet. Nothing was sent.",
            "chain: needs-user: tokens r41: x",
        ])
            expect(needOf(new Error(text)), text).toBeNull();
    });
    it("the way there is the wallet's own approval page of this network, with the request and the account and nothing else", () => {
        expect(approvalPage(needOf(failure)!, "alice", at)).toBe("https://tokens.chain-a.example:8443/approve.html?request=Zq3_k-81AbCdEfGh&user=alice");
    });
    it("framed, the host is told instead: one message, to the home page's origin", () => {
        const posted: unknown[][] = [];
        askHost(needOf(failure)!, "alice", at, (message, origin) => posted.push([message, origin]));
        expect(posted).toEqual([[{ dock: 1, type: "needs-user", app: "tokens", request: "Zq3_k-81AbCdEfGh", user: "alice" }, "https://home.chain-a.example:8443"]]);
    });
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
        const draft = { token: "cfe", amount: "10", chain: "bb".repeat(32), provider: "chain-b.example", receiver: "bob", days: "3", from: { trustee: "alice", kind: 16, tag: "72656e74000000000000000000000000" } };
        keepDraft("alice", draft, kept);
        expect(takeDraft("bob", kept)).toBeNull();
        expect(takeDraft("alice", kept)).toEqual({ ...draft, again: false });
        expect(takeDraft("alice", kept)).toBeNull();
        keepDraft("alice", { ...draft, again: true }, kept);
        expect(takeDraft("alice", kept)).toEqual({ ...draft, again: true });
        held.set("bridge:send-draft:alice", "not json");
        expect(takeDraft("alice", kept)).toBeNull();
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
    it("know the plugin's answer where the wallet's part of a receive was not signed", () => {
        expect(receivedNotTaken("Received, not yet in your balance. Taking it into your balance was refused: x. It shows under …")).toBe(true);
        expect(receivedNotTaken("Received: 10.00 wrapped CFE is in your balance.")).toBe(false);
        expect(receivedNotTaken("It was received here already.")).toBe(false);
        expect(receivedSaid(`Received, not yet in your balance. Taking it into your balance was refused: ${HOSTS}`)).toBe(`Received, not yet in your balance. ${NOT_SIGNED}`);
        expect(receivedSaid("Received, not yet in your balance. Taking it into your balance was refused: chain: frozen")).toBe("Received, not yet in your balance. Taking it into your balance was refused: chain: frozen");
        expect(receivedSaid("Received: 10.00 wrapped CFE is in your balance.")).toBe("Received: 10.00 wrapped CFE is in your balance.");
    });
});
