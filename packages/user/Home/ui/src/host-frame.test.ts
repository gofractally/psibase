// THE PAGE'S ONE FRAME OF THE SUPERVISOR'S HOST (carry.ts `startHostFrame`, `oneHostFrame`), as far as it is not the
// carrier's: that the page has one; the one question with one port for its one answer (`ask`), which is what a
// visitor's dock puts to the frame (enroll.ts); and a carrier that is started on a frame which is up already.
//
// WHAT IS PLAYED: the dock's page as far as the frame's making touches it (a document that makes a frame, a window that
// takes listeners), and the frame's side of a port. WHAT IS REAL: the frame's making, its listener, its waiting for
// the hello, the port, and the carrier.
import { afterEach, describe, expect, it, vi } from "vitest";

import { PROTOCOL, READY, REQUEST, oneHostFrame, startCarrier, startHostFrame } from "./carry";

const SUPERVISOR = "https://supervisor.example";
const ANSWERS = ["session", "erase-kept"];
const HELLO = { type: READY, protocol: PROTOCOL, answers: ANSWERS };

/** The dock's page: each frame it makes, and the hand that delivers a message to the page as the browser would. */
const page = () => {
    const frames: { id: string; dataset: Record<string, string>; src: string; hidden: boolean; title: string; contentWindow: { postMessage: ReturnType<typeof vi.fn> } }[] = [];
    const listeners: ((event: object) => void)[] = [];
    vi.stubGlobal("document", {
        createElement: () => {
            const frame = { id: "", dataset: {}, src: "", hidden: false, title: "", contentWindow: { postMessage: vi.fn() } };
            frames.push(frame);
            return frame;
        },
        body: { append: () => undefined },
    });
    vi.stubGlobal("window", { addEventListener: (_type: string, hear: (event: object) => void) => void listeners.push(hear) });
    /** The frame `made` says `data`, from its own window at the supervisor's origin. */
    const says = (made: number, data: object) => listeners.forEach((hear) => hear({ source: frames[made].contentWindow, origin: SUPERVISOR, data }));
    /** What was posted to the frame `made`: the message, whom it is addressed to, and what went with it. */
    const posted = (made: number) => frames[made].contentWindow.postMessage.mock.calls as [Record<string, unknown>, string, MessagePort[]?][];
    return { frames, says, posted };
};

afterEach(() => vi.unstubAllGlobals());

describe("THE PAGE HAS ONE FRAME OF THE SUPERVISOR'S HOST (`oneHostFrame`)", () => {
    it("asked for twice, by a visitor's sign-up app and then by an account's start: one frame is made, at the supervisor's host page, and both are handed the same one", () => {
        const p = page();
        const one = oneHostFrame(SUPERVISOR);
        const before = p.frames.length;
        const [first, second] = [one(), one()];
        expect([before, p.frames.map((frame) => frame.src), first === second]).toEqual([0, [`${SUPERVISOR}/host.html`], true]);
    });
});

describe("ONE QUESTION WITH ONE PORT FOR ITS ONE ANSWER (`ask`)", () => {
    it("ASKED BEFORE THE FRAME HAS SAID HELLO: nothing is posted until it has; then the question goes to that frame's window, addressed to the supervisor's origin, with one port; and what the frame answers on the port is the answer, bytes as bytes", async () => {
        const p = page();
        const frame = startHostFrame(SUPERVISOR);
        const asked = frame.ask({ type: "dock/sign-up-app" });
        const before = p.posted(0).length;
        p.says(0, HELLO);
        const [message, to, ports] = p.posted(0)[0];
        expect([before, message, to, ports?.length]).toEqual([0, { type: "dock/sign-up-app" }, SUPERVISOR, 1]);
        ports![0].postMessage({ is: "made", owner: Uint8Array.of(1, 2), active: Uint8Array.of(3) });
        expect(await asked).toEqual({ is: "made", owner: Uint8Array.of(1, 2), active: Uint8Array.of(3) });
        ports![0].close();
    });

    it("TWO QUESTIONS: each has a port of its own, and each is answered by what came on its own", async () => {
        const p = page();
        const frame = startHostFrame(SUPERVISOR);
        p.says(0, HELLO);
        const [first, second] = [frame.ask({ type: "dock/sign-up-app" }), frame.ask({ type: "dock/enrollment", word: "w", name: "alice" })];
        const [one, two] = [p.posted(0)[0][2]![0], p.posted(0)[1][2]![0]];
        two.postMessage({ is: "none" });
        one.postMessage({ asked: true, app: "shop" });
        expect([await first, await second, one === two]).toEqual([{ asked: true, app: "shop" }, { is: "none" }, false]);
        one.close();
        two.close();
    });
});

describe("A CARRIER STARTED ON A FRAME THAT IS UP ALREADY (a visitor's sign-up app had it made; then somebody is signed in)", () => {
    const DEPS = { parted: () => false, unpublished: () => undefined, tell: () => undefined, who: () => "alice1", present: () => undefined, dismiss: () => undefined, serves: () => true, asks: () => true, device: () => undefined };

    it("THE CARRIER IS TOLD AT ONCE THAT THE FRAME IS UP, with what the frame's hello named; no second frame is made, and what the carrier posts goes to that frame's window", () => {
        const p = page();
        const frame = startHostFrame(SUPERVISOR);
        p.says(0, HELLO);
        const carry = startCarrier(frame, DEPS);
        const takes: boolean[] = [];
        carry.eraseTaken((now) => void takes.push(now));
        carry.from(1, "shop", { type: REQUEST, channel: "c1", action: "open" });
        expect([takes, p.frames.length, p.posted(0).map(([message, to]) => [message.action, to])]).toEqual([[true], 1, [["open", SUPERVISOR]]]);
    });

    it("A FRAME THAT NOBODY HEARS YET takes its hello and whatever else it says, and nothing fails", () => {
        const p = page();
        startHostFrame(SUPERVISOR);
        p.says(0, HELLO);
        p.says(0, { type: "anything" });
        p.says(0, HELLO);
        expect(p.frames[0].dataset).toEqual({ dock: "1", answers: JSON.stringify(ANSWERS), ready: "1" });
    });
});
