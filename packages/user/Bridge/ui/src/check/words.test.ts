import { describe, expect, it } from "vitest";

import { type Asked, answerWords, askView, readHeld, writeHeld, costWords, whoDelivers, askWhat, byItself, postView, fromNote, fromWords, hostsToAllow, isNotAllowed, plainWords, postFrom, postWhat, posted } from "./words";

const from = { chain: "aa".repeat(32), name: "alphanet", name_time: 1796688000, same_name: false, provider: "chaina.example", problem: "" };
const asked: Asked = { ok: true, why: "", token_name: "CFE", amount: "10.00", receiver: "bob", sender: "alice", from, here: "bb".repeat(32) };

describe("the check window's words", () => {
    it("says what is asked, and from where, never by a chain's id alone", () => {
        expect(askWhat(asked)).toBe("Can alice send 10.00 CFE to bob here?");
        // ONE PLAIN LINE: the name it has confirmed here. When, and what a name is worth, behind the (i).
        expect(fromWords(from)).toBe("From alphanet");
        expect(fromNote(from)).toBe("This network calls itself alphanet, as of 2026-12-08. That is what it calls itself: a name does not say who runs it.");
        expect(fromWords({ ...from, name: "", name_time: 0, provider: "" })).toBe("From a network whose name is not confirmed here yet");
        expect(fromWords({ ...from, name: "", name_time: 0 })).toBe("From chaina.example, whose name is not confirmed here yet");
        expect(fromNote({ ...from, name: "", name_time: 0 })).toBe("");
        // Two networks of one name here: told apart by the address, never by an id.
        expect(fromWords({ ...from, same_name: true })).toBe("From alphanet (chaina.example; another network here uses the same name)");
        expect(fromWords(from)).not.toContain("aaaaaaaa");
    });

    it("answers yes or no, and keeps the reason in the window", () => {
        expect(answerWords(asked, "bridge.chaina.example")).toBe("Yes: bob can receive it here. Go back to bridge.chaina.example to send.");
        expect(answerWords({ ...asked, ok: false, why: "its receiver is not an account here" }, "bridge.chaina.example")).toBe(
            "No: its receiver is not an account here. bridge.chaina.example was told no, and not why.",
        );
    });

    it("says what is posted and what the receiver will see", () => {
        expect(postWhat(asked)).toBe("10.00 CFE for bob");
        expect(postFrom(asked, "7")).toBe("From alphanet · sent as number 7");
        expect(posted(asked)).toBe("Arrived. bob can take it into their balance here.");
    });

    it("says WHO DELIVERS HERE before anything is answered or received: sent by dantheman there, signed in here as other111", () => {
        const now = { user: "other111", here: "closed.localhost", sender: "dantheman", there: "open.localhost" };
        expect(whoDelivers(now)).toEqual({
            you: "You are other111 on closed.localhost. This account will deliver the transfer here.",
            differs: "It was sent by dantheman on open.localhost. Here you are other111: each network has its own accounts, so that is normal.",
        });
        // The same name on both: nothing to remark on.
        expect(whoDelivers({ ...now, sender: "other111" }).differs).toBe("");
        // Nobody signed in: nobody delivers yet, and the window says to sign in elsewhere.
        expect(whoDelivers({ ...now, user: "" })).toEqual({ you: "", differs: "" });
        // What it costs that account, on the first-time screen; and who delivered, after.
        expect(costWords("other111")).toBe("It uses a little of other111's resources here.");
        const view = askView({ starting: false, signedIn: true, known: false, answered: null, seen: { ...asked, sender: "dantheman" }, site: "bridge.open.localhost", user: "other111" });
        expect(view.first).toBe("You have not answered this site before. It learns from the answer whether that account can receive this here. It uses a little of other111's resources here.");
        expect(posted(asked, "other111")).toBe("Delivered by other111. bob can take it into their balance here.");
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
            note: "Sign in here to answer: the answer is given as you, on this network.",
        });
        // Answered: the answer and no button. Without an account, yes says what then has to happen.
        expect(askView({ ...now, answered: true })).toEqual({ ...nothing, note: "Yes: bob can receive it here. Go back to bridge.chaina.example to send.", kind: "good" });
        expect(askView({ ...now, signedIn: false, answered: true })).toEqual({
            ...nothing,
            note: "Yes: bob can receive it here. Go back to bridge.chaina.example to send. Once sent, it arrives when someone with an account here opens it.",
            kind: "good",
        });
        const no = { ...asked, ok: false, why: "bob is not an account here" };
        expect(askView({ ...now, signedIn: false, answered: false, seen: no })).toEqual({ ...nothing, note: "No: bob is not an account here. bridge.chaina.example was told no, and not why.", kind: "bad" });
    });

    it("lets the receipt be posted only with somebody signed in and the proof in hand, and says which is missing", () => {
        const now = { starting: false, signedIn: true, proof: true, site: "bridge.chaina.example" };
        expect(postView(now)).toEqual({ go: true, signIn: false, note: "" });
        expect(postView({ ...now, starting: true })).toEqual({ go: false, signIn: false, note: "" });
        expect(postView({ ...now, proof: false })).toEqual({ go: false, signIn: false, note: "Waiting for bridge.chaina.example: a few seconds after it is sent." });
        // Nobody signed in: that first, whether or not the proof is here.
        expect(postView({ ...now, signedIn: false })).toEqual({
            go: false,
            signIn: true,
            note: "Sign in to receive it here: it is received as you, on this network. Anyone with an account here can do it. Until someone does, it has not arrived.",
        });
        expect(postView({ ...now, signedIn: false, proof: false }).signIn).toBe(true);
    });

    it("receives without a press only for a site answered before, a transfer that is the person's own or the one asked about here, and so many a day", () => {
        const now = { signedIn: "bob", known: true, asked, answeredThis: false, today: 0 };
        // Bob is its receiver.
        expect(byItself(now)).toBe("yes");
        // Its sender, by name.
        expect(byItself({ ...now, signedIn: "alice" })).toBe("yes");
        // A stranger's transfer: only the one this window was asked about in this session.
        expect(byItself({ ...now, signedIn: "carol" })).toBe("no");
        expect(byItself({ ...now, signedIn: "carol", answeredThis: true })).toBe("yes");
        // A site not answered before, nobody signed in, nothing read: never.
        expect(byItself({ ...now, known: false })).toBe("no");
        expect(byItself({ ...now, signedIn: "" })).toBe("no");
        expect(byItself({ ...now, asked: null })).toBe("no");
        // The day's count for the site.
        expect(byItself({ ...now, today: 19 })).toBe("yes");
        expect(byItself({ ...now, today: 20 })).toBe("limit");
    });

    it("KEEPS, ACROSS A SIGN-IN IN THE WINDOW, which app the dock said asks: a document loaded later is not told again", () => {
        const chain = "ab".repeat(32);
        const ask = { bridge: 1, type: "ask", id: "0123456789abcdef01234567", fromChain: chain, body: "AD4" };
        // As the first document kept it (the dock's word heard, the question in hand), read by the one after the sign-in.
        const kept = JSON.stringify({ site: "https://home.open.localhost:8841", ask, post: null, answered: null, app: "bridge" });
        expect(readHeld(kept)).toEqual({ site: "https://home.open.localhost:8841", ask, post: null, answered: null, app: "bridge" });
        // A PROOF IN HAND IS BYTES; the tab's storage holds text, so there (and only there) it is written as hex, and read back as the same bytes.
        const post = { bridge: 1 as const, type: "post" as const, id: ask.id, fromChain: chain, seq: "7", body: "AD4", proof: Uint8Array.from([0, 1, 254, 255]) };
        const stored = writeHeld({ site: "https://home.open.localhost:8841", ask: null, post, answered: null, app: "bridge" });
        expect(JSON.parse(stored).post.proof).toBe("0001feff");
        expect(readHeld(stored).post).toEqual(post);
        expect(readHeld(writeHeld({ site: null, ask: null, post: { ...post, proof: null }, answered: null, app: "" })).post).toEqual({ ...post, proof: null });
        // Nothing kept, what this window never wrote, another site's origin, an app's name that is none: as if nothing were kept.
        const nothing = { site: null, ask: null, post: null, answered: null, app: "" };
        expect(readHeld(null)).toEqual(nothing);
        expect(readHeld("not json")).toEqual(nothing);
        expect(readHeld(JSON.stringify({ site: "https://evil.example", ask, app: "bridge" }))).toEqual(nothing);
        expect(readHeld(JSON.stringify({ site: "https://home.open.localhost:8841", ask: { ...ask, type: "answer" }, app: "Bridge!" }))).toEqual({ ...nothing, site: "https://home.open.localhost:8841" });
    });
});
