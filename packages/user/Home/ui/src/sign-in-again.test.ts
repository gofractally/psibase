// "THIS DEVICE CANNOT ACT FOR THE ACCOUNT": the dock takes the tab through the passkey round and back to the same
// place (sign-in-again.ts; gofractally/psibase#2905).
//
// WHAT IS PLAYED: the dock's page as far as the making of the supervisor's frame touches it (a document that makes
// one frame, a window that takes listeners), the tab's own storage, the clock, who is signed in, whether an app is in
// front, and whether the browser says the person pressed. WHAT IS REAL: the frame's making and its listener (carry.ts
// `startCarrier`), the carrier, the rule (`signInAgain`), and the keeping of the fragment (kept-fragment.ts). Every
// message is given to the page's listeners as a browser gives one: its data, the window it came from, and that
// window's origin.
//
// WHAT THE FRAME SAYS FOR EACH CAUSE is held where it is said: Supervisor `ui/src/sign-in-required.test.ts` and
// `host-submit.test.ts`. A locked vault and a refused session are said in the same words; a missing key in a browser
// that keeps the vault apart carries the vault's request.
//
// NOT HELD HERE: the page's own lines that hand the rule its facts (main.ts: who is signed in, the app in front, the
// browser's word on a press, the move of the tab). The page cannot be loaded in a test; a walk on a node shows them.
import { afterEach, describe, expect, it, vi } from "vitest";

import { accountName, accountNumber } from "../../../CommonApi/common/packages/common-lib/src/account-number";
import { MESSAGE, READY, PROTOCOL, REQUEST, startCarrier } from "./carry";
import { type Keeper, takeFragment } from "./kept-fragment";
import { LED_KEY, LED_MS, signInAgain } from "./sign-in-again";

const SAID = "PSIBASE_SIGN_IN_REQUIRED";
const SUPERVISOR = "https://supervisor.psibase.localhost";
const APP = "https://tokens.psibase.localhost";
const T0 = 1_800_000_000_000;

// WHO IS SIGNED IN, of both kinds of name (gofractally/psibase#2608): one whose number reads back as the name, and one
// whose number is a hash, by its spelling and by the text of its number. The kinds are checked, not assumed.
const READABLE = "alice1";
const HASHED = "tkbznonku";
const isHashed = (name: string) => accountNumber(name) >= 1n << 63n;
if (isHashed(READABLE) || !isHashed(HASHED)) throw new Error("the names of this test are not of the kinds it says");
const SIGNED_IN = [READABLE, HASHED, accountName(accountNumber(HASHED))];

/** The tab's own storage, played. */
const tab = (): Keeper => {
    const kept = new Map<string, string>();
    return { getItem: (key) => kept.get(key) ?? null, setItem: (key, value) => void kept.set(key, value), removeItem: (key) => void kept.delete(key) };
};

type Facts = { who: string | null | undefined; inFront: boolean; here: string; pressed: boolean; keeper: Keeper | undefined; now: number };

/**
 * THE DOCK'S PAGE, LOADED ONCE: the one frame of the supervisor's host is made in it, and the rule hears what the
 * carrier hears. `say`: a message arrives at the page (from that frame's window at the supervisor's origin, unless
 * another window or origin is given). `went`: where the tab was taken. `told`: what pages were told. `posted`: what
 * was posted to the supervisor's frame.
 */
const dock = (given: Partial<Facts> = {}) => {
    const facts: Facts = { who: READABLE, inFront: true, here: "/@tokens/send?to=bob#memo", pressed: false, keeper: tab(), now: T0, ...given };
    const host = { postMessage: vi.fn() };
    const frame = { id: "", dataset: {} as Record<string, string>, src: "", hidden: false, title: "", contentWindow: host };
    const listeners: ((event: object) => void)[] = [];
    vi.stubGlobal("document", { createElement: () => frame, body: { append: () => undefined } });
    vi.stubGlobal("window", { addEventListener: (type: string, hear: (event: object) => void) => void (type === "message" && listeners.push(hear)) });
    const went: string[] = [];
    const told: unknown[] = [];
    const again = signInAgain({
        origin: SUPERVISOR,
        who: () => facts.who,
        inFront: () => facts.inFront,
        here: () => facts.here,
        keeper: () => facts.keeper,
        now: () => facts.now,
        pressed: () => facts.pressed,
        go: (address) => void went.push(address),
    });
    const carry = startCarrier(SUPERVISOR, {
        tell: (page, message) => void told.push([page, message]),
        who: () => facts.who ?? null,
        present: () => undefined,
        dismiss: () => undefined,
        serves: () => true,
        asks: () => true,
        parted: () => false,
        device: () => undefined,
        unpublished: () => undefined,
        signInAgain: again.heard,
    });
    const say = (data: unknown, from: { source?: object | null; origin?: string } = {}) => {
        for (const hear of listeners) hear({ data, source: "source" in from ? from.source : host, origin: from.origin ?? SUPERVISOR });
    };
    // (The frame is up: what the dock posts to it from here on is posted, not kept for its hello.)
    say({ type: READY, protocol: PROTOCOL, answers: [] });
    return { facts, say, went, told, posted: host.postMessage, again, carry, frame };
};

/** An address of the sign-in page, as that page reads one: the page, and each thing its query says. */
const read = (address: string) => {
    const url = new URL(address);
    return { page: `${url.origin}${url.pathname}`, ...Object.fromEntries(url.searchParams) };
};
const ROUND = { page: `${SUPERVISOR}/sign-in.html`, app: "home", path: "/@tokens/send?to=bob", refresh: "1", asked: "1" };

afterEach(() => {
    vi.unstubAllGlobals();
});

describe("the dock's own frame of the supervisor's host says that this device cannot act for the account", () => {
    for (const who of SIGNED_IN)
        for (const [cause, said, round] of [
            ["THE VAULT IS LOCKED", { type: SAID }, ROUND],
            ["NO KEY THE NETWORK TAKES, in a browser that keeps the vault apart", { type: SAID, enter: "rq.A_b~c-9" }, { ...ROUND, enter: "rq.A_b~c-9" }],
            ["NO SESSION", { type: SAID }, ROUND],
        ] as const)
            it(`${cause}, signed in as ${who}: the tab is taken ONCE to the sign-in page's round, back to the app and path in front; the fragment stays in the tab; no page is told and nothing is posted to the frame`, () => {
                const { say, went, told, posted, facts } = dock({ who });
                say(said);
                expect(went.map(read)).toEqual([round]);
                // (The fragment is not in the address: it is kept for the way back to exactly that place.)
                expect(takeFragment(facts.keeper, "/@tokens/send?to=bob", T0 + 1000)).toBe("#memo");
                expect([told, posted.mock.calls]).toEqual([[], []]);
            });

    it("WHAT CAME AS `enter` AND IS NO REQUEST OF THE VAULT'S is not passed on: the round is the plain one", () => {
        for (const enter of ["rq 1", "rq/1", "a&refresh=0", "", "x".repeat(513), 7, ["rq"], null]) {
            const { say, went } = dock();
            say({ type: SAID, enter });
            expect(went.map(read), JSON.stringify(enter)).toEqual([ROUND]);
        }
        // (The longest that is one goes as it came.)
        const { say, went } = dock();
        say({ type: SAID, enter: "x".repeat(512) });
        expect(went.map(read)).toEqual([{ ...ROUND, enter: "x".repeat(512) }]);
    });

    it("THE PAGE WHOSE CALL FAILED IS ANSWERED AS BEFORE: the frame's refusal goes to its channel word for word, beside what the dock does", () => {
        const { say, went, told, carry } = dock();
        carry.from(3, "tokens", { type: REQUEST, channel: "c1", action: "open" });
        const refusal = { kind: "reply", id: 5, ok: false, source: "plugin", message: "needs-user: alice1's vault is locked. Use your passkey to unlock it, then try again." };
        say({ type: SAID });
        say({ type: MESSAGE, channel: "tokens:3:c1", payload: refusal });
        expect([went.map(read), told]).toEqual([[ROUND], [[3, { type: MESSAGE, channel: "c1", payload: refusal }]]]);
    });
});

describe("who is heard: the frame the dock made, by its window and its origin", () => {
    it("ONLY THOSE WORDS: the frame's hello, its answer on a channel, a message of another type, and one that is no object lead nowhere; then those words lead", () => {
        const { say, went } = dock({ pressed: true });
        say({ type: READY, protocol: PROTOCOL, answers: [] });
        say({ type: MESSAGE, channel: "dock", payload: { kind: "session", id: 2, user: READABLE, accounts: [READABLE] } });
        say({ type: "PSIBASE_SIGN_IN", enter: "rq-1" });
        say({ kind: SAID });
        say(SAID);
        expect(went).toEqual([]);
        say({ type: SAID });
        expect(went.map(read)).toEqual([ROUND]);
    });

    it("THE SAME WORDS FROM AN APP'S FRAME, from that frame's window under another origin, from another window at the supervisor's origin, or from no window, lead nowhere; the dock's own frame is heard after each", () => {
        const others: [string, { source?: object | null; origin?: string }][] = [
            ["an app's frame at the app's origin", { source: { postMessage: () => undefined }, origin: APP }],
            ["an app's frame that says it is the supervisor's (the browser reports the window)", { source: { postMessage: () => undefined }, origin: SUPERVISOR }],
            ["the frame's own window, reported under another origin", { origin: APP }],
            ["no window", { source: null, origin: SUPERVISOR }],
        ];
        for (const [which, from] of others) {
            const { say, went } = dock();
            say({ type: SAID, enter: "rq-1" }, from);
            expect(went, which).toEqual([]);
            say({ type: SAID });
            expect(went.map(read), which).toEqual([ROUND]);
        }
    });
});

describe("one round", () => {
    it("SAID AGAIN WHILE THE TAB IS ON ITS WAY (one failure said several times, the person's press a moment old for each): the tab is taken once, with what the first said", () => {
        const { say, went } = dock({ pressed: true });
        say({ type: SAID, enter: "rq-1" });
        say({ type: SAID, enter: "rq-2" });
        say({ type: SAID });
        expect(went.map(read)).toEqual([{ ...ROUND, enter: "rq-1" }]);
    });

    it("SHOWN AGAIN AS IT WAS WHILE LEAVING (Back, in a browser that kept the page): the person is where they were; nothing leads by itself, and their next press that fails leads again", () => {
        const { say, went, again, facts } = dock();
        say({ type: SAID });
        again.shown();
        facts.now = T0 + 30_000;
        say({ type: SAID });
        expect(went.length).toBe(1);
        facts.pressed = true;
        say({ type: SAID });
        expect(went.map(read)).toEqual([ROUND, ROUND]);
    });

});

describe("when nobody is taken anywhere", () => {
    it("NO APP IS IN FRONT in a frame the dock holds (the dock's own page): nowhere, whether or not the person pressed; and nothing is kept of it, so that with an app in front the next failure leads, pressed for or not", () => {
        const { say, went, facts } = dock({ inFront: false, pressed: true });
        say({ type: SAID, enter: "rq-1" });
        expect(went).toEqual([]);
        facts.inFront = true;
        facts.pressed = false;
        say({ type: SAID });
        expect(went.map(read)).toEqual([ROUND]);
    });

    it("NOBODY IS SIGNED IN, or the network has not said who yet: nowhere; signed in, the next failure leads", () => {
        for (const who of [null, undefined, ""]) {
            const { say, went, facts } = dock({ who, pressed: true });
            say({ type: SAID });
            expect(went, String(who)).toEqual([]);
            // (Nothing was kept of it: the next leads with no press.)
            facts.who = HASHED;
            facts.pressed = false;
            say({ type: SAID });
            expect(went.map(read), String(who)).toEqual([ROUND]);
        }
    });
});

describe("once for a place, unless the person pressed", () => {
    /** The dock led from `/@tokens/send?to=bob` at T0 in this tab; the page is loaded anew (they came back, or left the round by Back). */
    const back = (given: Partial<Facts> = {}) => {
        const keeper = tab();
        const first = dock({ keeper });
        first.say({ type: SAID });
        if (first.went.length !== 1) throw new Error("the round this test comes back from was not taken");
        return dock({ keeper, now: T0 + 60_000, ...given });
    };

    it("BACK AT THE PLACE, AND WHAT THE PAGE ASKS AS IT LOADS FAILS AGAIN: nobody pressed, and the tab stays, however often it is said", () => {
        const { say, went } = back();
        say({ type: SAID });
        say({ type: SAID, enter: "rq-1" });
        say({ type: SAID });
        expect(went).toEqual([]);
    });

    it("THE PERSON'S PRESS THERE THAT FAILS leads again, with what that failure said", () => {
        const { say, went } = back({ pressed: true });
        say({ type: SAID, enter: "rq-2" });
        expect(went.map(read)).toEqual([{ ...ROUND, enter: "rq-2" }]);
    });

    it("THE PLACE IS THE PATH AND THE QUERY, whatever follows `#`: the same place under another fragment stays; another path or another query is another place, and leads", () => {
        for (const here of ["/@tokens/send?to=bob", "/@tokens/send?to=bob#other"]) {
            const { say, went } = back({ here });
            say({ type: SAID });
            expect(went, here).toEqual([]);
        }
        for (const [here, path] of [
            ["/@tokens/send?to=carol", "/@tokens/send?to=carol"],
            ["/@tokens/history#memo", "/@tokens/history"],
        ]) {
            const { say, went } = back({ here });
            say({ type: SAID });
            expect(went.map(read), here).toEqual([{ ...ROUND, path }]);
        }
    });

    it("FOR TEN MINUTES: at the last moment of them the tab stays; a moment later the place is as any other", () => {
        const still = back({ now: T0 + LED_MS });
        still.say({ type: SAID });
        expect(still.went).toEqual([]);
        const over = back({ now: T0 + LED_MS + 1 });
        over.say({ type: SAID });
        expect(over.went.map(read)).toEqual([ROUND]);
    });

    it("WHAT THE TAB KEEPS THAT IS NO SUCH RECORD says nothing: a record of a later time than now, text that is no record, a record whose time is text", () => {
        const early = back({ now: T0 - 1 });
        early.say({ type: SAID });
        expect(early.went.map(read)).toEqual([ROUND]);
        for (const kept of ["{", JSON.stringify({ place: "/@tokens/send?to=bob", at: String(T0) })]) {
            const keeper = tab();
            keeper.setItem(LED_KEY, kept);
            const { say, went } = dock({ keeper, now: T0 + 60_000 });
            say({ type: SAID });
            expect(went.map(read), kept).toEqual([ROUND]);
        }
    });

    it("WHERE THE TAB CAN KEEP NOTHING, only a press leads: no storage, a storage that takes nothing and says nothing, one that refuses", () => {
        const nothing: Keeper = { getItem: () => null, setItem: () => undefined, removeItem: () => undefined };
        const refuses: Keeper = {
            getItem: () => null,
            setItem: () => {
                throw new Error("no room");
            },
            removeItem: () => undefined,
        };
        const unreadable: Keeper = {
            getItem: () => {
                throw new Error("not allowed");
            },
            setItem: () => undefined,
            removeItem: () => undefined,
        };
        for (const [which, keeper] of [["none", undefined], ["takes nothing", nothing], ["refuses", refuses], ["cannot be read", unreadable]] as const) {
            const { say, went, facts } = dock({ keeper });
            say({ type: SAID });
            expect(went, which).toEqual([]);
            facts.pressed = true;
            say({ type: SAID });
            expect(went.map(read), which).toEqual([ROUND]);
        }
    });
});
