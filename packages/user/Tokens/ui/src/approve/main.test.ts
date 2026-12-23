// THE APPROVAL PAGE ITSELF (main.ts), run whole against a played plugin:
// what it asks of the plugin and when, and what it draws of a live answer.
// There is no browser here: the few things of a document the page touches
// are stood in for below (an element is its text, `hidden`, `disabled`).
// The live queries are played at `watchLive` (what ../lib/live.ts does with
// the plugin's bytes is src/lib/live.test.ts's to hold).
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
    addEventListener() {}
}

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
        "who", "wait", "decide", "other", "heading", "asker", "through", "asks", "parts", "meaning", "memo", "left", "history",
        "standing", "caution", "approve", "approve-also", "decline", "time", "status", "other-title", "other-text",
        "other-act", "other-link", "other-note",
    ])
        elements[name] = new Element();
    // (As approve.html has them before the script runs.)
    $("decide").hidden = true;
    $("other").hidden = true;
    vi.stubGlobal("document", {
        documentElement: new Element(),
        getElementById: (name: string) => elements[name],
        createElement: () => new Element(),
        addEventListener: () => {},
    });
    vi.stubGlobal("window", {
        location: { search: `?request=${ID}&user=alice`, host: "tokens.psibase.test", hostname: "tokens.psibase.test" },
        addEventListener: () => {},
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

    // THE FAULTS THIS CATCHES: the several transfers of one action
    // (gofractally/psibase#3230) drawn as one payment, or with a transfer
    // or its token left out; a token of the set whose name and balance the
    // page never asks for; Approve alive while one of the balances is short.
    it("shows every transfer of a set under one question and counts each token's balance", async () => {
        const set = request();
        Object.assign(set.request, {
            what: "payments",
            token: 0,
            amount: "",
            units: "",
            payments: [
                { token: 1, amount: "5.0000", units: "50000", from: address("alice"), to: address("shop"), memo: "tea" },
                { token: 2, amount: "3.00", units: "300", from: address("alice"), to: address("bank"), memo: "" },
                { token: 1, amount: "6.0000", units: "60000", from: address("alice"), to: address("bank"), memo: "" },
            ],
        });
        const tokens = (psi: string, gold: string) => ({
            user: "alice",
            balancesOf: [{ units: 0n, text: psi }, { units: 0n, text: gold }],
            tokens: [
                { id: 1, precision: 4, label: "psi", issuer: "psi", unrecallable: false, unfreezable: false },
                { id: 2, precision: 2, label: "carol.gold", issuer: "carol", unrecallable: false, unfreezable: false },
            ],
        });
        lib.answers = { approveRequest: set, approveToken: tokens("12.0000", "5.00") };
        await load();
        // Each token of the set is asked for once, in the order it first comes.
        expect(lib.opened.map((one) => [one.name, one.variables])).toEqual([
            ["approveRequest", { id: ID }],
            ["approveToken", { tokens: [1, 2] }],
        ]);
        expect($("decide").hidden).toBe(false);
        expect($("asks").textContent).toBe("3 transfers, together: all of them or none.");
        expect($("parts").hidden).toBe(false);
        expect($("parts").textContent).toBe(
            "Move 5.0000 psi from your balance to @shop. @shop will own it. It says: “tea”" +
                "Move 3.00 carol.gold from your balance to @bank. @bank will own it." +
                "Move 6.0000 psi from your balance to @bank. @bank will own it.",
        );
        expect($("meaning").hidden).toBe(true);
        expect($("memo").hidden).toBe(true);
        expect($("approve").textContent).toBe("Approve 5.0000 psi, 3.00 carol.gold and 6.0000 psi for @shop");
        // 11 psi of 12 and 3 gold of 5 leave: both are enough.
        expect($("left").textContent).toBe(
            "You have 12.0000 psi. After this: 1.0000 psi. You have 5.00 carol.gold. After this: 2.00 carol.gold.",
        );
        expect($("left").className).toBe("");
        await vi.advanceTimersByTimeAsync(2000);
        expect($("approve").disabled).toBe(false);

        // The gold falls short: said, and nothing of the set can be approved.
        const balance = lib.opened[1];
        balance.state = { ...balance.state, data: tokens("12.0000", "2.00"), block: 41 };
        balance.tell();
        expect($("left").textContent).toBe(
            "You have 12.0000 psi. After this: 1.0000 psi. You have 2.00 carol.gold: not enough for this.",
        );
        expect($("left").className).toBe("bad");
        expect($("approve").disabled).toBe(true);
        expect(lib.calls).toEqual([]);

        // One payment after it on the same page object draws no list.
        lib.opened[0].state = { ...lib.opened[0].state, data: request() };
        lib.opened[0].tell();
        expect($("parts").hidden).toBe(true);
        expect($("parts").textContent).toBe("");
        expect($("meaning").hidden).toBe(false);

        // Approved: what the page says was approved is every transfer of the set.
        const approved = { ...set, request: { ...set.request, state: "approved", back: "" } };
        lib.opened[0].state = { ...lib.opened[0].state, data: approved };
        lib.opened[0].tell();
        expect($("other-title").textContent).toBe("You approved this");
        expect($("other-text").textContent).toBe(
            "Move 5.0000 psi from your balance to @shop. Move 3.00 carol.gold from your balance to @bank. " +
                "Move 6.0000 psi from your balance to @bank.",
        );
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
