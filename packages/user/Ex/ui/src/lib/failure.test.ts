import { describe, expect, it } from "vitest";

import type { Undecided } from "../hooks";
import { KINDS, brokeOff, failureSaid, kindOf, undecidedWords, unreadQuote, unreadSaid } from "./failure";

// What the wallet's question came back as on the demo, when it was closed: the page printed all of it.
const ASKED = "needs-user: tokens c8c6aa01f3: Wallet needs your OK: @ex wants to move 0.00197838 ex.#5.";
/** A person's sentence, as the page's table would say it: marked, so that it is seen where one is used. */
const sentence = (text: string) => `<${text}>`;
const said = (refused: string, how?: Undecided | null) => failureSaid(refused, how, sentence);

describe("how a failure is said", () => {
    it("the kind of a text is the library's: the word before the first colon and space where it names one, an answer that never came where the text says so, and a plugin's own words otherwise", () => {
        expect(kindOf("chain: insufficient funds")).toEqual({ kind: "chain", text: "insufficient funds" });
        expect(kindOf(ASKED)).toEqual({ kind: "needs-user", text: "tokens c8c6aa01f3: Wallet needs your OK: @ex wants to move 0.00197838 ex.#5." });
        expect(kindOf("timed out")).toEqual({ kind: "unknown-outcome", text: "timed out" });
        expect(kindOf("declined")).toEqual({ kind: "declined", text: "" });
        expect(kindOf("declined: closed by the person")).toEqual({ kind: "declined", text: "closed by the person" });
        // no kind named: the whole of it is the plugin's sentence (a colon in a sentence names none; nor does a kind with no space after it)
        expect(kindOf("insufficient funds")).toEqual({ kind: "plugin", text: "insufficient funds" });
        expect(kindOf("pool too small: 3 left")).toEqual({ kind: "plugin", text: "pool too small: 3 left" });
        expect(kindOf("host:no network")).toEqual({ kind: "plugin", text: "host:no network" });
        expect(kindOf("Host: no network")).toEqual({ kind: "plugin", text: "Host: no network" });
    });

    it("what the chain refused and what a plugin said are a person's sentences, said as the page says the exchange's refusals; nothing is behind Details", () => {
        expect(said("chain: insufficient funds")).toEqual({ text: "<insufficient funds>", calm: false, raw: null });
        expect(said("would cross")).toEqual({ text: "<would cross>", calm: false, raw: null });
    });

    it("the wallet's no is Declined, said calmly; with nothing more to it, nothing is behind Details", () => {
        expect(said("declined")).toEqual({ text: "Declined", calm: true, raw: null });
        expect(said("declined: closed by the person")).toEqual({ text: "Declined", calm: true, raw: "declined: closed by the person" });
    });

    it("the wallet's question that ended with no answer: one plain line where how is not said, its own words for each way it ended, and never a word of the text that came", () => {
        expect(said(ASKED)).toEqual({ text: "The wallet's question was not answered", calm: true, raw: ASKED });
        expect(said(ASKED, null).text).toBe("The wallet's question was not answered");
        const each = (["closed", "busy", "blocked", "cannot-show"] as const).map((how) => said(ASKED, how));
        expect(each.map((s) => s.text)).toEqual(["Not approved", "The wallet was asking something else. Try again", "Blocked. Allow it in Home's Settings › Apps", "The wallet's question could not be shown"]);
        expect(each.every((s) => s.calm && s.raw === ASKED)).toBe(true);
        // (how it ended is Home's word about the wallet's question: it changes nothing of another kind)
        expect(said("host: no network", "blocked").text).toBe("Could not be sent");
        expect(undecidedWords("something new" as Undecided)).toBe("The wallet's question was not answered");
    });

    it("every other kind has its own few words, whatever its text; the text is behind Details and nowhere in the words", () => {
        const WORDS: Record<string, string> = {
            "unknown-outcome": "No answer came. Check before trying again",
            "instance-ended": "Interrupted. Try again",
            "not-signed-in": "Sign in",
            host: "Could not be sent",
            "no-place": "The network is busy",
            lost: "Connection lost",
            "too-slow": "Connection too slow",
            reset: "Out of date. Try again",
            refused: "Not available now",
            "key-replaced": "Sign in again",
            "out-of-fuel": "Out of fuel",
            "not-allowed": "Not allowed",
            "vault-locked": "Locked. Unlock with your passkey",
            "vault-apart": "Not available on this page",
            "other-passkey": "Another passkey is needed",
        };
        const TEXT = "tx 9f3a of alice42 for 12.5 at host-7";
        const rest = KINDS.filter((k) => k !== "declined" && k !== "chain" && k !== "needs-user");
        expect(Object.fromEntries(rest.map((k) => [k, said(`${k}: ${TEXT}`).text]))).toEqual(WORDS);
        for (const k of rest) expect(said(`${k}: ${TEXT}`)).toEqual({ text: WORDS[k], calm: false, raw: `${k}: ${TEXT}` });
        expect(said("timed out")).toEqual({ text: "No answer came. Check before trying again", calm: false, raw: "timed out" });
    });

    it("a reading that could not be had is said by the kind of what failed the read, never by its text, which is behind Details; where it names no kind of its own words, only that it is not to be had", () => {
        const TEXT = "quote 41 of alice42 could not be read at node-7";
        // no kind named; nothing said at all
        expect(unreadSaid(TEXT)).toEqual({ text: "Not available now", calm: false, raw: TEXT });
        expect(unreadSaid("")).toEqual({ text: "Not available now", calm: false, raw: null });
        // a kind whose text would be a sentence for a press, or whose words speak of what a press sent: nobody pressed
        const OF_A_PRESS = ["chain: no row 41", "needs-user: tokens c8c6", "declined: by alice42", "declined", `host: ${TEXT}`, `unknown-outcome: ${TEXT}`, "timed out"];
        expect(OF_A_PRESS.map((why) => unreadSaid(why))).toEqual(OF_A_PRESS.map((raw) => ({ text: "Not available now", calm: false, raw })));
        // a kind that has its own few words says them, as a press that failed so does
        expect([unreadSaid(`lost: ${TEXT}`), unreadSaid(`too-slow: ${TEXT}`), unreadSaid(`out-of-fuel: ${TEXT}`)]).toEqual([
            { text: "Connection lost", calm: false, raw: `lost: ${TEXT}` },
            { text: "Connection too slow", calm: false, raw: `too-slow: ${TEXT}` },
            { text: "Out of fuel", calm: false, raw: `out-of-fuel: ${TEXT}` },
        ]);
        for (const k of KINDS.filter((k) => !["chain", "needs-user", "declined", "host", "unknown-outcome"].includes(k))) expect(unreadSaid(`${k}: ${TEXT}`).text).toBe(failureSaid(`${k}: ${TEXT}`, null, sentence).text);
        // the reading itself: every figure nought, the refusal that says it was not read, and what failed the read as it came
        expect(unreadQuote(TEXT)).toEqual({ base: 0n, quote: 0n, fee: 0n, at_most: 0n, levels: 0, rests_at: null, rests: 0n, returned: 0n, minimum: 0n, least_take: 0n, reach: null, refused: "not read", unread: TEXT, surcharge: 0n, refusal: null, margin: null });
    });

    it("a press that broke off in the page itself says so in two words, and what broke is behind Details", () => {
        expect([brokeOff(new Error("x is undefined")), brokeOff("no")]).toEqual([{ text: "Something went wrong", calm: false, raw: "x is undefined" }, { text: "Something went wrong", calm: false, raw: "no" }]); // prettier-ignore
    });
});
