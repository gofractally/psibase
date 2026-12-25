// @vitest-environment happy-dom
//
// THE APPROVAL PAGE ITSELF (approve.html, src/approve.ts), run whole against a played plugin: what a press becomes
// as a call of the plugin, and WHEN a press is taken at all. (What the page says and the amounts it takes are
// lib/approve.test.ts's to hold.)
//
// THE FRAME THE PAGE IS SHOWN IN IS PLAYED (`frame`): how tall it is, how far the page stands scrolled in it, and so
// where the question's two buttons stand (happy-dom lays nothing out; they are played one under the other, as a
// narrow sheet wraps them); a press is made at a height in it (`pressAt`) and goes to the button that stands there
// then, as a person's does. The clock is played too.
import fs from "node:fs";
import path from "node:path";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { STANDING_MS } from "@psibase/common-lib";

import type { GrantRequest } from "./lib/plugin";

type Call = { method: string; args: Record<string, unknown> };
const lib = vi.hoisted(() => ({
    /** Every call the page made of the plugin, in order. */
    calls: [] as { method: string; args: Record<string, unknown> }[],
    /** What `grant_request` answers. */
    request: null as unknown,
}));

// (The plugin is played; `standing` is the library's own.)
vi.mock("@psibase/common-lib", async (original) => {
    const real = await original<typeof import("@psibase/common-lib")>();
    const state = { status: "ready", user: "alice" };
    return {
        standing: real.standing,
        STANDING_MS: real.STANDING_MS,
        standingParts: real.standingParts,
        clientPlugin: () => ({
            state: () => state,
            onState: (handler: (s: typeof state) => void) => (handler(state), () => {}),
            onSession: () => () => {},
            on: () => () => {},
            call: (method: string, args: Record<string, unknown>) => {
                lib.calls.push({ method, args });
                return Promise.resolve(method === "grant_request" ? lib.request : null);
            },
        }),
        account: { switchTo: () => Promise.resolve(), signIn: () => Promise.resolve() },
    };
});

const body = /<body[^>]*>([\s\S]*?)<script/.exec(fs.readFileSync(path.resolve(__dirname, "../approve.html"), "utf8"))![1];
const at = <T extends HTMLElement = HTMLButtonElement>(id: string) => document.getElementById(id) as T;
const settle = async () => {
    for (let i = 0; i < 10; i++) await vi.advanceTimersByTimeAsync(0);
};
/** The moment the buttons have to stand before one takes a press. */
const stand = () => vi.advanceTimersByTimeAsync(STANDING_MS);
const request = (): GrantRequest => ({ id: "r1", app: "shop", origin: "shop", bytes: 65536, tier: 0, used: 0 });
/** The answers the page gave (not what it read). */
const answers = (): Call[] => lib.calls.filter((call) => call.method !== "grant_request");

/**
 * The frame, as it was seen of the Wallet's sheet (gofractally/psibase#2945): 508 tall under a page of 560, the page
 * scrolled by 52; made 53 taller, the page came back to its top and both buttons stood 52 lower, "Allow" where
 * "Don't allow" had been.
 */
const frame = { height: 508, scrolled: 52 };
/** Where the two buttons are in the PAGE (their tops; each is 48 tall, the second right under the first). */
const IN_PAGE = { allow: 350, decline: 402 };
const TALL = 48;
/** The middle of "Don't allow" as the frame first shows it. */
const DECLINE_FIRST = IN_PAGE.decline - 52 + TALL / 2;
const NOWHERE = { left: 0, top: 0, width: 0, height: 0 };
/** Which of the two stands at `y` in the frame now. */
const standsAt = (y: number): "allow" | "decline" | undefined =>
    (["allow", "decline"] as const).find((name) => {
        const { top, height } = at(name).getBoundingClientRect();
        return height > 0 && y >= top && y < top + height;
    });
/** A press at `y` in the frame: it goes to whatever stands there NOW (a button that is held is given nothing). Says which that was. */
const pressAt = (y: number) => {
    const name = standsAt(y);
    if (name && !at(name).disabled) at(name).click();
    return name;
};
/** Home makes the sheet as tall as the page said: the page comes back to its top. `told`: the window says so. */
const madeTaller = (told: boolean) => {
    frame.height = 561;
    frame.scrolled = 0;
    if (told) window.dispatchEvent(new Event("resize"));
};
/** [Allow is held, Don't allow is]. */
const held = () => [at("allow").disabled, at("decline").disabled];

/** The page, opened for the request `r1`, its question on screen. */
const open = async () => {
    document.body.innerHTML = body;
    for (const name of ["allow", "decline"] as const)
        at(name).getBoundingClientRect = () => (at("decide").hidden ? NOWHERE : { left: 16, top: IN_PAGE[name] - frame.scrolled, width: 408, height: TALL }) as DOMRect;
    window.history.replaceState(null, "", "/approve.html?request=r1&user=alice");
    vi.resetModules();
    await import("./approve");
    await settle();
    expect(at<HTMLElement>("decide").hidden).toBe(false);
    expect(at<HTMLElement>("asks").textContent).toBe("@shop wants to keep files in your files.");
};

beforeEach(() => {
    // (The page's own clock too: the moment is counted on `performance.now`.)
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "performance"] });
    lib.calls.length = 0;
    lib.request = request();
    frame.height = 508;
    frame.scrolled = 52;
    Object.defineProperty(window, "innerHeight", { configurable: true, get: () => frame.height });
    Object.defineProperty(window, "scrollY", { configurable: true, get: () => frame.scrolled });
});
afterEach(() => {
    vi.clearAllTimers();
    vi.useRealTimers();
});

describe("the question's buttons take a press only when they have stood still (gofractally/psibase#2945)", () => {
    // THE FAULT THIS CATCHES: a button that is live the instant it is drawn, and a "no" left live while the "yes" is
    // held. Planted: `!still` taken out of "Don't allow"'s rule in `setLive` (approve.ts); seen red ("Don't allow"
    // was drawn live at once), restored.
    it("neither button is live until the question has stood for the moment; then Don't allow is taken, once", async () => {
        await open();
        expect(held()).toEqual([true, true]);
        expect(pressAt(DECLINE_FIRST)).toBe("decline");
        await vi.advanceTimersByTimeAsync(STANDING_MS - 1);
        expect(held()).toEqual([true, true]);
        expect(pressAt(DECLINE_FIRST)).toBe("decline");
        expect(pressAt(DECLINE_FIRST - 52)).toBe("allow");
        expect(answers()).toEqual([]);

        await vi.advanceTimersByTimeAsync(1);
        expect(held()).toEqual([false, false]);
        expect(pressAt(DECLINE_FIRST)).toBe("decline");
        // (A second press while the answer is on its way is not a second answer.)
        at("decline").click();
        await settle();
        expect(answers()).toEqual([{ method: "grant_answer", args: { id: "r1", quota: 0, allow: false } }]);
        expect(at<HTMLElement>("other-title").textContent).toBe("Not allowed");
    });

    it("after the moment Allow allows the amount in the form, once", async () => {
        await open();
        await stand();
        expect(pressAt(DECLINE_FIRST - 52)).toBe("allow");
        at("allow").click();
        await settle();
        expect(answers()).toEqual([{ method: "grant_answer", args: { id: "r1", quota: 65536, allow: true } }]);
        expect(at<HTMLElement>("other-title").textContent).toBe("Allowed");
    });

    // THE FAULT THIS CATCHES: the one that was seen. A sheet made taller after the first paint puts "Allow" where
    // "Don't allow" was, and a press on its way to "Don't allow" allows. Planted: the word "moved" not heeded
    // (approve.ts, what `standing` is given to tell: `setLive` run only at "still"); seen red (both buttons were
    // still drawn live the instant the sheet was made taller), restored.
    it("a sheet made taller after the first paint: a press at Don't allow's old place does nothing", async () => {
        await open();
        await stand();
        expect(held()).toEqual([false, false]);
        expect(standsAt(DECLINE_FIRST)).toBe("decline");

        madeTaller(true);
        // What stands where "Don't allow" was is "Allow", and it takes no press; nor does "Don't allow", 52 lower.
        expect(standsAt(DECLINE_FIRST)).toBe("allow");
        expect(held()).toEqual([true, true]);
        expect(pressAt(DECLINE_FIRST)).toBe("allow");
        expect(pressAt(DECLINE_FIRST + 52)).toBe("decline");
        await vi.advanceTimersByTimeAsync(STANDING_MS - 1);
        expect(held()).toEqual([true, true]);
        expect(pressAt(DECLINE_FIRST)).toBe("allow");
        await settle();
        expect(answers()).toEqual([]);

        // It has stood for the moment: live again, and "Don't allow" is taken where it now stands.
        await vi.advanceTimersByTimeAsync(1);
        expect(held()).toEqual([false, false]);
        expect(pressAt(DECLINE_FIRST + 52)).toBe("decline");
        await settle();
        expect(answers()).toEqual([{ method: "grant_answer", args: { id: "r1", quota: 0, allow: false } }]);
    });

    // THE FAULT THIS CATCHES: a move in the same instant as the press, before any event of it was told: the button
    // still looks live, and only a look at the press itself sees that it has moved. Planted: `if (!stood.still())
    // return setLive();` taken out of `decide` (approve.ts); seen red (`grant_answer` with `allow: true` was called:
    // the press meant for "Don't allow" allowed), restored.
    it("a move in the same instant as the press, told by no event yet: the press is not taken", async () => {
        await open();
        await stand();
        madeTaller(false);
        expect(held()).toEqual([false, false]);
        expect(pressAt(DECLINE_FIRST)).toBe("allow");
        await settle();
        expect(answers()).toEqual([]);
        // And it is drawn held from that press on, for the moment.
        expect(held()).toEqual([true, true]);
        await stand();
        expect(held()).toEqual([false, false]);
    });
});
