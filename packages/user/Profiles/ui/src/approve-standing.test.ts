// THE APPROVAL SHEET'S TWO BUTTONS TAKE A PRESS ONLY WHEN THEY HAVE STOOD STILL (gofractally/psibase#2945):
// approve.html and src/approve.ts over the plugin played at the sheet's own contract (./plugin-live: the plugin's
// state, its one call, and the watch of the one request). The library is the tree's own, `standing` with it. (That
// the watch's bytes are the plugin's, and what the sheet says: approve.test.ts.)
//
// THE FRAME THE SHEET IS SHOWN IN IS PLAYED (`frame`): how tall it is and how far the page stands scrolled in it, and
// so where the two buttons stand (happy-dom lays nothing out). A press is made at a height in the frame (`pressAt`)
// and goes to the button that stands there THEN, as a person's does; a button that is held is given nothing, as in a
// browser. The clock is played too.
//
// WHAT WAS SHOWN of Home's frame: it is drawn 160 px tall and grows to about 554 in one animation. No press was shown
// to land on another button. EVERYTHING ELSE HERE IS THE TEST'S OWN PLAY, seen nowhere: where the buttons stand in the
// page, how tall the reason's line is, and that the page stood scrolled in the short frame by the distance from one
// button to the next, so that when the frame is made taller and the page comes back to its top the first button stands
// where the second stood. That is the case the rule is for: a press on its way to "Don't allow" can then land on
// "Allow".
import fs from "node:fs";
import path from "node:path";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { STANDING_MS } from "@psibase/common-lib";

import { hashedName, kindOf, readableName } from "../../../Tokens/ui/e2e/names.mjs";
import type { Asking, Live } from "./hooks";

type State = { status: "starting" | "live"; reason: string; user: string; service: string; session: number };
type Watch = { id: string; onItem: (item: Live<Asking | null>) => void };
/** The plugin as the sheet has it: its state, the calls made of it (each answered when the test says), and who follows its session. */
class Played {
    current: State;
    calls: { method: string; args: unknown; done: () => void; fail: (e: Error) => void }[] = [];
    watches: Watch[] = [];
    private sessions = new Set<(state: State) => void>();
    constructor(user: string) {
        this.current = { status: "live", reason: "", user, service: "profiles", session: 1 };
    }
    state = () => this.current;
    onState = (handler: (state: State) => void) => {
        handler(this.current);
        return () => {};
    };
    onSession = (handler: (state: State) => void) => {
        this.sessions.add(handler);
        return () => void this.sessions.delete(handler);
    };
    call = (method: string, args: unknown) => new Promise<void>((done, fail) => void this.calls.push({ method, args, done, fail }));
    /** The plugin was started again: what the sheet read is void. */
    again() {
        this.current = { ...this.current, session: this.current.session + 1 };
        for (const handler of this.sessions) handler(this.current);
    }
    /** What was asked of the plugin, in order. */
    said = () => this.calls.map((call) => [call.method, call.args]);
}

const made = vi.hoisted(() => ({ plugin: undefined as unknown }));
vi.mock("./plugin-live", () => ({
    livePlugin: () => made.plugin,
    watchRequest: (id: string, onItem: Watch["onItem"]) => {
        (made.plugin as Played).watches.push({ id, onItem });
        return () => {};
    },
}));

const ID = "0123456789abcdef0123456789abcdef";
const MARKUP = fs.readFileSync(path.resolve(__dirname, "../approve.html"), "utf8");
const BODY = MARKUP.slice(MARKUP.indexOf("<body>") + 6, MARKUP.indexOf("</body>")).replace(/<script[\s\S]*?<\/script>/g, "");
const at = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;
const settled = async () => {
    for (let i = 0; i < 8; i++) await Promise.resolve();
};
/** The moment the buttons have to stand before one takes a press. */
const stand = () => vi.advanceTimersByTimeAsync(STANDING_MS);
/** The account the question is put to, as the address carries it and as the plugin says who is signed in: one whose number reads as its name, and one whose number is a hash. */
const NAMES = [readableName("oih"), hashedName("oih")];
const asking = (user: string, why = ""): Asking => ({ id: ID, app: "shop", origin: "shop", account: user, why, askedAt: 1_796_385_600 });
const handed = (data: Asking | null): Live<Asking | null> => ({ pending: false, followed: true, data });

/** The frame as it was shown to be drawn, and as tall as it was shown to become. */
const SHORT = 160;
const GROWN = 554;
/** The test's own: a button's height, the distance from one button's top to the next one's, the height of the reason's line. */
const TALL = 48;
const PITCH = 58;
const REASON = 24;
/** Where the two buttons are in the PAGE without the reason's line (their tops): the second right under the first. */
const IN_PAGE = { allow: 100, decline: 100 + PITCH };
const frame = { height: SHORT, scrolled: PITCH };
/** The middle of each button as the short frame first shows it. */
const ALLOW_FIRST = IN_PAGE.allow - PITCH + TALL / 2;
const DECLINE_FIRST = IN_PAGE.decline - PITCH + TALL / 2;
const NOWHERE = { left: 0, top: 0, width: 0, height: 0 };
type Name = "allow" | "decline";
/** Which of the two stands at `y` in the frame now. */
const standsAt = (y: number): Name | undefined =>
    (["allow", "decline"] as const).find((name) => {
        const { top, height } = at(name).getBoundingClientRect();
        return height > 0 && y >= top && y < top + height;
    });
/**
 * A press at `y` in the frame: it goes to whatever stands there NOW, and a button that is held is given nothing.
 * `stands` is the button the test's play puts there, and `live` (where given) whether it is drawn live: checked here
 * as the test's own play, not as a claim on the sheet.
 */
const pressAt = (y: number, stands: Name, live?: boolean) => {
    const name = standsAt(y);
    if (name !== stands) throw new Error(`the test's play is off: at ${y} stands ${name}, not ${stands}`);
    const button = at<HTMLButtonElement>(name);
    if (live !== undefined && live === button.disabled) throw new Error(`the test's play is off: ${name} is ${button.disabled ? "held" : "live"} at this press`);
    if (!button.disabled) button.click();
};
/** Home makes the frame as tall as it was shown to become: the page comes back to its top. `told`: the window says so. */
const madeTaller = (told: boolean) => {
    frame.height = GROWN;
    frame.scrolled = 0;
    if (told) window.dispatchEvent(new Event("resize"));
};
/** [the first button is held, the second is]. */
const heldNow = () => [at<HTMLButtonElement>("allow").disabled, at<HTMLButtonElement>("decline").disabled];

/** What the sheet put on the window to listen with: taken off when a test is over, as the frame is taken away. */
let listening: [string, EventListenerOrEventListenerObject, boolean | AddEventListenerOptions | undefined][] = [];

/** The sheet in Home's frame, opened for the request `ID` as `user`, with the request handed over by its watch. */
const asked = async (user: string, why = "") => {
    const plugin = new Played(user);
    made.plugin = plugin;
    document.body.innerHTML = BODY;
    for (const name of ["allow", "decline"] as const)
        at(name).getBoundingClientRect = () =>
            (at("decide").hidden ? NOWHERE : { left: 16, top: IN_PAGE[name] + (at("reason").hidden ? 0 : REASON) - frame.scrolled, width: 408, height: TALL }) as DOMRect;
    (window as unknown as { happyDOM: { setURL: (url: string) => void } }).happyDOM.setURL(`https://profiles.psibase.example/approve.html?request=${ID}&user=${user}`);
    Object.defineProperty(window, "top", { configurable: true, value: {} });
    vi.resetModules();
    await import("./approve");
    plugin.watches[0].onItem(handed(asking(user, why)));
    return plugin;
};

beforeEach(() => {
    // (The sheet's own clock too: the moment is counted on `performance.now`.)
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "performance"] });
    frame.height = SHORT;
    frame.scrolled = PITCH;
    Object.defineProperty(window, "innerHeight", { configurable: true, get: () => frame.height });
    Object.defineProperty(window, "scrollY", { configurable: true, get: () => frame.scrolled });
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

describe.each(NAMES.map((user) => ({ user, kind: kindOf(user) })))("the sheet's buttons take a press only when they have stood still: $kind", ({ user }) => {
    // THE FAULTS THIS CATCHES: a button that is live the instant it is drawn, a "no" left live while the "yes" is
    // held, a moment of the sheet's own that is shorter than the library's, and buttons that stay held. Planted, each
    // seen red and restored: "Don't allow" held only while an answer is on its way (`decline.disabled = pressing` put
    // after the loop in `setLive`, approve.ts): it was drawn live at once; `500` given to `standing` in place of
    // `STANDING_MS`: both were live a millisecond before the moment was over; the word "still" not heeded by what
    // `standing` is given to tell: both stayed held after the moment.
    it("both are drawn held until the question has stood for the library's moment, and not a millisecond less", async () => {
        await asked(user);
        expect(heldNow()).toEqual([true, true]);
        await vi.advanceTimersByTimeAsync(STANDING_MS - 1);
        expect(heldNow()).toEqual([true, true]);
        await vi.advanceTimersByTimeAsync(1);
        expect(heldNow()).toEqual([false, false]);
    });

    // THE FAULTS THIS CATCHES: an answer taken from a press within the moment, and buttons left live while an answer
    // is on its way. Planted, each seen red and restored: `setLive` holding only while an answer is on its way,
    // together with the look at the press taken out of `decide` (the sheet as it was before the rule): the plugin
    // was called by a press within the moment; `pressing` left out of `setLive`'s rule: both were drawn live while
    // the answer was on its way; the second button's press made to allow: the answer was `allow: true`.
    it("a press within the moment answers nothing, on either button; after it one press answers, and both are held while that is on its way", async () => {
        const plugin = await asked(user);
        pressAt(DECLINE_FIRST, "decline");
        pressAt(ALLOW_FIRST, "allow");
        expect(plugin.said()).toEqual([]);
        await stand();
        pressAt(DECLINE_FIRST, "decline", true);
        expect(heldNow()).toEqual([true, true]);
        expect(plugin.said()).toEqual([["answer_request", { id: ID, allow: false }]]);
    });

    // THE FAULTS THIS CATCHES: the one the rule is for. In this play the frame made taller puts "Allow" where "Don't
    // allow" stood, and a press on its way to "Don't allow" can land on "Allow". Planted, each seen red and restored:
    // the word "moved" not heeded (what `standing` is given to tell runs `setLive` only at "still"): both were still
    // drawn live the instant the frame was made taller; `500` in place of `STANDING_MS`: both were live a millisecond
    // before the moment was over; the watch ended at the move (`stood.stop()` at "moved"): held for good, the press
    // after the moment answered nothing.
    it("the frame made taller after the first paint (160 to 554): both are held again for the whole moment, then the second is taken where it now stands", async () => {
        const plugin = await asked(user);
        await stand();
        madeTaller(true);
        // What stands where "Don't allow" stood is "Allow", and neither takes a press.
        expect(heldNow()).toEqual([true, true]);
        pressAt(DECLINE_FIRST, "allow");
        await vi.advanceTimersByTimeAsync(STANDING_MS - 1);
        expect(heldNow()).toEqual([true, true]);
        await vi.advanceTimersByTimeAsync(1);
        pressAt(DECLINE_FIRST + PITCH, "decline");
        expect(plugin.said()).toEqual([["answer_request", { id: ID, allow: false }]]);
    });

    // THE FAULTS THIS CATCHES: a move in the same instant as the press, before any event of it was told: the button
    // still looks live, and only a look at the press itself sees that it has moved. Planted, each seen red and
    // restored: `if (!stood.still()) return setLive();` taken out of `decide`: `answer_request` was called with
    // `allow: true` (in this play the press aimed at where "Don't allow" stood is given to "Allow"); that line made
    // `return;`, with the word "moved" not heeded: the press was refused and both were left drawn live;
    // `pressing = true` put before that line: after the refused press nothing was taken any more.
    it("a move in the same instant as the press, told by no event yet: the press answers nothing and both are drawn held; a moment later the answer is taken", async () => {
        const plugin = await asked(user);
        await stand();
        madeTaller(false);
        // (Nothing told the sheet: the first button is still drawn live, and it stands where the press was aimed.)
        pressAt(DECLINE_FIRST, "allow", true);
        expect(plugin.said()).toEqual([]);
        expect(heldNow()).toEqual([true, true]);
        await stand();
        pressAt(DECLINE_FIRST + PITCH, "decline");
        expect(plugin.said()).toEqual([["answer_request", { id: ID, allow: false }]]);
    });

    // THE FAULTS THIS CATCHES: a line of the sheet's own that moves the buttons with no event to tell of it. Planted,
    // each seen red and restored: a look made only when the question comes on screen, and the buttons drawn from a
    // flag the two edges set (not from `stood.still()`): both stayed drawn live as the reason's line came above
    // them; the first button's press made to decline: the answer was `allow: false`.
    it("the app's reason comes above the buttons, told by no event: both are held at once; a moment later the first allows", async () => {
        const plugin = await asked(user);
        await stand();
        plugin.watches[0].onItem(handed(asking(user, "to show who you trade with")));
        expect(heldNow()).toEqual([true, true]);
        await stand();
        pressAt(ALLOW_FIRST + REASON, "allow");
        expect(plugin.said()).toEqual([["answer_request", { id: ID, allow: true }]]);
    });

    // THE FAULT THIS CATCHES: a timer left running once the sheet has nothing more to ask. Planted: `stood.stop()`
    // taken out of the answer's `then`; seen red (one timer was left), restored.
    it("once answered no timer is left: not the one a move armed while the answer was on its way, and none for a move after", async () => {
        const plugin = await asked(user);
        await stand();
        pressAt(ALLOW_FIRST, "allow", true);
        madeTaller(true);
        plugin.calls[0].done();
        await settled();
        // (The sheet now says what was answered, and its frame is made another height for that.)
        frame.height = SHORT;
        window.dispatchEvent(new Event("resize"));
        expect(vi.getTimerCount()).toBe(0);
    });

    // THE FAULT THIS CATCHES: a question drawn again after its answer with buttons nothing watches any more, which
    // then take no press ever. Planted: `stood = watching()` taken out of what follows the session; seen red (the
    // second answer was not taken), restored.
    it("asked anew after its answer (the plugin was started again): the buttons are watched anew, held for the moment and then taken", async () => {
        const plugin = await asked(user);
        await stand();
        pressAt(ALLOW_FIRST, "allow", true);
        plugin.calls[0].done();
        await settled();
        plugin.again();
        plugin.watches[0].onItem(handed(asking(user)));
        await stand();
        pressAt(DECLINE_FIRST, "decline");
        expect(plugin.said()).toEqual([
            ["answer_request", { id: ID, allow: true }],
            ["answer_request", { id: ID, allow: false }],
        ]);
    });
});
