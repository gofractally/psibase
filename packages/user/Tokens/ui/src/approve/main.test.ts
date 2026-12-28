// THE APPROVAL PAGE ITSELF (main.ts), run whole against a played plugin:
// what it asks of the plugin and when, and what it draws of a live answer.
// There is no browser here: the few things of a document the page touches
// are stood in for below (an element is its text, `hidden`, `disabled`).
// The live queries are played at `watchLive` (what ../lib/live.ts does with
// the plugin's bytes is src/lib/live.test.ts's to hold).
// THE FRAME THE PAGE IS SHOWN IN IS PLAYED TOO (`frame`): how tall it is,
// how far the page stands scrolled in it, and so where the question's
// buttons stand; a press is made at a height in it (`pressAt`) and goes to
// the button that stands there then, as a person's does.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { Live } from "../lib/live";

type Opened = { name: string; variables: unknown; user: string | null; tell: () => void; state: Live<unknown>; retried: number; stopped: boolean };
const WAITING: Live<unknown> = { data: undefined, error: undefined, block: 0, followed: false };
const lib = vi.hoisted(() => ({
    /** Every live query the page opened, in order. */
    opened: [] as { name: string; variables: unknown; user: string | null; tell: () => void; state: { data: unknown; error: string | undefined; block: number; followed: boolean }; retried: number; stopped: boolean }[],
    /** What each query holds when it is opened, by its name. */
    answers: {} as Record<string, unknown>,
    /** Every call the page made of the plugin, by any way: [method, ...]. */
    calls: [] as string[],
    /** Every other question the page asked (who the host is entered as, the session). */
    asked: [] as string[],
}));

vi.mock("@psibase/common-lib", () => {
    const state = { status: "ready", user: "alice" };
    const call = (method: string) => {
        lib.calls.push(method);
        return Promise.reject(new Error("no call is expected"));
    };
    return {
        clientPlugin: () => ({
            state: () => state,
            onState: (handler: (s: typeof state) => void) => (handler(state), () => {}),
            onSession: () => () => {},
            session: () => (lib.asked.push("session"), Promise.resolve({ accounts: ["alice"] })),
            call,
            callAs: (_user: string | null, method: string) => call(method),
            on: (event: string) => (lib.asked.push(`on ${event}`), () => {}),
        }),
        account: {
            refresh: () => (lib.asked.push("whoami"), Promise.resolve("alice")),
            switchTo: () => Promise.resolve(),
            callAs: (_user: string | null, _app: string, method: string) => call(method),
        },
        dock: {
            visible: () => true,
            onVisibility: () => () => {},
            // (The library's own: `work` every `ms` while the page is shown.)
            every: (ms: number, work: () => unknown) => {
                const timer = setInterval(work, ms);
                return () => clearInterval(timer);
            },
        },
    };
});
// (Under the dock: the account is the dock's word, and the page does not navigate.)
vi.mock("../lib/host", () => ({ framed: () => true, leaveTo: () => {} }));
vi.mock("../lib/live", async (original) => ({
    ...(await original<typeof import("../lib/live")>()),
    watchLive: (name: string, _query: unknown, variables: unknown, user: string | null, tell: () => void) => {
        const one: Opened = {
            name,
            variables,
            user,
            tell,
            state: { data: lib.answers[name], error: undefined, block: 40, followed: true },
            retried: 0,
            stopped: false,
        };
        if (lib.answers[name] === undefined) one.state = WAITING;
        lib.opened.push(one);
        return { read: () => one.state, retry: () => void one.retried++, stop: () => void (one.stopped = true) };
    },
}));

/** What the page touches of an element. */
class Element {
    hidden = false;
    disabled = false;
    className = "";
    href = "";
    dataset: Record<string, string> = {};
    onclick: (() => void) | null = null;
    /** Where it is drawn in the frame; nowhere (all zeros) unless the play says. */
    at: () => { left: number; top: number; width: number; height: number } = () => NOWHERE;
    private heard: Record<string, (() => void)[]> = {};
    private text = "";
    private children: (string | Element)[] = [];
    get textContent(): string {
        return this.children.length
            ? this.children.map((child) => (typeof child === "string" ? child : child.textContent)).join("")
            : this.text;
    }
    set textContent(text: string) {
        this.text = text;
        this.children = [];
    }
    replaceChildren(...children: (string | Element)[]) {
        this.children = children;
        this.text = "";
    }
    addEventListener(type: string, run: () => void) {
        (this.heard[type] ??= []).push(run);
    }
    getBoundingClientRect() {
        return this.at();
    }
    /** A press on it: a button that is held is given nothing, as in a browser. */
    press() {
        if (!this.disabled) for (const run of this.heard.click ?? []) run();
    }
}
const NOWHERE = { left: 0, top: 0, width: 0, height: 0 };

/**
 * The frame, as it was seen (gofractally/psibase#2945): 508 tall under a
 * page of 560, the page scrolled by 52, so Approve stood at 292 and
 * Decline at 350 in it; made 53 taller, the page came back to its top and
 * both stood 52 lower, Approve where Decline had been.
 */
const frame = { height: 508, scrolled: 52, heard: { resize: [] as (() => void)[], scroll: [] as (() => void)[] } };
/** Where the buttons are in the PAGE (their tops; each is 48 tall). */
const IN_PAGE = { approve: 344, decline: 402 };
const TALL = 48;
/** The middle of Decline as the frame first shows it. */
const DECLINE_FIRST = IN_PAGE.decline - 52 + TALL / 2;
/** Which button stands at `y` in the frame now. */
const standsAt = (y: number): "approve" | "decline" | undefined =>
    (["approve", "decline"] as const).find((name) => {
        const { top, height } = $(name).getBoundingClientRect();
        return height > 0 && y >= top && y < top + height;
    });
/** A press at `y` in the frame: it goes to whatever stands there NOW. Says which button that was. */
const pressAt = (y: number) => {
    const name = standsAt(y);
    if (name) $(name).press();
    return name;
};
/** Home makes the sheet as tall as the page said: the page comes back to its top. */
const madeTaller = (told: boolean) => {
    frame.height = 561;
    frame.scrolled = 0;
    if (told) for (const run of frame.heard.resize) run();
};

let elements: Record<string, Element> = {};
const $ = (name: string) => elements[name];
const ID = "0123456789abcdef0123456789abcdef";
/** 2026-12-18T12:00:00Z, in seconds. */
const NOW = Date.UTC(2026, 11, 18, 12) / 1000;

const address = (account: string) => ({ trustee: account, beneficiary: account, kind: 0, tag: 0n, name: "" });
/** shop asks alice for 5 psi out of her balance; five minutes are left to decide. */
const request = () => ({
    user: "alice",
    request: {
        id: ID,
        asker: "shop",
        sender: "shop",
        user: "alice",
        what: "payment",
        token: 1,
        amount: "5.0000",
        units: "50000",
        from: address("alice"),
        to: address("shop"),
        memo: "",
        standing: null,
        made: BigInt(NOW - 60),
        expires: BigInt(NOW + 300),
        state: "pending",
        firstTime: true,
        firstApproved: null,
        back: null,
    },
});
const token = (text: string, units: bigint) => ({
    user: "alice",
    balancesOf: [{ units, text }],
    tokens: [{ id: 1, precision: 4, label: "psi", issuer: "psi", unrecallable: false, unfreezable: false }],
});

/** Loads the page at the request's address and lets it start. */
const load = async () => {
    await import("./main");
    await vi.advanceTimersByTimeAsync(0);
};

beforeEach(() => {
    // (The page's own clock too: Approve's moment is counted on `performance.now`.)
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "setInterval", "clearInterval", "Date", "performance"] });
    vi.setSystemTime(NOW * 1000);
    vi.resetModules();
    lib.opened.length = 0;
    lib.calls.length = 0;
    lib.asked.length = 0;
    lib.answers = { approveRequest: request(), approveToken: token("12.0000", 120000n) };
    elements = {};
    for (const name of [
        "who", "wait", "decide", "other", "heading", "asker", "through", "asks", "meaning", "memo", "left", "history",
        "standing", "caution", "approve", "approve-also", "decline", "time", "status", "other-title", "other-text",
        "other-act", "other-link", "other-note",
    ])
        elements[name] = new Element();
    // (As approve.html has them before the script runs.)
    $("decide").hidden = true;
    $("other").hidden = true;
    // (The question's buttons are drawn only while the question is; "approve-also" is not offered here.)
    frame.height = 508;
    frame.scrolled = 52;
    frame.heard = { resize: [], scroll: [] };
    for (const name of ["approve", "decline"] as const)
        $(name).at = () => ($("decide").hidden ? NOWHERE : { left: 20, top: IN_PAGE[name] - frame.scrolled, width: 410, height: TALL });
    vi.stubGlobal("document", {
        documentElement: new Element(),
        getElementById: (name: string) => elements[name],
        createElement: () => new Element(),
        addEventListener: () => {},
    });
    vi.stubGlobal("window", {
        location: { search: `?request=${ID}&user=alice`, host: "tokens.psibase.test", hostname: "tokens.psibase.test" },
        innerWidth: 520,
        get innerHeight() {
            return frame.height;
        },
        scrollX: 0,
        get scrollY() {
            return frame.scrolled;
        },
        addEventListener: (type: string, run: () => void) => void (type === "resize" || type === "scroll" ? frame.heard[type].push(run) : undefined),
        removeEventListener: () => {},
        setTimeout: (work: () => void, ms: number) => setTimeout(work, ms),
        clearTimeout: (timer: ReturnType<typeof setTimeout>) => clearTimeout(timer),
    });
});

afterEach(() => {
    vi.clearAllTimers();
    vi.useRealTimers();
    vi.unstubAllGlobals();
});

describe("the approval page reads through live queries", () => {
    // THE FAULT THIS CATCHES: a read on a clock. Planted: `quietly()` (the
    // page's reading again, as the old 15 s timer did when the request's
    // time ran out) put back into the `dock.every` work in main.ts; seen
    // red (the page asked who it is for again, "whoami", with no change of
    // anything), restored.
    it("shows a request and, ten minutes on, has asked the plugin nothing more and says it expired", async () => {
        await load();
        expect($("decide").hidden).toBe(false);
        expect($("asks").textContent).toBe("Move 5.0000 psi from your balance to @shop.");
        expect($("left").textContent).toBe("You have 12.0000 psi. After this: 7.0000 psi.");
        expect($("time").textContent).toBe("This request can be decided for 5 more minutes.");
        // The request for the account the page is for, then its token: two
        // queries, each opened once.
        expect(lib.opened.map((one) => [one.name, one.variables, one.user])).toEqual([
            ["approveRequest", { id: ID }, "alice"],
            ["approveToken", { tokens: [1] }, "alice"],
        ]);
        const asked = [...lib.asked];

        // Two minutes on: the minutes left are counted from the answer's instant.
        await vi.advanceTimersByTimeAsync(2 * 60 * 1000);
        expect($("time").textContent).toBe("This request can be decided for 3 more minutes.");

        // Ten minutes on: its time ran out five minutes ago. The page says
        // so from that instant alone.
        await vi.advanceTimersByTimeAsync(8 * 60 * 1000);
        expect($("decide").hidden).toBe(true);
        expect($("other").hidden).toBe(false);
        expect($("other-title").textContent).toBe("This request has expired");

        // No call of the plugin at all (`request`, `token`, `balances` or
        // any other), no further live query, none opened anew, and nothing
        // else asked of anybody.
        expect(lib.calls).toEqual([]);
        expect(lib.opened.length).toBe(2);
        expect(lib.opened.map((one) => one.retried)).toEqual([0, 0]);
        expect(lib.asked).toEqual(asked);
        expect(lib.asked).not.toContain("on decisions_changed");
        expect(lib.asked).not.toContain("on balance_changed");

        // The plugin drops the request later: the live answer says so, and
        // the page keeps saying what became of the request it showed.
        lib.opened[0].state = { ...lib.opened[0].state, data: { user: "alice", request: null }, error: "no-request: there is no such request to decide here" };
        lib.opened[0].tell();
        expect($("other-title").textContent).toBe("This request has expired");
        expect(lib.calls).toEqual([]);
    });

    // THE FAULT THIS CATCHES: a live answer that is not drawn. Planted:
    // the token query's `tell` given as `() => {}` in place of `shown`
    // (main.ts, `tokenOf`); seen red (the page kept "You have 12.0000 psi"),
    // restored.
    it("draws a balance that changed from the new live answer, with nothing asked", async () => {
        await load();
        expect($("left").textContent).toBe("You have 12.0000 psi. After this: 7.0000 psi.");
        const asked = [...lib.asked];

        const balance = lib.opened[1];
        expect(balance.name).toBe("approveToken");
        balance.state = { ...balance.state, data: token("20.0000", 200000n), block: 41 };
        balance.tell();
        expect($("left").textContent).toBe("You have 20.0000 psi. After this: 15.0000 psi.");
        expect($("approve").disabled).toBe(true); // (its moment after coming on screen is not over)

        // Less than is asked: said, and Approve is not offered.
        balance.state = { ...balance.state, data: token("3.0000", 30000n), block: 42 };
        balance.tell();
        expect($("left").textContent).toBe("You have 3.0000 psi: not enough for this.");
        await vi.advanceTimersByTimeAsync(2000);
        expect($("approve").disabled).toBe(true);
        balance.state = { ...balance.state, data: token("20.0000", 200000n), block: 43 };
        balance.tell();
        expect($("approve").disabled).toBe(false);

        expect(lib.calls).toEqual([]);
        expect(lib.opened.length).toBe(2);
        expect(lib.asked).toEqual(asked);
    });

    // THE FAULT THIS CATCHES: a page that goes dead when the request cannot
    // be read (the plugin could not be started, the query ended): nothing
    // to read and nothing to press. Planted: "Try again" running nothing
    // (`run: () => {}` in main.ts, `shown`); seen red, restored.
    it("says why a request could not be read and asks anew at Try again", async () => {
        lib.answers = {};
        await load();
        const one = lib.opened[0];
        one.state = { ...WAITING, error: "The wallet stopped answering." };
        one.tell();
        expect($("other-title").textContent).toBe("The request could not be read");
        expect($("other-text").textContent).toBe("The wallet stopped answering.");
        expect($("other-act").textContent).toBe("Try again");
        $("other-act").onclick?.();
        expect(one.retried).toBe(1);
        expect(lib.calls).toEqual([]);

        // An id the plugin keeps nothing under is another thing: said as such.
        one.state = { ...one.state, data: { user: "alice", request: null }, error: "no-request: there is no such request to decide here" };
        one.tell();
        expect($("other-title").textContent).toBe("This request is not known here");
    });
});

describe("the question's buttons take a press only when they have stood still (gofractally/psibase#2945)", () => {
    const held = () => [$("approve").disabled, $("decline").disabled];

    // THE FAULT THIS CATCHES: a button that is live the instant it is
    // drawn. Planted: `!still` taken out of Decline's rule in `setLive`
    // (main.ts) and the look at the press taken out of `decide`; seen red
    // (Decline was live at once and its press was taken), restored.
    it("neither button is live until the question has stood for the moment; then each is taken", async () => {
        await load();
        expect($("decide").hidden).toBe(false);
        expect(held()).toEqual([true, true]);
        expect(pressAt(DECLINE_FIRST)).toBe("decline");
        await vi.advanceTimersByTimeAsync(999);
        expect(held()).toEqual([true, true]);
        expect(pressAt(DECLINE_FIRST)).toBe("decline");
        expect(lib.calls).toEqual([]);

        await vi.advanceTimersByTimeAsync(1);
        expect(held()).toEqual([false, false]);
        expect(pressAt(DECLINE_FIRST)).toBe("decline");
        expect(lib.calls).toEqual(["decide"]);
        expect($("status").textContent).toBe("Declining");
    });

    // THE FAULT THIS CATCHES: the one that was seen. A sheet made taller
    // after the first paint puts Approve where Decline was, and a press on
    // its way to Decline approves. Planted, one at a time: the window's
    // `resize` not listened for (standing.ts); `!still` taken out of
    // Approve's rule in `setLive` together with the look at the press in
    // `decide` (main.ts); each seen red (Approve was live where Decline
    // had been the instant the sheet was made taller), restored.
    it("a sheet made taller after the first paint: a press at Decline's old place does nothing", async () => {
        await load();
        await vi.advanceTimersByTimeAsync(1000);
        expect(held()).toEqual([false, false]);
        expect(standsAt(DECLINE_FIRST)).toBe("decline");

        madeTaller(true);
        // What stands where Decline was is Approve, and it takes no press; nor does Decline, 52 lower.
        expect(standsAt(DECLINE_FIRST)).toBe("approve");
        expect(held()).toEqual([true, true]);
        expect(pressAt(DECLINE_FIRST)).toBe("approve");
        expect(pressAt(DECLINE_FIRST + 52)).toBe("decline");
        await vi.advanceTimersByTimeAsync(999);
        expect(held()).toEqual([true, true]);
        expect(pressAt(DECLINE_FIRST)).toBe("approve");
        expect(lib.calls).toEqual([]);
        expect($("status").textContent).toBe("");

        // It has stood for the moment: live again, and Decline is taken where it now stands.
        await vi.advanceTimersByTimeAsync(1);
        expect(held()).toEqual([false, false]);
        expect(pressAt(DECLINE_FIRST + 52)).toBe("decline");
        expect(lib.calls).toEqual(["decide"]);
        expect($("status").textContent).toBe("Declining");
    });

    // THE FAULT THIS CATCHES: a move in the same instant as the press,
    // before any event of it was told: the button still looks live, and
    // only a look at the press itself sees that it has moved. Planted:
    // `if (!stood.still()) return setLive();` taken out of `decide`
    // (main.ts); seen red ("decide" was called: the press meant for
    // Decline approved), restored.
    it("a move in the same instant as the press, told by no event yet: the press is not taken", async () => {
        await load();
        await vi.advanceTimersByTimeAsync(1000);
        madeTaller(false);
        expect(held()).toEqual([false, false]);
        expect(pressAt(DECLINE_FIRST)).toBe("approve");
        expect(lib.calls).toEqual([]);
        expect($("status").textContent).toBe("");
        // And it is drawn held from that press on, for the moment.
        expect(held()).toEqual([true, true]);
        await vi.advanceTimersByTimeAsync(1000);
        expect(held()).toEqual([false, false]);
    });

    // THE FAULT THIS CATCHES: a question drawn before what stands above its
    // buttons is known, so that they go down when it comes. Planted: the
    // line in `shown` that waits for the token's answer (`!token.counted`)
    // made never to wait; seen red (the question was on screen with the
    // token unanswered), restored.
    it("the question is not on screen before everything above its buttons is known", async () => {
        lib.answers = { approveRequest: request() };
        await load();
        expect($("decide").hidden).toBe(true);
        expect($("wait").hidden).toBe(false);
        await vi.advanceTimersByTimeAsync(5000);
        expect($("decide").hidden).toBe(true);

        const balance = lib.opened[1];
        expect(balance.name).toBe("approveToken");
        balance.state = { data: token("12.0000", 120000n), error: undefined, block: 41, followed: true };
        balance.tell();
        expect($("decide").hidden).toBe(false);
        expect($("left").textContent).toBe("You have 12.0000 psi. After this: 7.0000 psi.");
        // It came on screen now: it stands for its moment first.
        expect(held()).toEqual([true, true]);
        await vi.advanceTimersByTimeAsync(1000);
        expect(held()).toEqual([false, false]);
    });
});
