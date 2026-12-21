// THE ASK PAGE'S ONE BUTTON TAKES A PRESS ONLY WHEN IT HAS STOOD STILL (gofractally/psibase#2945): the ask page's own
// module (../../site/ask.js, a plain module that nothing builds), run in happy-dom as ask.html loads it in Home's
// frame. It is kept here, beside the account page's tests, for the same reason they are: this is the one package of
// the service's pages that has the test tools, and this folder's stand-ins answer the module's absolute imports. The
// watch itself (`standing`) is the library's own code (common-lib.stand-in.ts hands it on).
//
// WHAT IS PLAYED: Home (the page's parent: what the page tells it is written down, and the test says Home's part of
// the dock's messages), the plugin (`world.functionCall`: the account's rule, and `packSaid`, answered when the test
// says), the clock, and THE FRAME: how tall it is, and so where "Continue" stands (happy-dom lays nothing out). A press
// is made at a height in the frame (`pressAt`) and goes to the button only if it stands there THEN and is not held, as
// a person's does.
//
// WHAT WAS SHOWN of Home's frame: it is drawn 160 px tall and grows to about 554 in one animation. No press was shown
// to land on a button it was not aimed at. EVERYTHING ELSE HERE IS THE TEST'S OWN PLAY, seen nowhere: where the
// button stands (at the foot of a frame shorter than the page, as ask.css holds it there; where the page ends in a
// frame that shows all of it) and how tall the line above it is. The case the rule is for: a press on its way to
// something else can land on "Continue", which has come to be there.
/* eslint-disable @typescript-eslint/no-explicit-any */
import fs from "node:fs";
import path from "node:path";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { hashedName, kindOf, readableName } from "../../../../../user/Tokens/ui/e2e/names.mjs";
import { STANDING_MS } from "./common-lib.stand-in";

const MARKUP = fs.readFileSync(path.resolve(__dirname, "../../site/ask.html"), "utf8");
const BODY = MARKUP.slice(MARKUP.indexOf("<body"), MARKUP.indexOf("</body>")).replace(/^<body[^>]*>/, "").replace(/<script[\s\S]*?<\/script>/g, "");
const HOME = "https://home.net.example";
const settled = async () => {
    for (let i = 0; i < 20; i++) await Promise.resolve();
};
/** The moment the button has to stand before it takes a press. */
const stand = () => vi.advanceTimersByTimeAsync(STANDING_MS);
/** The shared account that is to send, as the address and Home's hand-over carry it: one whose number reads as its name, and one whose number is a hash. */
const NAMES = [readableName("oih"), hashedName("oih")];

/** The frame as it was shown to be drawn, and as tall as it was shown to become. */
const SHORT = 160;
const GROWN = 554;
/** The test's own: the button's height, how far its top is above the frame's foot when ask.css holds it there, where its top is in a frame that shows the whole page, and the height of the line above it. */
const TALL = 46;
const FOOT = 58;
const PAGE = 400;
const LINE = 18;
const frame = { height: SHORT };
/** The middle of the button in the short frame, and in the grown one (with no line above it). */
const CONTINUE_SHORT = SHORT - FOOT + TALL / 2;
const CONTINUE_GROWN = PAGE + TALL / 2;
const NOWHERE = { left: 0, top: 0, width: 0, height: 0 };
const button = () => document.querySelector<HTMLButtonElement>('[data-do="continue"]')!;
/** Where the button stands in the frame now. */
const place = () => ({ left: 16, top: Math.min(frame.height - FOOT, PAGE + (document.getElementById("status")?.textContent ? LINE : 0)), width: 488, height: TALL });
/**
 * A press at `y` in the frame: it goes to the button if it stands there NOW, and a button that is held is given
 * nothing. That it stands there, and (where `live` is given) whether it is drawn live, is the test's own play,
 * checked here: not a claim on the page.
 */
const pressAt = (y: number, live?: boolean) => {
    const { top, height } = button().getBoundingClientRect();
    if (!(y >= top && y < top + height)) throw new Error(`the test's play is off: at ${y} the button does not stand (it is at ${top})`);
    if (live !== undefined && live === button().disabled) throw new Error(`the test's play is off: the button is ${button().disabled ? "held" : "live"} at this press`);
    if (!button().disabled) button().click();
};
/** Home makes the frame as tall as it was shown to become. `told`: the window says so. */
const madeTaller = (told: boolean) => {
    frame.height = GROWN;
    if (told) window.dispatchEvent(new Event("resize"));
};
/** [the button is held, it is drawn as this site draws a button that takes no press]. */
const heldNow = () => [button().disabled, button().classList.contains("off")];

/** What the page told Home, in order. */
let told: any[] = [];
const parent = { postMessage: (message: unknown) => void told.push(message) };
/** Home's part of the dock's messages. */
const hear = (message: Record<string, unknown>) => window.dispatchEvent(new MessageEvent("message", { data: { dock: 1, ...message }, origin: HOME, source: parent as unknown as Window }));
/** What was asked of the plugin's `packSaid`, each answered when the test says. */
let packs: { params: unknown[]; done: (said: Uint8Array) => void; fail: (e: Error) => void }[] = [];
const packed = () => packs.map((one) => one.params);
/** What the page put on the window to listen with: taken off when a test is over, as the frame is taken away. */
let listening: [string, EventListenerOrEventListenerObject, boolean | AddEventListenerOptions | undefined][] = [];

/** How long the page is in the frame before Home hands it the whole (the test's own). */
const BEFORE = 300;
/** The ask page in Home's frame for `account`, handed one action to send, and drawn. */
const open = async (account: string) => {
    document.body.innerHTML = BODY;
    (window as unknown as { happyDOM: { setURL: (url: string) => void } }).happyDOM.setURL(`https://auth-multi.net.example/ask.html?account=${account}`);
    Object.defineProperty(window, "parent", { configurable: true, value: parent });
    vi.resetModules();
    const { world } = await import("./world");
    world.functionCall = async (call) => (call.method === "accountRule" ? { needed: 2, approvers: 3, lifetime: 259200 } : new Promise((done, fail) => void packs.push({ params: call.params, done, fail })));
    await import("../../site/ask.js" as string);
    await vi.advanceTimersByTimeAsync(BEFORE);
    hear({ type: "wrap-whole", account, actions: [{ sender: account, service: "tokens", method: "credit", rawData: "00" }] });
    hear({ type: "rendered", id: told.find((m) => m.type === "render-action").id, headline: "Send 5 to bob", detail: null });
    await settled();
};

beforeEach(() => {
    // (The page's own clock too: the moment is counted on `performance.now`.)
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "performance"] });
    told = [];
    packs = [];
    frame.height = SHORT;
    Object.defineProperty(window, "innerHeight", { configurable: true, get: () => frame.height });
    vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
        return (this.isConnected && this.matches('[data-do="continue"]') ? place() : NOWHERE) as DOMRect;
    });
    const add = window.addEventListener.bind(window);
    vi.spyOn(window, "addEventListener").mockImplementation((type, run, options) => {
        listening.push([type, run, options]);
        add(type, run, options);
    });
});
afterEach(() => {
    vi.restoreAllMocks();
    for (const [type, run, options] of listening) window.removeEventListener(type, run, options);
    listening = [];
    vi.clearAllTimers();
    vi.useRealTimers();
});

describe.each(NAMES.map((account) => ({ account, kind: kindOf(account) })))("the ask page's Continue takes a press only when it has stood still: the shared account $kind", ({ account }) => {
    // THE FAULTS THIS CATCHES: a button that is live the instant it is drawn, a moment of the page's own that is
    // shorter than the library's, a button that stays held, and one that is held or live without looking it. Planted
    // in ask.js, each seen red and restored: `setLive` holding only while an answer is on its way: it was live as
    // drawn; `500` given to `standing` in place of `STANDING_MS`: live a millisecond before the moment was over; the
    // word "still" not heeded, and `setLive()` left out at the end of `draw`: still held after the moment; the class
    // `off` not set with `disabled`: live, and still drawn as a button that takes no press.
    it("it is drawn held, and shown so, until it has stood for the library's moment from when it was drawn, and not a millisecond less", async () => {
        await open(account);
        expect(heldNow()).toEqual([true, true]);
        await vi.advanceTimersByTimeAsync(STANDING_MS - 1);
        expect(heldNow()).toEqual([true, true]);
        await vi.advanceTimersByTimeAsync(1);
        expect(heldNow()).toEqual([false, false]);
    });

    // THE FAULTS THIS CATCHES: an answer taken from a press within the moment, and a button left live while an
    // answer is on its way. Planted, each seen red and restored: `setLive` holding only while an answer is on its
    // way, together with the look at the press taken out (the page as it was before the rule): `packSaid` was asked
    // by a press within the moment; `pressing` left out of `setLive`'s rule: live while the answer was on its way;
    // the `wrap-said` line taken out: Home was handed nothing.
    it("a press within the moment asks nothing of the plugin; after it one press does, the button is held while that is on its way, and what the plugin packed is handed to Home", async () => {
        await open(account);
        pressAt(CONTINUE_SHORT);
        expect(packed()).toEqual([]);
        await stand();
        document.querySelector<HTMLTextAreaElement>("#reason")!.value = "the rent";
        document.querySelector<HTMLSelectElement>("#lifetime")!.value = "86400";
        pressAt(CONTINUE_SHORT, true);
        expect(heldNow()).toEqual([true, true]);
        packs[0].done(new Uint8Array([0x0a, 0x0b]));
        await settled();
        expect([packed(), told.filter((m) => m.type === "wrap-said")]).toEqual([[["the rent", 86400]], [{ dock: 1, type: "wrap-said", said: "0a0b" }]]);
    });

    // THE FAULTS THIS CATCHES: the one the rule is for: the frame made taller moves the button, and a press on its
    // way to something else can land on it. Planted, each seen red and restored: the word "moved" not heeded (what
    // `standing` is given to tell runs `setLive` only at "still"): still drawn live the instant the frame was made
    // taller; `500` in place of `STANDING_MS`: live a millisecond before the moment was over; the watch ended at the
    // move (`stood.stop()` at "moved"): held for good, the press after the moment asked nothing.
    it("the frame made taller after the first paint (160 to 554): the button is held again for the whole moment, then taken where it now stands", async () => {
        await open(account);
        await stand();
        madeTaller(true);
        expect(heldNow()).toEqual([true, true]);
        pressAt(CONTINUE_GROWN);
        await vi.advanceTimersByTimeAsync(STANDING_MS - 1);
        expect(heldNow()).toEqual([true, true]);
        await vi.advanceTimersByTimeAsync(1);
        pressAt(CONTINUE_GROWN);
        expect(packed()).toEqual([["", 0]]);
    });

    // THE FAULTS THIS CATCHES: a move in the same instant as the press, before any event of it was told: the button
    // still looks live, and only a look at the press itself sees that it has moved. Planted, each seen red and
    // restored: `if (!stood.still()) return setLive();` taken out of the press: `packSaid` was asked; that line made
    // `return;`, with the word "moved" not heeded: the press was refused and the button left drawn live;
    // `pressing = true` put before that line: after the refused press nothing was taken any more.
    it("a move in the same instant as the press, told by no event yet: nothing is asked of the plugin and the button is drawn held; a moment later it is taken", async () => {
        await open(account);
        await stand();
        madeTaller(false);
        // (Nothing told the page: the button is still drawn live, and it now stands where the press comes down.)
        pressAt(CONTINUE_GROWN, true);
        expect(packed()).toEqual([]);
        expect(heldNow()).toEqual([true, true]);
        await stand();
        pressAt(CONTINUE_GROWN);
        expect(packed()).toEqual([["", 0]]);
    });

    // THE FAULTS THIS CATCHES: a line of the page's own that moves the button with no event to tell of it. Planted,
    // each seen red and restored: after a failed answer the button made live at once, as before the rule
    // (`go.disabled = false` in place of `setLive()`): it was live as the line came above it; `pressing = false`
    // taken out of the `catch`: held for good, the press after the moment asked nothing.
    it("an answer that could not be packed: the line that says so comes above the button, which is held for the moment and then takes a press again", async () => {
        await open(account);
        madeTaller(true);
        await stand();
        pressAt(CONTINUE_GROWN, true);
        packs[0].fail(new Error("The plugin could not be asked."));
        await settled();
        expect(heldNow()).toEqual([true, true]);
        await stand();
        pressAt(CONTINUE_GROWN + LINE);
        expect(packed()).toEqual([
            ["", 0],
            ["", 0],
        ]);
    });

    // THE FAULT THIS CATCHES: the other line of the page's own. Planted: `stood.look()` taken out of what the page
    // does at "wrap-short"; seen red (the button stayed drawn live as the line came above it), restored.
    // (Home sends this word after the page has said; the page takes it whenever it comes, and its line moves the button either way.)
    it("Home's word that this device holds too few keys puts a line above the button: it is held at once, with no event to tell of the move", async () => {
        await open(account);
        madeTaller(true);
        await stand();
        hear({ type: "wrap-short", held: 1, needed: 2 });
        expect(heldNow()).toEqual([true, true]);
    });

    // THE FAULT THIS CATCHES: a timer left running once the page has nothing more to ask. Planted: `stood.stop()`
    // taken out after "wrap-said"; seen red (one timer was left), restored.
    it("once it has said, no timer is left: not the one a move armed while the answer was on its way, and none for a move after", async () => {
        await open(account);
        // (The page's wait for each action's line, of before this rule, runs out by itself.)
        await vi.advanceTimersByTimeAsync(5000);
        pressAt(CONTINUE_SHORT, true);
        madeTaller(true);
        packs[0].done(new Uint8Array([1]));
        await settled();
        frame.height = SHORT;
        window.dispatchEvent(new Event("resize"));
        expect(vi.getTimerCount()).toBe(0);
    });
});
