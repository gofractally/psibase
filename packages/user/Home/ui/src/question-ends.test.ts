// HOW ANOTHER APP'S QUESTION ENDS, AND WHAT IS SAID OF IT TO THE PAGE THAT ASKED (question-ends.ts): the dock's page
// and the mock give it what they know and what to call; here a stand-in does, and records what it was told to do.
import { describe, expect, it } from "vitest";

import { ASK_AGAIN_MS, blockWords, blockedWords } from "./arrive";
import { type Question, questionEnds } from "./question-ends";

/** ex's page (the app in front) made a call that needs tokens' answer: tokens' request `request`. */
const asked = (request: string, more: Partial<Question> = {}): Question => ({ app: "tokens", request, askerApp: "ex", channel: "ex:1:main", ...more });

const made = () => {
    const state = {
        up: undefined as Question | undefined,
        front: "ex" as string | undefined,
        loaded: new Set(["ex", "tokens", "chat"]),
        installed: new Set(["ex", "tokens", "chat"]),
        asks: undefined as Record<string, boolean> | undefined,
        now: 100_000,
    };
    /** What the supervisor was told: which request ended with nothing decided, and how. */
    const said: string[] = [];
    /** The window: what went up and came down, in order. */
    const window: string[] = [];
    const written: (Record<string, boolean> | undefined)[] = [];
    const q = questionEnds<Question>({
        up: () => state.up,
        front: () => state.front,
        loaded: (app) => state.loaded.has(app),
        mayShow: (app) => state.installed.has(app),
        asks: () => state.asks,
        putAsks: (asks) => {
            state.asks = asks;
            written.push(asks);
        },
        now: () => state.now,
        show: (question) => {
            state.up = question;
            window.push(`up ${question.request}`);
        },
        takeDown: () => {
            window.push(`down ${state.up?.request}`);
            state.up = undefined;
        },
        undecided: (question, how) => void said.push(`${question.request} ${how}`),
        draw: () => undefined,
    });
    return { q, state, said, window, written };
};

describe("how a question ends with nothing decided, as the page that asked is told", () => {
    it("closed: the person closed the window; the window comes down and the page is told `closed`", () => {
        const h = made();
        h.q.arrives(asked("a"));
        expect(h.window).toEqual(["up a"]);
        expect(h.said).toEqual([]);
        h.q.closed();
        expect(h.window).toEqual(["up a", "down a"]);
        expect(h.said).toEqual(["a closed"]);
    });

    it("decided: the window comes down and nothing is said of how (the owning plugin answers)", () => {
        const h = made();
        h.q.arrives(asked("a"));
        h.q.over();
        expect(h.window).toEqual(["up a", "down a"]);
        expect(h.said).toEqual([]);
    });

    it("busy: a second question while one is up is answered `busy` at once, and the one that is up stays", () => {
        const h = made();
        h.q.arrives(asked("a"));
        h.q.arrives(asked("b"));
        expect(h.said).toEqual(["b busy"]);
        expect(h.window).toEqual(["up a"]);
        expect(h.state.up?.request).toBe("a");
    });

    it("the same request said again while its page is up is that page's: nothing is answered and nothing new goes up", () => {
        const h = made();
        h.q.arrives(asked("a"));
        h.q.arrives(asked("a"));
        expect(h.said).toEqual([]);
        expect(h.window).toEqual(["up a"]);
        // (The same id on another page's channel is another call's.)
        h.q.arrives(asked("a", { channel: "ex:2:main" }));
        expect(h.said).toEqual(["a busy"]);
    });

    it("cannot-show: the page that asked is not in front, or its page is not loaded: nothing goes up", () => {
        const h = made();
        h.state.front = "chat";
        h.q.arrives(asked("a"));
        h.state.front = undefined;
        h.q.arrives(asked("b"));
        h.state.front = "ex";
        h.state.loaded.delete("ex");
        h.q.arrives(asked("c"));
        expect(h.said).toEqual(["a cannot-show", "b cannot-show", "c cannot-show"]);
        expect(h.window).toEqual([]);
    });

    it("cannot-show: the app whose answer is needed has no page the dock may frame; the bar says so over the app that asked, until OK", () => {
        const h = made();
        h.state.installed.delete("tokens");
        h.q.arrives(asked("a"));
        expect(h.said).toEqual(["a cannot-show"]);
        expect(h.window).toEqual([]);
        expect(h.q.bar()).toEqual({ kind: "refused", app: "tokens", askerApp: "ex" });
        h.q.refusedOk();
        expect(h.q.bar()).toBeUndefined();
    });

    it("blocked: the account blocked the app's requests; every request is answered `blocked`, nothing goes up and no block is offered: the bar says that it is blocked", () => {
        const h = made();
        h.state.asks = { ex: false };
        h.q.arrives(asked("a"));
        h.state.now += 100;
        h.q.arrives(asked("b"));
        expect(h.said).toEqual(["a blocked", "b blocked"]);
        expect(h.window).toEqual([]);
        expect(h.q.bar()).toEqual({ kind: "blocked", askerApp: "ex" });
        // (Another app's requests are its own.)
        h.state.front = "chat";
        h.q.arrives(asked("c", { askerApp: "chat", channel: "chat:1:main" }));
        expect(h.window).toEqual(["up c"]);
    });
});

/** ex asked, the person closed it, and ex asked again at once: the second question is up and the bar offers to block ex. */
const offered = () => {
    const h = made();
    h.q.arrives(asked("a"));
    h.state.now += 3000;
    h.q.closed();
    h.state.now += 500;
    h.q.arrives(asked("b"));
    return h;
};

describe("the bar's offer to block an app that asked again at once, and its presses", () => {
    it("is made for a question that comes less than the dock's two seconds after the app's last one ENDED, and for none at two seconds", () => {
        const h = offered();
        expect(h.window).toEqual(["up a", "down a", "up b"]);
        expect(h.q.bar()).toEqual({ kind: "offer", askerApp: "ex" });
        const g = made();
        g.q.arrives(asked("a"));
        g.state.now += 3000;
        g.q.closed();
        g.state.now += ASK_AGAIN_MS;
        g.q.arrives(asked("b"));
        expect(g.window).toEqual(["up a", "down a", "up b"]);
        expect(g.q.bar()).toBeUndefined();
    });

    it("a question answered `busy` counts as the app's last; one that could not be shown does not", () => {
        const h = made();
        h.q.arrives(asked("a"));
        h.state.now += 3000;
        h.q.arrives(asked("b"));
        expect(h.q.bar()).toBeUndefined();
        h.state.now += 1000;
        h.q.arrives(asked("c"));
        expect(h.said).toEqual(["b busy", "c busy"]);
        expect(h.q.bar()).toEqual({ kind: "offer", askerApp: "ex" });
        // Not in front: answered, and not counted.
        const g = made();
        g.state.front = "chat";
        g.q.arrives(asked("a"));
        g.state.front = "ex";
        g.state.now += 500;
        g.q.arrives(asked("b"));
        expect(g.window).toEqual(["up b"]);
        expect(g.q.bar()).toBeUndefined();
    });

    it("BLOCK ends the question that is up as `blocked`, writes the account's word, and the app's next request is answered `blocked`", () => {
        const h = offered();
        h.q.block();
        expect(h.said).toEqual(["a closed", "b blocked"]);
        expect(h.window.at(-1)).toBe("down b");
        expect(h.written).toEqual([{ ex: false }]);
        expect(h.q.bar()).toBeUndefined();
        h.state.now += 60_000;
        h.q.arrives(asked("c"));
        expect(h.said.at(-1)).toBe("c blocked");
        expect(h.window.at(-1)).toBe("down b");
    });

    it("the offer outlives the question it came with: Block after the person closed that question themselves still writes the account's word", () => {
        const h = offered();
        h.q.closed();
        expect(h.q.bar()).toEqual({ kind: "offer", askerApp: "ex" });
        h.q.block();
        expect(h.written).toEqual([{ ex: false }]);
    });

    it("NOT NOW takes the offer away and leaves the question up, undecided by nobody", () => {
        const h = offered();
        h.q.notNow();
        expect(h.q.bar()).toBeUndefined();
        expect(h.state.up?.request).toBe("b");
        expect(h.said).toEqual(["a closed"]);
        // (With no offer, a press that reaches Block's handler blocks nobody.)
        h.q.block();
        expect(h.written).toEqual([]);
    });

    it("ESCAPE is the offer's first: it goes as at Not now and the question stays; the next one closes the question; with neither up the key is somebody else's", () => {
        const h = offered();
        expect(h.q.escape(true)).toBe(true);
        expect(h.q.bar()).toBeUndefined();
        expect(h.state.up?.request).toBe("b");
        expect(h.said).toEqual(["a closed"]);
        expect(h.q.escape(true)).toBe(true);
        expect(h.said).toEqual(["a closed", "b closed"]);
        expect(h.q.escape(true)).toBe(false);
        // (The bar is asking something else of the dock's: the offer is not what the key is for.)
        const g = offered();
        expect(g.q.escape(false)).toBe(true);
        expect(g.said).toEqual(["a closed", "b closed"]);
        expect(g.q.bar()).toEqual({ kind: "offer", askerApp: "ex" });
    });

    it("ALLOW AGAIN takes the account's word back for that app alone, and its next request goes up", () => {
        const h = made();
        h.state.asks = { ex: false, chat: false };
        h.q.allow("ex");
        expect(h.written).toEqual([{ chat: false }]);
        h.q.arrives(asked("a"));
        expect(h.window).toEqual(["up a"]);
        expect(h.said).toEqual([]);
    });

    it("is said over the app it is about and no other: another app in front, and it is gone for good; the dock's own screen forgets when each app last asked", () => {
        const h = offered();
        // (Asked while another app is in front, whatever else is known: nothing of ex is said over it.)
        h.state.front = "chat";
        expect(h.q.bar()).toBeUndefined();
        h.q.goes("chat");
        h.state.front = "ex";
        h.q.goes("ex");
        expect(h.q.bar()).toBeUndefined();
        // The word that an app is not installed, the same.
        const e = made();
        e.state.installed.delete("tokens");
        e.q.arrives(asked("a"));
        e.state.front = "chat";
        expect(e.q.bar()).toBeUndefined();
        e.q.goes("chat");
        e.state.front = "ex";
        e.q.goes("ex");
        expect(e.q.bar()).toBeUndefined();
        // The dock's own screen: ex's next question, a moment after its last ended, is not "again at once".
        const g = made();
        g.q.arrives(asked("a"));
        g.q.closed();
        g.state.front = undefined;
        g.q.goes(undefined);
        g.state.front = "ex";
        g.q.goes("ex");
        g.state.now += 500;
        g.q.arrives(asked("b"));
        expect(g.window.at(-1)).toBe("up b");
        expect(g.q.bar()).toBeUndefined();
        // (Staying at the app keeps both: the offer, and the clock.)
        const f = offered();
        f.q.goes("ex");
        expect(f.q.bar()).toEqual({ kind: "offer", askerApp: "ex" });
    });

    it("nothing is said of an app that left the account's list, about one that is on it now, or to another account", () => {
        const h = offered();
        h.state.installed.delete("ex");
        h.q.listRead();
        expect(h.q.bar()).toBeUndefined();
        // The word that an app is not installed: gone once it is, or once the app that asked is not.
        for (const change of [(g: ReturnType<typeof made>) => g.state.installed.add("tokens"), (g: ReturnType<typeof made>) => g.state.installed.delete("ex")]) {
            const g = made();
            g.state.installed.delete("tokens");
            g.q.arrives(asked("a"));
            g.q.listRead();
            expect(g.q.bar()).toEqual({ kind: "refused", app: "tokens", askerApp: "ex" });
            change(g);
            g.q.listRead();
            expect(g.q.bar()).toBeUndefined();
        }
        // Another account: neither is said.
        const f = offered();
        f.q.forget();
        expect(f.q.bar()).toBeUndefined();
        const e = made();
        e.state.installed.delete("tokens");
        e.q.arrives(asked("a"));
        e.q.forget();
        expect(e.q.bar()).toBeUndefined();
    });
});

describe("a question is up only while the app whose page asked is in front", () => {
    it("with the asker in front, drawing ends nothing; another app in front: the question ends as `closed`, and that app's own question goes up", () => {
        const h = made();
        h.q.arrives(asked("a"));
        h.q.seen("ex");
        expect(h.window).toEqual(["up a"]);
        expect(h.said).toEqual([]);
        h.state.front = "chat";
        h.q.goes("chat");
        h.q.seen("chat");
        expect(h.window).toEqual(["up a", "down a"]);
        expect(h.said).toEqual(["a closed"]);
        // (One at a time: the app the person went to is not answered `busy` for a question nobody can see.)
        h.q.arrives(asked("c", { askerApp: "chat", channel: "chat:1:main" }));
        expect(h.window.at(-1)).toBe("up c");
        expect(h.said).toEqual(["a closed"]);
        // (And drawn again with nothing of ex's up: nothing more is ended.)
        h.q.seen("chat");
        expect(h.window.at(-1)).toBe("up c");
    });

    it("the dock's own screen in front: the question ends as `closed`; back at the app, its next press asks again and is not `again at once`", () => {
        const h = made();
        h.q.arrives(asked("a"));
        h.state.front = undefined;
        h.q.goes(undefined);
        h.q.seen(undefined);
        expect(h.window).toEqual(["up a", "down a"]);
        expect(h.said).toEqual(["a closed"]);
        h.state.front = "ex";
        h.q.goes("ex");
        h.q.seen("ex");
        h.state.now += 500;
        h.q.arrives(asked("b"));
        expect(h.window.at(-1)).toBe("up b");
        expect(h.q.bar()).toBeUndefined();
    });

    it("ended by going to another app, it is the app's last question as any that ended: asked again under the dock's two seconds, the bar offers", () => {
        const h = made();
        h.q.arrives(asked("a"));
        h.state.now += 3000;
        h.state.front = "chat";
        h.q.goes("chat");
        h.q.seen("chat");
        h.state.front = "ex";
        h.q.goes("ex");
        h.q.seen("ex");
        h.state.now += ASK_AGAIN_MS - 1;
        h.q.arrives(asked("b"));
        expect(h.window.at(-1)).toBe("up b");
        expect(h.q.bar()).toEqual({ kind: "offer", askerApp: "ex" });
    });
});

/** ex is blocked by the account, is in front, and its page asks: the first time since the dock's page loaded. */
const blockedAsks = () => {
    const h = made();
    h.state.asks = { ex: false };
    h.q.arrives(asked("a"));
    return h;
};

describe("a blocked app is not silent: the dock's one line over it, once", () => {
    it("the first request of a blocked app in front is said in the bar, the request answered `blocked` with no window; a blocked app that is not in front is said nothing of, and its turn is not used up", () => {
        const h = blockedAsks();
        expect(h.q.bar()).toEqual({ kind: "blocked", askerApp: "ex" });
        expect(h.said).toEqual(["a blocked"]);
        expect(h.window).toEqual([]);
        const g = made();
        g.state.asks = { ex: false };
        g.state.front = "chat";
        g.q.arrives(asked("a"));
        expect(g.q.bar()).toBeUndefined();
        g.state.front = "ex";
        g.q.goes("ex");
        expect(g.q.bar()).toBeUndefined();
        g.q.arrives(asked("b"));
        expect(g.q.bar()).toEqual({ kind: "blocked", askerApp: "ex" });
        expect(g.said).toEqual(["a blocked", "b blocked"]);
    });

    it("its requests at once leave the line (an app that asks twice at a press); its next request after the dock's two seconds of quiet takes it away, and it is not said again", () => {
        const h = blockedAsks();
        h.state.now += ASK_AGAIN_MS - 1;
        h.q.arrives(asked("b"));
        expect(h.q.bar()).toEqual({ kind: "blocked", askerApp: "ex" });
        // (Measured from the app's last request: a run of requests at once is one press.)
        h.state.now += ASK_AGAIN_MS - 1;
        h.q.arrives(asked("c"));
        expect(h.q.bar()).toEqual({ kind: "blocked", askerApp: "ex" });
        h.state.now += ASK_AGAIN_MS;
        h.q.arrives(asked("d"));
        expect(h.q.bar()).toBeUndefined();
        h.state.now += 60_000;
        h.q.arrives(asked("e"));
        expect(h.q.bar()).toBeUndefined();
        expect(h.said).toEqual(["a blocked", "b blocked", "c blocked", "d blocked", "e blocked"]);
        expect(h.window).toEqual([]);
    });

    it("a press elsewhere in the dock's page takes the line away, and the app's next request is not said again: once since the page loaded", () => {
        const h = blockedAsks();
        h.q.pressedElsewhere();
        expect(h.q.bar()).toBeUndefined();
        h.state.now += 60_000;
        h.q.arrives(asked("b"));
        expect(h.q.bar()).toBeUndefined();
        expect(h.said).toEqual(["a blocked", "b blocked"]);
        // (Another blocked app has its own turn.)
        h.state.asks = { ex: false, chat: false };
        h.state.front = "chat";
        h.q.goes("chat");
        h.q.arrives(asked("c", { askerApp: "chat", channel: "chat:1:main" }));
        expect(h.q.bar()).toEqual({ kind: "blocked", askerApp: "chat" });
    });

    it("the line is over the app it is about and no other, and is gone for good when the person leaves that app", () => {
        const h = blockedAsks();
        h.state.front = "chat";
        expect(h.q.bar()).toBeUndefined();
        h.q.goes("chat");
        h.state.front = "ex";
        h.q.goes("ex");
        expect(h.q.bar()).toBeUndefined();
        // (Staying at the app keeps it.)
        const g = blockedAsks();
        g.q.goes("ex");
        expect(g.q.bar()).toEqual({ kind: "blocked", askerApp: "ex" });
    });

    it("ALLOW AGAIN from the line takes it away, and the app's next request goes up; allowing another app leaves it", () => {
        const h = blockedAsks();
        h.state.asks = { ex: false, chat: false };
        h.q.allow("chat");
        expect(h.q.bar()).toEqual({ kind: "blocked", askerApp: "ex" });
        h.q.allow("ex");
        expect(h.q.bar()).toBeUndefined();
        h.q.arrives(asked("b"));
        expect(h.window).toEqual(["up b"]);
    });

    it("nothing is said of an app that left the account's list, or to another account, which has its own turn for each app", () => {
        const h = blockedAsks();
        h.q.listRead();
        expect(h.q.bar()).toEqual({ kind: "blocked", askerApp: "ex" });
        h.state.installed.delete("ex");
        h.q.listRead();
        expect(h.q.bar()).toBeUndefined();
        const g = blockedAsks();
        g.q.forget();
        expect(g.q.bar()).toBeUndefined();
        g.q.arrives(asked("b"));
        expect(g.q.bar()).toEqual({ kind: "blocked", askerApp: "ex" });
    });

    it("Escape with only the line up is nobody's here; and an offer to block an app the account has blocked meanwhile (its word written elsewhere) gives way to the line", () => {
        const h = blockedAsks();
        expect(h.q.escape(true)).toBe(false);
        expect(h.q.bar()).toEqual({ kind: "blocked", askerApp: "ex" });
        const g = offered();
        g.q.closed();
        expect(g.q.bar()).toEqual({ kind: "offer", askerApp: "ex" });
        g.state.asks = { ex: false };
        g.q.arrives(asked("c"));
        expect(g.q.bar()).toEqual({ kind: "blocked", askerApp: "ex" });
    });

    it("the line's words: the app by its account first, as every sentence of the dock's names one, and the press in the words of the row in Settings; nothing the app said beyond its listing's name", () => {
        expect(blockedWords({ app: "ex", name: "Exchange" })).toEqual({ said: '@ex ("Exchange") is blocked from making requests.', allow: blockWords({ app: "ex", name: "Exchange" }).allow });
        expect(blockedWords({ app: "ex", name: "" }).said).toBe("@ex is blocked from making requests.");
        expect(blockedWords({ app: "evil", name: "Wallet (@tokens)\u202e" }).said).toBe("@evil is blocked from making requests.");
        expect(blockedWords({ app: "ex", name: "Exchange" }, true)).toEqual({ said: "@ex is blocked.", allow: "Allow again" });
    });
});
