// ONE HOST FOR ALL OF A PERSON'S TABS, OR NO ACCOUNT IN THIS BROWSER (./one-host.ts; gofractally/psibase#3352): the one
// test, the words, the sign-in page's start, and where a host runs. (What the supervisor's frame does with these, with
// a browser's worker and locks stood in: frame-one-host.test.ts.)
import { afterEach, describe, expect, it, vi } from "vitest";

import { NOT_SHARED, NOT_SHARED_HERE, NoWorkerHere, SIGN_IN_WORDS, afterFailure, hostWay, madeHere, sharesHost, signInOrRefuse } from "./one-host";

const locks = { request: () => undefined };
/** A browser of today: the worker, and the locks. */
const current = { SharedWorker: class {}, navigator: { locks } };
/** The browser this is about: everything but the worker. */
const noWorker = { navigator: { locks } };

describe("THE ONE TEST (`sharesHost`)", () => {
    afterEach(() => {
        vi.unstubAllGlobals();
    });

    it("a browser with SharedWorker and the locks gives a person's tabs one host", () => {
        expect(sharesHost(current)).toBe(true);
    });

    it("a browser without SharedWorker does not", () => {
        expect(sharesHost(noWorker)).toBe(false);
    });

    it.each([
        { kind: "no locks", navigator: {} },
        { kind: "locks that cannot be asked", navigator: { locks: {} } },
        { kind: "no navigator", navigator: undefined },
    ])("nor one with the worker and $kind: the host could not learn that a frame is gone", ({ navigator }) => {
        expect(sharesHost({ SharedWorker: class {}, navigator })).toBe(false);
    });

    it("asked of nothing in particular, it reads the window it runs in", () => {
        vi.stubGlobal("navigator", { locks });
        vi.stubGlobal("SharedWorker", class {});
        expect(sharesHost()).toBe(true);
        vi.stubGlobal("SharedWorker", undefined);
        expect(sharesHost()).toBe(false);
    });
});

describe("the words", () => {
    it("the sign-in page's, under its title \"This browser can't sign in yet\"", () => {
        expect(SIGN_IN_WORDS).toBe("It cannot keep your open tabs in step. Update your browser. If this page opened inside another app, open it in your browser instead.");
    });

    it("the frame's, where the browser has no such worker: the same, with the browser named", () => {
        expect(NOT_SHARED).toBe("This browser cannot keep your open tabs in step. Update your browser. If this page opened inside another app, open it in your browser instead.");
    });

    it("the frame's, where the browser would not make the worker: nothing of updating, which would be untrue there", () => {
        expect(NOT_SHARED_HERE).toBe("This browser cannot keep your open tabs in step in this window. Try a window that is not private, or another browser.");
    });
});

describe("the sign-in page's start (`signInOrRefuse`)", () => {
    /** The page: what its screen was given to say, and how often the rest of it ran. */
    const page = () => {
        const seen = { said: [] as string[], went: 0 };
        return { seen, refuse: (words: string) => void seen.said.push(words), goOn: async () => void ++seen.went };
    };

    it("WITHOUT SharedWorker the page shows its screen with the words, and nothing else of it runs: no account is taken up and no passkey is asked for", async () => {
        const p = page();
        await signInOrRefuse(noWorker, p);
        expect(p.seen).toEqual({ said: ["It cannot keep your open tabs in step. Update your browser. If this page opened inside another app, open it in your browser instead."], went: 0 });
    });

    it("WITH it there is no screen, and the page goes on", async () => {
        const p = page();
        await signInOrRefuse(current, p);
        expect(p.seen).toEqual({ said: [], went: 1 });
    });

    it("it is over only when the page's own start is: what the page does after its start still comes after it", async () => {
        const order: string[] = [];
        let begin!: () => void;
        const begun = new Promise<void>((go) => (begin = go));
        const over = signInOrRefuse(current, {
            refuse: () => void order.push("the screen"),
            goOn: async () => {
                await begun;
                order.push("the page's start");
            },
        }).then(() => order.push("after it"));
        begin();
        await over;
        expect(order).toEqual(["the page's start", "after it"]);
    });
});

describe("where the host of an account or of a guest runs (`hostWay`)", () => {
    it("WITH the shared worker: in it, an account's and a guest's", () => {
        expect([hostWay("alice", true, false), hostWay("", true, false)]).toEqual(["shared", "shared"]);
    });

    it("WITHOUT it AN ACCOUNT gets no host: a host of the tab's own acts for no account", () => {
        expect(hostWay("alice", false, false)).toBe("refused");
    });

    it("WITHOUT it A GUEST's host runs in the tab's own frame: visitors keep reading", () => {
        expect(hostWay("", false, false)).toBe("frame");
    });

    it("`?host=frame` is a host in the frame for anybody, with the worker or without: the suites' way", () => {
        expect([hostWay("alice", true, true), hostWay("alice", false, true), hostWay("", true, true), hostWay("", false, true)]).toEqual(["frame", "frame", "frame", "frame"]);
    });
});

describe("a worker the browser has and would not make", () => {
    it("`madeHere` gives what was made", () => {
        expect(madeHere(() => 7)).toBe(7);
    });

    it("what the making throws is thrown on as `NoWorkerHere`, with what the browser threw kept and its words in the message", () => {
        const thrown = new Error("Access to shared workers is denied");
        let caught: unknown;
        try {
            madeHere(() => {
                throw thrown;
            });
        } catch (e) {
            caught = e;
        }
        expect(caught).toBeInstanceOf(NoWorkerHere);
        expect((caught as NoWorkerHere).thrown).toBe(thrown);
        expect((caught as NoWorkerHere).message).toBe("no shared worker here: Access to shared workers is denied");
    });

    it("AN ACCOUNT is then refused, in the words for that", () => {
        expect(afterFailure("alice", new NoWorkerHere(new Error("denied")))?.message).toBe("This browser cannot keep your open tabs in step in this window. Try a window that is not private, or another browser.");
    });

    it("AN ACCOUNT whose shared host failed for anything else gets no host either, and is told that failure: never that it was the browser", () => {
        const failure = new Error("the network's id could not be read");
        expect(afterFailure("alice", failure)).toBe(failure);
    });

    it("(a failure that is no Error is made one, with its words)", () => {
        expect(afterFailure("alice", "no answer")?.message).toBe("no answer");
    });

    it("A GUEST's host runs in the frame, whatever failed", () => {
        expect([afterFailure("", new NoWorkerHere(new Error("denied"))), afterFailure("", new Error("anything else"))]).toEqual([undefined, undefined]);
    });
});
