// THE WORD THAT A TRANSACTION IS HANDED TO THE NETWORK, HEARD BY THE DOCK (sent-heard.ts): from whom it is taken,
// what is read of it, and that hearing it answers nobody and sets no timer.
import { afterEach, describe, expect, it, vi } from "vitest";

// (THE OTHER SIDE, as it is in the tree: the function by which a frame of the supervisor's says the word. What it
// posts is what is heard here, so that the two sides' texts for the word are held together by a run.)
import { saySent } from "../../../Supervisor/ui/src/host/sent-word";
import { SENT_WORD, sentHeard, sentListener } from "./sent-heard";
import { SENT_ATTR, SENT_WORDS, sentPulse } from "./sent-pulse";

const SUPERVISOR = "https://supervisor.psibase.example";
const HOME = "https://home.psibase.example";

/** The word as a frame of the supervisor's under the dock posts it, with the origin it is posted for. */
const said = (who: { background?: unknown } = {}) => {
    const posted: { message: unknown; target: string }[] = [];
    saySent(who, { top: { postMessage: (message, target) => void posted.push({ message, target }) }, location: { ancestorOrigins: [HOME] }, origin: SUPERVISOR });
    expect(posted).toHaveLength(1);
    return posted[0];
};

/** The account button, with a pulse that runs for as long as its attribute is there; and the dock's listener bound to it. */
const dock = () => {
    const attrs = new Map<string, string>();
    const line: string[] = [];
    const pulse = sentPulse({
        on: {
            getAttribute: (name) => attrs.get(name) ?? null,
            setAttribute: (name, value) => void attrs.set(name, value),
            removeAttribute: (name) => void attrs.delete(name),
            getAnimations: () => (attrs.has(SENT_ATTR) ? [{ animationName: `sent-${attrs.get(SENT_ATTR)}`, playState: "running" }] : []),
            addEventListener: () => undefined,
        },
        who: () => "alice",
        apart: () => false,
        say: (words) => void line.push(words),
    });
    return { hear: sentListener(() => SUPERVISOR, pulse), pulses: () => attrs.get(SENT_ATTR), line };
};

afterEach(() => void vi.useRealTimers());

describe("the word is taken from the supervisor's origin, and from nobody else", () => {
    it("AS A FRAME OF THE SUPERVISOR'S SAYS IT: heard, and it was posted for the dock's own origin", () => {
        const word = said();
        expect(word.target).toBe(HOME);
        expect(sentHeard({ data: word.message, origin: SUPERVISOR }, SUPERVISOR)).toEqual({ background: false });
        expect(sentHeard({ data: { type: SENT_WORD }, origin: SUPERVISOR }, SUPERVISOR)).toEqual({ background: false });
    });
    it("THE SAME WORD FROM ANY OTHER ORIGIN is not heard: an app's page, the dock's own, the same name in another scheme or on another network, none", () => {
        const word = said().message;
        for (const origin of ["https://tokens.psibase.example", HOME, "http://supervisor.psibase.example", "https://supervisor.other.example", "https://supervisor.psibase.example.evil.example", "null", ""])
            expect(sentHeard({ data: word, origin }, SUPERVISOR), origin).toBeUndefined();
        // (And the pulse does not start for it.)
        const d = dock();
        d.hear({ data: word, origin: "https://tokens.psibase.example" });
        expect([d.pulses(), d.line]).toEqual([undefined, []]);
    });
    it("A MESSAGE OF ANOTHER TYPE from the supervisor's origin is not heard: its other questions to the dock, and what is no message of its form", () => {
        for (const data of [{ type: "ROLES_SUBMIT", id: "q1", app: "tokens" }, { type: "ROLES_ASK", id: "q1", app: "tokens" }, { type: "transaction_sent" }, { type: [SENT_WORD] }, { background: true }, {}, SENT_WORD, null, undefined, 7])
            expect(sentHeard({ data, origin: SUPERVISOR }, SUPERVISOR), JSON.stringify(data)).toBeUndefined();
    });
});

describe("what is read of it, and what the dock does", () => {
    it("A SEND SOMEBODY IS AT THE PAGE FOR: the button pulses and the spoken line is set", () => {
        const d = dock();
        d.hear({ data: said().message, origin: SUPERVISOR });
        expect([d.pulses(), d.line]).toEqual(["a", [SENT_WORDS]]);
    });
    it("A BACKGROUND SEND, which is one only for the literal `true`: the button pulses and THE SPOKEN LINE IS NOT SET (it has a spoken line of its own)", () => {
        expect(sentHeard({ data: said({ background: true }).message, origin: SUPERVISOR }, SUPERVISOR)).toEqual({ background: true });
        const d = dock();
        d.hear({ data: said({ background: true }).message, origin: SUPERVISOR });
        expect([d.pulses(), d.line]).toEqual(["a", []]);
        // (Anything else in its place is a send like any other: it is spoken.)
        for (const background of ["true", 1, {}, [true], false, null]) {
            const other = dock();
            other.hear({ data: { type: SENT_WORD, background }, origin: SUPERVISOR });
            expect([other.pulses(), other.line], JSON.stringify(background)).toEqual(["a", [SENT_WORDS]]);
        }
    });
    it("HEARING IT ANSWERS NOBODY AND SETS NO TIMER: nothing is posted to the window it came from, and nothing waits", () => {
        vi.useFakeTimers();
        const posted: unknown[] = [];
        const source = { postMessage: (...args: unknown[]) => void posted.push(args) };
        const d = dock();
        for (const who of [{}, { background: true }]) {
            const event = { data: said(who).message, origin: SUPERVISOR, source };
            d.hear(event);
        }
        expect(d.pulses()).toBe("b");
        expect(posted).toEqual([]);
        expect(vi.getTimerCount()).toBe(0);
    });
});
