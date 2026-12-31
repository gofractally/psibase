// THE PULSE ON THE ACCOUNT BUTTON (sent-pulse.ts): which value a send sets, when the attribute comes off, when
// nothing is set at all, and that no timer is in any of it.
import { afterEach, describe, expect, it, vi } from "vitest";

import { SENT_ATTR, SENT_WORDS, mayPulse, nextSent, sentKeyframes, sentOver, sentPulse } from "./sent-pulse";

/**
 * THE ACCOUNT BUTTON AS A BROWSER HAS IT, as far as the pulse goes. Style gives it the one animation its attribute
 * names, and none where the button is not drawn; a change of that name cancels the animation that runs and starts a
 * new one from its beginning, and THE SAME NAME AGAIN IS THE SAME ANIMATION, ended or not; an animation that ended
 * or was cancelled is no longer among the button's. STYLE IS BROUGHT UP TO DATE ONLY WHEN IT IS READ (`getAnimations`)
 * AND AT A FRAME, and the events of an end or a cancel reach the listeners at a frame, in the order they happened
 * (`frame`). (That browsers do so is what the walk on the dummy-hooks page holds: e2e/sent-pulse-mock.mjs.)
 */
const button = (drawn = true) => {
    const attrs = new Map<string, string>();
    /** The animation style has made for the name the attribute gave when style was last brought up to date; it may have ended. */
    let styled: { animationName: string; playState: string } | undefined;
    let started = 0;
    const queued: { type: string; animationName: string }[] = [];
    const listeners: { type: string; listener: (event?: unknown) => void }[] = [];
    /** Style is brought up to date with the attribute. */
    const restyle = () => {
        const value = attrs.get(SENT_ATTR);
        const want = drawn && value !== undefined ? sentKeyframes(value) : undefined;
        if (styled?.animationName === want) return;
        if (styled?.playState === "running") {
            styled.playState = "idle";
            queued.push({ type: "animationcancel", animationName: styled.animationName });
        }
        styled = want ? { animationName: want, playState: "running" } : undefined;
        if (styled) ++started;
    };
    const hand = (event: { type: string; animationName: string }) => {
        for (const l of listeners.filter((l) => l.type === event.type)) l.listener(event);
    };
    return {
        getAttribute: (name: string) => attrs.get(name) ?? null,
        setAttribute: (name: string, value: string) => void attrs.set(name, value),
        removeAttribute: (name: string) => void attrs.delete(name),
        getAnimations: () => (restyle(), styled?.playState === "running" ? [styled] : []),
        addEventListener: (type: string, listener: (event?: unknown) => void) => void listeners.push({ type, listener }),
        /** The animation that runs comes to its end by itself: its event is on its way. */
        end: () => {
            if (styled?.playState !== "running") return;
            styled.playState = "finished";
            queued.push({ type: "animationend", animationName: styled.animationName });
        },
        /** The button is not drawn from now on: at the next style what runs on it is cancelled, and nothing starts. */
        hide: () => void (drawn = false),
        /** A frame: the events so far reach the listeners, and then style is brought up to date. */
        frame: () => {
            for (const event of queued.splice(0)) hand(event);
            restyle();
        },
        /** An event of an animation under the button (a child's own) reaches the button's listeners. */
        fromChild: (type: string, animationName: string) => hand({ type, animationName }),
        value: () => attrs.get(SENT_ATTR),
        /** How many animations style has started on the button so far. */
        started: () => started,
        /** The keyframes of the animation that runs on the button, as style stands. */
        runs: () => (styled?.playState === "running" ? styled.animationName : undefined),
    };
};

/** The pulse bound to a button, with the dock's facts: who is signed in, whether the dock is apart; and each thing the spoken line was given. */
const bound = (b = button(), now: { who?: string | null; apart?: boolean } = {}) => {
    const state = { who: "alice" as string | null | undefined, apart: false, ...now };
    const said: string[] = [];
    const pulse = sentPulse({ on: b, who: () => state.who, apart: () => state.apart, say: (words) => void said.push(words) });
    return { b, pulse, said, state, line: () => said[said.length - 1] ?? "" };
};

afterEach(() => void vi.useRealTimers());

describe("the value a send sets", () => {
    it("the other one each time: none, a, b, a. So a send during a pulse starts a new animation from its beginning", () => {
        expect([nextSent(null), nextSent(undefined), nextSent("a"), nextSent("b"), nextSent("x"), nextSent("")]).toEqual(["a", "a", "b", "a", "a", "a"]);
        const { b, pulse } = bound();
        const seen: (string | undefined)[] = [];
        for (let i = 0; i < 3; ++i) {
            pulse.sent();
            seen.push(b.value(), b.runs());
        }
        expect(seen).toEqual(["a", "sent-a", "b", "sent-b", "a", "sent-a"]);
        expect(b.started()).toBe(3);
    });
    it("THE OTHER THAN THE LAST ONE SET, also when the attribute is gone: a pulse has ended and style was not brought up to date since, the account changes, a send follows at once, and it pulses", () => {
        const { b, pulse, line } = bound();
        pulse.sent();
        expect([b.value(), b.runs()]).toEqual(["a", "sent-a"]);
        // (Ended; no frame since, so its event is not handed over and style still has that animation.)
        b.end();
        pulse.clear();
        expect(b.value()).toBeUndefined();
        pulse.sent();
        expect([b.value(), b.runs(), b.started(), line()]).toEqual(["b", "sent-b", 2, SENT_WORDS]);
        // (The first pulse's end arrives now, and takes nothing off.)
        b.frame();
        expect([b.value(), b.runs()]).toEqual(["b", "sent-b"]);
    });
});

describe("the attribute is on the button only while the animation it names runs", () => {
    it("the rule: over when no animation named for THE CURRENT value is running", () => {
        const running = (value: string) => ({ animationName: sentKeyframes(value), playState: "running" });
        expect(sentOver("a", [])).toBe(true);
        expect(sentOver("a", [running("a")])).toBe(false);
        expect(sentOver("a", [{ animationName: "sent-a", playState: "paused" }])).toBe(false);
        // (Another value's, another element's keyframes, one that ended, one that was cancelled: none of them is this pulse.)
        expect(sentOver("a", [running("b"), { animationName: "intro-dot", playState: "running" }, { playState: "running" }])).toBe(true);
        expect(sentOver("a", [{ animationName: "sent-a", playState: "finished" }, { animationName: "sent-a", playState: "idle" }])).toBe(true);
        // (No value: there is nothing to take off.)
        expect([sentOver(null, []), sentOver(undefined, [])]).toEqual([false, false]);
    });
    it("THE PULSE'S OWN END takes it off and empties the spoken line; an event that arrives while the pulse still runs takes nothing off", () => {
        const { b, pulse, line } = bound();
        pulse.sent();
        b.frame();
        // (The end of a child's own animation is heard on the button too.)
        b.fromChild("animationend", "intro-dot");
        b.fromChild("animationcancel", "intro-dot");
        expect([b.value(), b.runs(), line()]).toEqual(["a", "sent-a", SENT_WORDS]);
        b.end();
        // (Until the event is handed over nothing has changed.)
        expect([b.value(), line()]).toEqual(["a", SENT_WORDS]);
        b.frame();
        expect([b.value(), b.runs(), line()]).toEqual([undefined, undefined, ""]);
    });
    it("A, B, A: the cancel of the FIRST pulse is heard while the value is `a` again, and the third pulse is not taken down by it", () => {
        const { b, pulse, line } = bound();
        pulse.sent();
        pulse.sent();
        pulse.sent();
        // (Two cancels are on their way: of the first `a`, and of `b`.)
        b.frame();
        expect([b.value(), b.runs(), line()]).toEqual(["a", "sent-a", SENT_WORDS]);
        b.end();
        b.frame();
        expect([b.value(), line()]).toEqual([undefined, ""]);
    });
    it("A BUTTON THAT IS NOT DRAWN starts no animation and sends no event: the attribute is off again when `sent` returns", () => {
        const { b, pulse, said } = bound(button(false));
        pulse.sent();
        expect([b.value(), b.started()]).toEqual([undefined, 0]);
        expect(said).toEqual([SENT_WORDS, ""]);
    });
    it("THE BUTTON STOPS BEING DRAWN IN THE MIDDLE OF A PULSE (a cancel, and no end): the attribute comes off and the line is emptied", () => {
        const { b, pulse, line } = bound();
        pulse.sent();
        expect(b.runs()).toBe("sent-a");
        b.hide();
        // (One frame cancels it; the next hands the cancel over.)
        b.frame();
        expect([b.value(), b.runs()]).toEqual(["a", undefined]);
        b.frame();
        expect([b.value(), line()]).toEqual([undefined, ""]);
    });
});

describe("the spoken line", () => {
    it("A BACKGROUND SEND PULSES AND THE LINE IS NOT SET; a send somebody is at the page for, during that pulse, sets it, and the pulse's end empties it", () => {
        const { b, pulse, said } = bound();
        pulse.sent(true);
        expect([b.value(), b.runs(), said]).toEqual(["a", "sent-a", []]);
        pulse.sent();
        expect([b.value(), said]).toEqual(["b", [SENT_WORDS]]);
        // (A background send during a spoken pulse leaves the words as they are.)
        pulse.sent(true);
        expect([b.value(), said]).toEqual(["a", [SENT_WORDS]]);
        b.end();
        b.frame();
        expect([b.value(), said]).toEqual([undefined, [SENT_WORDS, ""]]);
    });
});

describe("when nothing pulses", () => {
    it("NOBODY SIGNED IN, or THE DOCK APART: a send sets no attribute, starts nothing and says nothing", () => {
        expect([mayPulse("alice", false), mayPulse(null, false), mayPulse(undefined, false), mayPulse("", false), mayPulse("alice", true)]).toEqual([true, false, false, false, false]);
        for (const now of [{ who: null }, { who: undefined }, { who: "" }, { who: "alice", apart: true }]) {
            const { b, pulse, said } = bound(button(), now);
            pulse.sent();
            pulse.sent(true);
            b.frame();
            expect([b.value(), b.started(), said]).toEqual([undefined, 0, []]);
        }
    });
    it("THE ACCOUNT CHANGES (`clear`): the attribute is off and the line empty, in the middle of a pulse too", () => {
        const { b, pulse, line } = bound();
        pulse.sent();
        expect([b.value(), b.runs()]).toEqual(["a", "sent-a"]);
        pulse.clear();
        expect([b.value(), line()]).toEqual([undefined, ""]);
        // (The animation that ran is cancelled by that at the next style; its event changes nothing.)
        b.frame();
        b.frame();
        expect([b.value(), b.runs(), line()]).toEqual([undefined, undefined, ""]);
    });
});

describe("no timer is in it", () => {
    it("through a send, the pulse's end, a second send, a background send and an account change, no timer waits at any moment", () => {
        vi.useFakeTimers();
        const { b, pulse } = bound();
        const waiting: number[] = [];
        const step = (does: () => void) => {
            does();
            waiting.push(vi.getTimerCount());
        };
        step(() => pulse.sent());
        step(() => (b.end(), b.frame()));
        // (What was to come off came off with no clock moved.)
        expect(b.value()).toBeUndefined();
        step(() => pulse.sent());
        step(() => pulse.sent(true));
        step(() => pulse.clear());
        expect(waiting).toEqual([0, 0, 0, 0, 0]);
    });
});
