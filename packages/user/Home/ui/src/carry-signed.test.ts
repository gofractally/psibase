// THE RECORD OF WHAT THIS BROWSER SENT, THROUGH THE DOCK'S ONE FRAME OF THE SUPERVISOR (carry.ts `signedHeard`,
// `signedAnswer`, `signedList`, `signedSet`, `frameUp`, and a page's `signed`; Supervisor SIGNED-LOG.md, "For Home").
// The frame's side is the test's hand: what the dock posts to it is kept, and what it says comes through `back`, in
// the envelopes the frame uses.
//   - a page's reading (`signed`) is carried as a call is, and its answer back to that page; under a supervisor that
//     has no such call the page is told so at once, and the dock's own asking of one is harmless;
//   - the question is taken only on the channel of a page of that same app, and is over at the frame's word and when
//     that channel closes;
//   - the dock's answer is the app's line, written on the channel the question came on;
//   - the list is the frame's live one, on the dock's own channel, let go of with `signed-unwatch`;
//   - a switch is a line written on the dock's own channel, and every refusal comes back as its word;
//   - a transaction this browser did not send is taken on whichever channel it comes, for who the dock is signed in as.
import { afterEach, describe, expect, it, vi } from "vitest";

import { ASK_WAIT_MS, CARRIES, MESSAGE, NOT_CARRIED, NO_SIGNED_CALL, PROTOCOL, READY, REQUEST, carrier, startCarrier } from "./carry";
import type { BackgroundAsked, BackgroundOver, SignedAsked, SignedElsewhere, SignedLine, SignedOver, SignedSaid, SignedWhy } from "./hooks";

const SESSION = 1_800_000_000_000;
const made = (more: Partial<Parameters<typeof carrier>[0]> = {}) => {
    const posted: Record<string, unknown>[] = [];
    const told: { page: number; message: { channel: string; payload: Record<string, unknown> } }[] = [];
    const dropped: string[] = [];
    const carry = carrier({
        parted: () => false,
        unpublished: () => undefined,
        post: (m) => void posted.push(m as Record<string, unknown>),
        tell: (page, message) => void told.push({ page, message: message as { channel: string; payload: Record<string, unknown> } }),
        who: () => "alice1",
        present: () => undefined,
        dismiss: () => undefined,
        serves: () => true,
        asks: () => true,
        device: () => undefined,
        dropped: (why) => void dropped.push(why),
        ...more,
    });
    const heard: (SignedAsked | SignedOver | SignedElsewhere)[] = [];
    const unheard = carry.signedHeard((event) => void heard.push(event));
    /** The page `page`, a frame the dock made for `app`, opens its channel `own`: the name the frame knows it by. */
    const opens = (page: number, app: string, own = "c1", view?: string) => {
        carry.from(page, app, { type: REQUEST, channel: own, action: "open", ...(view ? { view } : {}) });
        return `${app}:${page}:${own}`;
    };
    const says = (channel: string, payload: object) => carry.back({ type: MESSAGE, channel, payload });
    /** The frame's word on something of the dock's own: in the envelope it answers the dock's actions in. */
    const answers = (channel: string, word: { id: number; ok: boolean; why?: string; apps?: unknown }) => carry.back({ type: MESSAGE, channel, action: "reply", ...word, payload: { kind: "reply", ...word } });
    const sent = (action: string) => posted.filter((m) => m.action === action);
    return { carry, posted, told, dropped, heard, unheard, opens, says, answers, sent };
};
const asks = (app: string, ask = 1, session = SESSION) => ({ kind: "dock-signed-ask", session, ask, app });
const over = (ask = 1, session = SESSION) => ({ kind: "dock-signed-over", session, ask });
const ID = "0123456789abcdef".repeat(4);
const seen = (account = "alice1", more: object = {}) => ({ kind: "dock-signed-elsewhere", session: 7, account, id: ID, block: 379, at: 1_800_000_000_500, ...more });
const state = (session: number, user = "alice1") => ({ kind: "state", state: { user, status: session ? "live" : "starting", session } });
const turn = () => Promise.resolve().then(() => undefined);
/** What the frame of a supervisor that has the call says it answers, and one from before it. */
const WITH = ["session", "network-name", "accounts", "sign-out", "switch-intent", "seal", "user-preferences", "intro-ticket", "key-rows", "live", "signed"];
const WITHOUT = WITH.filter((one) => one !== "signed");

afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
});

describe("a page reads the record (`signed`): carried as a call is", () => {
    it("the dock says in its hello that it carries it", () => {
        expect(CARRIES).toContain("signed");
    });
    it("carried on the page's own channel as the frame knows it, with what the page library sends of it and nothing else; nothing is said back to the page", () => {
        const { carry, posted, told, opens } = made();
        const channel = opens(3, "activity");
        carry.frameUp(WITH);
        carry.from(3, "activity", { type: REQUEST, channel: "c1", action: "signed", id: 5, as: "alice1", before: 1_800_000_000_000, limit: 50, ask: true, app: "tokens", view: "tokens", terminal: true });
        carry.from(3, "activity", { type: REQUEST, channel: "c1", action: "signed", id: 6, as: "alice1", at: 1_799_999_999_000, name: "n1" });
        carry.from(3, "activity", { type: REQUEST, channel: "c1", action: "signed", id: 7, as: "alice1" });
        expect([
            posted.slice(1),
            told,
        ]).toEqual([
            [
                { type: REQUEST, channel, action: "signed", id: 5, as: "alice1", before: 1_800_000_000_000, limit: 50, ask: true },
                { type: REQUEST, channel, action: "signed", id: 6, as: "alice1", at: 1_799_999_999_000, name: "n1" },
                { type: REQUEST, channel, action: "signed", id: 7, as: "alice1" },
            ],
            [],
        ]);
    });
    it("the channel stays open: a call after it is carried on the same channel", () => {
        const { carry, posted, opens } = made();
        const channel = opens(3, "activity");
        carry.frameUp(WITH);
        carry.from(3, "activity", { type: REQUEST, channel: "c1", action: "signed", id: 7, as: "alice1" });
        carry.from(3, "activity", { type: REQUEST, channel: "c1", action: "call", id: 8, method: "rows", args: "{}" });
        expect(posted.at(-1)).toEqual({ type: REQUEST, channel, action: "call", id: 8, method: "rows", args: "{}" });
    });
    it("before the frame has come up nothing is known of what it answers: carried (it is sent when the frame is up)", () => {
        const { carry, sent, opens } = made();
        opens(3, "activity");
        carry.from(3, "activity", { type: REQUEST, channel: "c1", action: "signed", id: 5, as: "alice1" });
        expect(sent("signed")).toHaveLength(1);
    });
    it.each([
        ["no id", { id: undefined }],
        ["no account", { as: undefined }],
        ["a start that is text", { before: "0" }],
        ["a limit that is text", { limit: "all" }],
        ["a moment that is text", { at: "1" }],
        ["a name that is a number", { name: 7 }],
        ["an `ask` that is not the word true", { ask: "yes" }],
        ["an `ask` that is false", { ask: false }],
    ])("what is no such request (%s) is not carried, as the frame would not take it", (_name, wrong) => {
        const { carry, sent, told, opens } = made();
        opens(3, "activity");
        carry.from(3, "activity", { type: REQUEST, channel: "c1", action: "signed", id: 5, as: "alice1", ...wrong });
        expect([sent("signed"), told]).toEqual([[], []]);
    });
    it("the frame's answer goes to the page that asked, on the page's own name for the channel, as it came: the rows, the word that the person is being asked, a refusal", () => {
        const { told, opens, says } = made();
        const channel = opens(3, "activity");
        const rows = { kind: "signed", id: 5, ok: true, rows: [{ at: 1, name: "n1" }], more: false };
        const asking = { kind: "signed", id: 6, asking: true };
        const refused = { kind: "signed", id: 6, ok: false, code: "no-leave", message: "the person has not let this app read it" };
        for (const payload of [rows, asking, refused]) says(channel, payload);
        expect(told).toEqual([rows, asking, refused].map((payload) => ({ page: 3, message: { type: MESSAGE, channel: "c1", payload } })));
    });
    it("on a channel the page never opened: the page is answered at once that there is none, in that answer's own shape, and nothing reaches the frame", () => {
        const { carry, posted, told } = made();
        carry.from(3, "activity", { type: REQUEST, channel: "c9", action: "signed", id: 5, as: "alice1" });
        expect(posted).toEqual([]);
        expect(told).toEqual([{ page: 3, message: { type: MESSAGE, channel: "c9", payload: { kind: "signed", id: 5, ok: false, code: "unavailable", message: NOT_CARRIED } } }]);
    });
    it("while the dock carries for no page: the same answer, and nothing reaches the frame, not even the opening of that page's channel", () => {
        const { carry, posted, told } = made({ parted: () => true });
        carry.from(3, "activity", { type: REQUEST, channel: "c1", action: "open" });
        carry.from(3, "activity", { type: REQUEST, channel: "c1", action: "signed", id: 5, as: "alice1" });
        expect(posted).toEqual([]);
        expect(told.map((one) => one.message.payload)).toEqual([{ kind: "signed", id: 5, ok: false, code: "unavailable", message: NOT_CARRIED }]);
    });
    it("a page the dock does not speak for is told nothing, and nothing is carried", () => {
        const { carry, posted, told } = made({ serves: () => false });
        carry.from(3, "activity", { type: REQUEST, channel: "c1", action: "open" });
        carry.from(3, "activity", { type: REQUEST, channel: "c1", action: "signed", id: 5, as: "alice1" });
        expect([posted, told]).toEqual([[], []]);
    });
});

describe("UNDER A SUPERVISOR THAT DOES NOT HAVE THE CALL YET: harmless", () => {
    it("its frame's hello names no `signed`: a page's reading is not sent to it, and the page is told at once that this supervisor has no such call", () => {
        const { carry, sent, told, opens } = made();
        opens(3, "activity");
        carry.frameUp(WITHOUT);
        carry.from(3, "activity", { type: REQUEST, channel: "c1", action: "signed", id: 5, as: "alice1", limit: 50 });
        expect(sent("signed")).toEqual([]);
        expect(told).toEqual([{ page: 3, message: { type: MESSAGE, channel: "c1", payload: { kind: "signed", id: 5, ok: false, code: "unavailable", message: NO_SIGNED_CALL } } }]);
    });
    it.each([
        ["a hello with no list of what it answers", undefined],
        ["a list that is none", "signed"],
        ["a list whose one entry is itself a list that names it", [["signed"]]],
    ])("%s names no `signed` either", (_name, answers) => {
        const { carry, sent, told, opens } = made();
        opens(3, "activity");
        carry.frameUp(answers);
        carry.from(3, "activity", { type: REQUEST, channel: "c1", action: "signed", id: 5, as: "alice1" });
        expect([sent("signed"), told.map((one) => one.message.payload.message)]).toEqual([[], [NO_SIGNED_CALL]]);
    });
    it("the page's other requests are carried as before, and its channel stays open", () => {
        const { carry, posted, told, opens, says } = made();
        const channel = opens(3, "activity");
        carry.frameUp(WITHOUT);
        carry.from(3, "activity", { type: REQUEST, channel: "c1", action: "signed", id: 5, as: "alice1" });
        carry.from(3, "activity", { type: REQUEST, channel: "c1", action: "call", id: 6, method: "rows", args: "{}" });
        expect(posted.slice(1)).toEqual([{ type: REQUEST, channel, action: "call", id: 6, method: "rows", args: "{}" }]);
        says(channel, { kind: "reply", id: 6, ok: true, json: "[]" });
        expect(told.map((one) => one.message.payload.id)).toEqual([5, 6]);
    });
    it("the dock's own list is asked of a frame that says nothing of it: no timer waits, nothing is handed on, and letting go of it throws nothing", () => {
        vi.useFakeTimers();
        const { carry, sent } = made();
        carry.frameUp(WITHOUT);
        const said: unknown[] = [];
        const stop = carry.signedList((now) => void said.push(now));
        const timers = vi.getTimerCount();
        vi.advanceTimersByTime(10 * 60_000);
        expect([timers, said, sent("signed-list").length]).toEqual([0, [], 1]);
        stop();
        expect(sent("signed-unwatch")).toHaveLength(1);
    });
    it("a switch nobody answers is `no-answer` once the dock's wait is over: nothing hangs", async () => {
        vi.useFakeTimers();
        const { carry } = made();
        carry.frameUp(WITHOUT);
        let word: SignedSaid | undefined;
        void carry.signedSet("activity", false, 0).then((said) => void (word = said));
        await vi.advanceTimersByTimeAsync(ASK_WAIT_MS);
        expect(word).toEqual({ ok: false, why: "no-answer" });
    });
    it("what else the frame says is heard as before: background transactions, and who the dock is entered as", () => {
        const users: string[] = [];
        const { carry, opens, says } = made({ device: (user) => void users.push(user) });
        carry.frameUp(WITHOUT);
        const heard: (BackgroundAsked | BackgroundOver | { kind: string })[] = [];
        carry.backgroundHeard((event) => void heard.push(event));
        says(opens(3, "exchange"), { kind: "dock-background-ask", session: 4, ask: 1, app: "exchange", reason: "Cancel your orders when they expire" });
        carry.askDevice();
        says("dock", { kind: "session", id: 2, user: "alice1", accounts: ["alice1"] });
        expect([heard.map((one) => one.kind), users]).toEqual([["dock-background-ask"], ["alice1"]]);
    });
    it("THE FRAME'S HELLO IS HEARD WHERE THE FRAME IS MADE: after it, a page's reading is answered by what that hello named", () => {
        // (The page's own document and window, as far as the frame's making touches them.)
        const frame = { id: "", dataset: {} as Record<string, string>, src: "", hidden: false, title: "", contentWindow: { postMessage: vi.fn() } };
        const listeners: ((event: object) => void)[] = [];
        vi.stubGlobal("document", { createElement: () => frame, body: { append: () => undefined } });
        vi.stubGlobal("window", { addEventListener: (_type: string, hear: (event: object) => void) => void listeners.push(hear) });
        const told: { payload: Record<string, unknown> }[] = [];
        const start = (answers: unknown) => {
            listeners.length = 0;
            told.length = 0;
            frame.contentWindow.postMessage.mockClear();
            const carry = startCarrier("https://supervisor.example", { parted: () => false, unpublished: () => undefined, tell: (_page, message) => void told.push(message as { payload: Record<string, unknown> }), who: () => "alice1", present: () => undefined, dismiss: () => undefined, serves: () => true, asks: () => true, device: () => undefined });
            for (const hear of listeners) hear({ source: frame.contentWindow, origin: "https://supervisor.example", data: { type: READY, protocol: PROTOCOL, answers } });
            carry.from(3, "activity", { type: REQUEST, channel: "c1", action: "open" });
            carry.from(3, "activity", { type: REQUEST, channel: "c1", action: "signed", id: 5, as: "alice1" });
            return frame.contentWindow.postMessage.mock.calls.map((call) => (call[0] as { action: string }).action);
        };
        expect([start(WITH), told]).toEqual([["open", "signed"], []]);
        expect([start(WITHOUT), told.map((one) => one.payload)]).toEqual([["open"], [{ kind: "signed", id: 5, ok: false, code: "unavailable", message: NO_SIGNED_CALL }]]);
    });
});

describe("the question whether an app may read the record: taken only on a channel of a page of that same app", () => {
    it("on its own page's channel: whoever hears is told it as the frame said it, and no page is told anything", () => {
        const { heard, told, dropped, opens, says } = made();
        says(opens(3, "activity"), asks("activity"));
        expect(heard).toEqual([{ kind: "dock-signed-ask", session: SESSION, ask: 1, app: "activity" }]);
        expect([told, dropped]).toEqual([[], []]);
    });
    it("naming another app than the page's: dropped, said in the log, and nobody hears of it", () => {
        const { heard, dropped, opens, says } = made();
        says(opens(3, "activity"), asks("tokens"));
        expect(heard).toEqual([]);
        expect(dropped).toEqual(["a question about reading the record of what was sent, for tokens, came on a page of activity, and was dropped"]);
    });
    it.each([
        ["the dock's own channel", "dock"],
        ["the dock's channel to that app's plugin", "dock/activity"],
        ["a channel nobody opened", "activity:9:c1"],
    ])("on %s: dropped and said in the log", (_name, channel) => {
        const { carry, heard, dropped, says } = made();
        // (The dock's channel to the app's plugin is open.)
        carry.listen("activity");
        says(channel, asks("activity"));
        expect([heard, dropped]).toEqual([[], ["a question about reading the record of what was sent, for activity, came on a channel that is no page's of an app, and was dropped"]]);
    });
    it("on a channel of the terminal page, which names the app its channel speaks for: dropped, whichever app it names", () => {
        const { heard, dropped, opens, says } = made();
        const channel = opens(5, "cli", "t1", "activity");
        says(channel, asks("cli"));
        says(channel, asks("activity", 2));
        expect([heard, dropped.length]).toEqual([[], 2]);
    });
    it.each([
        ["a number that is none", { ask: 1.5 }],
        ["an app that is no account's name", { app: "Activity" }],
        ["no number of the frame", { session: undefined }],
    ])("not in its shape (%s): dropped whole and said in the log", (_name, wrong) => {
        const { heard, dropped, opens, says } = made();
        says(opens(3, "activity"), { ...asks("activity"), ...wrong });
        expect(heard).toEqual([]);
        expect(dropped).toEqual(["a question about reading the record of what was sent that is not in its shape was dropped"]);
    });
    it("said a second time: the question that is up, and nobody is told twice", () => {
        const { heard, opens, says } = made();
        const channel = opens(3, "activity");
        says(channel, asks("activity"));
        says(channel, asks("activity"));
        expect(heard).toHaveLength(1);
    });
    it("whoever no longer hears is not told", () => {
        const { heard, unheard, opens, says } = made();
        unheard();
        says(opens(3, "activity"), asks("activity"));
        expect(heard).toEqual([]);
    });
    it("it is not a question about background transactions: whoever hears those is told nothing", () => {
        const { carry, opens, says } = made();
        const others: unknown[] = [];
        carry.backgroundHeard((event) => void others.push(event));
        const channel = opens(3, "activity");
        says(channel, asks("activity"));
        says(channel, over());
        says("dock", seen());
        expect(others).toEqual([]);
    });
});

describe("the question is over", () => {
    it("at the frame's word, on the channel it came on; said on another channel, or of a question that is not up, it takes nothing down", () => {
        const { heard, opens, says } = made();
        const activity = opens(3, "activity");
        const chat = opens(4, "chat");
        says(activity, asks("activity"));
        says(chat, over());
        says("dock", over());
        says(activity, over(2));
        says(activity, over(1, SESSION + 1));
        expect(heard).toHaveLength(1);
        says(activity, over());
        expect(heard.slice(1)).toEqual([{ kind: "dock-signed-over", session: SESSION, ask: 1 }]);
        // (Said again: it is not up any more.)
        says(activity, over());
        expect(heard).toHaveLength(2);
    });
    it("when its page is gone: said here in the frame's place, for each question of that page and for no other page's", () => {
        const { carry, heard, opens, says } = made();
        says(opens(3, "activity"), asks("activity", 1));
        says(opens(4, "explorer"), asks("explorer", 2));
        carry.gone(3);
        expect(heard.slice(2)).toEqual([{ kind: "dock-signed-over", session: SESSION, ask: 1 }]);
    });
    it("when the page itself closes the channel it came on", () => {
        const { carry, heard, opens, says } = made();
        says(opens(3, "activity"), asks("activity"));
        carry.from(3, "activity", { type: REQUEST, channel: "c1", action: "close" });
        expect(heard.slice(1)).toEqual([{ kind: "dock-signed-over", session: SESSION, ask: 1 }]);
    });
    it("NOT when the host of its channel says its state, whatever number that host has: the question is the frame's, and its number is the frame's own", () => {
        const { heard, opens, says } = made();
        const channel = opens(3, "activity");
        says(channel, state(4));
        says(channel, asks("activity"));
        says(channel, state(4));
        says(channel, state(0));
        says(channel, state(5));
        expect(heard).toHaveLength(1);
    });
});

describe("the person's answer is the app's line, written on the channel the question came on", () => {
    it('"allow": `signed-allow` on that page\'s channel, for the app the dock made that channel for, with the question the person answered (the same app, and how long it was in view), and an id no page\'s library uses', async () => {
        const { carry, posted, opens, says, answers } = made();
        const channel = opens(3, "activity");
        says(channel, asks("activity", 7));
        const before = posted.length;
        const said = carry.signedAnswer({ session: SESSION, ask: 7 }, "allow", 1234);
        expect(posted.slice(before)).toEqual([{ type: REQUEST, channel, id: posted[before].id, action: "signed-allow", app: "activity", asked: { app: "activity", shown_ms: 1234 } }]);
        expect(posted[before].id as number).toBeLessThan(0);
        answers(channel, { id: posted[before].id as number, ok: true });
        expect(await said).toEqual({ ok: true });
    });
    it('"deny" ("Not now", and closed with nothing pressed): `signed-deny` on that page\'s channel, with the app and nothing of a question', async () => {
        const { carry, posted, opens, says, answers } = made();
        const channel = opens(3, "activity");
        says(channel, asks("activity", 7));
        const before = posted.length;
        const said = carry.signedAnswer({ session: SESSION, ask: 7 }, "deny", 400);
        expect(posted.slice(before)).toEqual([{ type: REQUEST, channel, id: posted[before].id, action: "signed-deny", app: "activity" }]);
        answers(channel, { id: posted[before].id as number, ok: true });
        expect(await said).toEqual({ ok: true });
    });
    it("two questions of two apps' pages: each answer goes on its own question's channel, for that channel's app, each with an id of its own", () => {
        const { carry, opens, says, sent } = made();
        const activity = opens(3, "activity");
        const explorer = opens(4, "explorer");
        says(activity, asks("activity", 1));
        says(explorer, asks("explorer", 2));
        void carry.signedAnswer({ session: SESSION, ask: 2 }, "allow", 1500);
        void carry.signedAnswer({ session: SESSION, ask: 1 }, "allow", 1600);
        expect(sent("signed-allow").map((m) => [m.channel, m.app, (m.asked as { app: string }).app])).toEqual([
            [explorer, "explorer", "explorer"],
            [activity, "activity", "activity"],
        ]);
        expect(new Set(sent("signed-allow").map((m) => m.id)).size).toBe(2);
    });
    it("the frame's word on it is the dock's: the page is not told it, while the page's own replies still reach the page", async () => {
        const { carry, posted, told, opens, says, answers } = made();
        const channel = opens(3, "activity");
        says(channel, asks("activity"));
        const said = carry.signedAnswer({ session: SESSION, ask: 1 }, "allow", 1500);
        const id = posted.at(-1)!.id as number;
        says(channel, { kind: "reply", id: 1, ok: true, json: "true" });
        expect(told.map((one) => [one.page, one.message.channel, one.message.payload.id])).toEqual([[3, "c1", 1]]);
        answers(channel, { id, ok: true });
        expect(await said).toEqual({ ok: true });
        expect(told).toHaveLength(1);
    });
    it("a word with that id on another channel is not the dock's answer", async () => {
        vi.useFakeTimers();
        const { carry, posted, opens, says, answers } = made();
        const channel = opens(3, "activity");
        const other = opens(4, "chat");
        says(channel, asks("activity"));
        let word: SignedSaid | undefined;
        void carry.signedAnswer({ session: SESSION, ask: 1 }, "allow", 1500).then((said) => void (word = said));
        answers(other, { id: posted.at(-1)!.id as number, ok: true });
        await turn();
        expect(word).toBeUndefined();
    });
    it.each(["not-the-dock", "not-signed-in", "not-this-app", "not-a-line", "too-soon", "not-asked", "unavailable"] as const)("refused (%s): the dock is answered that word", async (why) => {
        const { carry, posted, opens, says, answers } = made();
        const channel = opens(3, "activity");
        says(channel, asks("activity"));
        const said = carry.signedAnswer({ session: SESSION, ask: 1 }, "allow", 1500);
        answers(channel, { id: posted.at(-1)!.id as number, ok: false, why });
        expect(await said).toEqual({ ok: false, why });
    });
    it("refused in a word the dock does not know: `refused`; a word that is neither a yes nor a no: `no-answer`", async () => {
        const { carry, posted, opens, says, answers } = made();
        const channel = opens(3, "activity");
        says(channel, asks("activity"));
        const one = carry.signedAnswer({ session: SESSION, ask: 1 }, "allow", 1500);
        answers(channel, { id: posted.at(-1)!.id as number, ok: false, why: "something-new" });
        const two = carry.signedAnswer({ session: SESSION, ask: 1 }, "allow", 1500);
        says(channel, { kind: "reply", id: posted.at(-1)!.id as number });
        expect([await one, await two]).toEqual([
            { ok: false, why: "refused" },
            { ok: false, why: "no-answer" },
        ]);
    });
    it("refused as too soon: the question is still up, and is answered again on the same channel", async () => {
        const { carry, posted, opens, says, answers, sent } = made();
        const channel = opens(3, "activity");
        says(channel, asks("activity"));
        const first = carry.signedAnswer({ session: SESSION, ask: 1 }, "allow", 900);
        answers(channel, { id: posted.at(-1)!.id as number, ok: false, why: "too-soon" });
        await first;
        void carry.signedAnswer({ session: SESSION, ask: 1 }, "allow", 1300);
        expect(sent("signed-allow").map((m) => [m.channel, (m.asked as { shown_ms: number }).shown_ms])).toEqual([
            [channel, 900],
            [channel, 1300],
        ]);
        expect(new Set(sent("signed-allow").map((m) => m.id)).size).toBe(2);
    });
    it("a line the frame wrote: that question is up no longer, and a second answer to it sends nothing", async () => {
        const { carry, posted, opens, says, answers, sent } = made();
        const channel = opens(3, "activity");
        says(channel, asks("activity"));
        const first = carry.signedAnswer({ session: SESSION, ask: 1 }, "deny", 2000);
        answers(channel, { id: posted.at(-1)!.id as number, ok: true });
        await first;
        expect(await carry.signedAnswer({ session: SESSION, ask: 1 }, "allow", 3000)).toEqual({ ok: false, why: "not-a-page" });
        expect([sent("signed-deny").length, sent("signed-allow").length]).toEqual([1, 0]);
    });
    it("THE FRAME SAYS THE QUESTION IS OVER BEFORE ITS WORD ON THE LINE COMES (it does, when the line is written): the word is still the dock's, and the page is told neither", async () => {
        const { carry, posted, told, heard, opens, says, answers } = made();
        const channel = opens(3, "activity");
        says(channel, asks("activity"));
        const said = carry.signedAnswer({ session: SESSION, ask: 1 }, "allow", 1500);
        const id = posted.at(-1)!.id as number;
        says(channel, over());
        answers(channel, { id, ok: true });
        expect(await said).toEqual({ ok: true });
        expect([heard.map((one) => one.kind), told]).toEqual([["dock-signed-ask", "dock-signed-over"], []]);
    });
    it.each([
        ["a question that was never asked", (c: ReturnType<typeof made>) => void c],
        ["one that is over", (c: ReturnType<typeof made>) => void (c.says(c.opens(3, "activity"), asks("activity")), c.says("activity:3:c1", over()))],
        ["one whose page is gone", (c: ReturnType<typeof made>) => void (c.says(c.opens(3, "activity"), asks("activity")), c.carry.gone(3))],
        ["one of another frame's number", (c: ReturnType<typeof made>) => void c.says(c.opens(3, "activity"), asks("activity", 1, SESSION + 1))],
    ])("%s: answered `not-a-page`, and nothing is sent to the frame", async (_name, before) => {
        const c = made();
        before(c);
        const said = c.carry.signedAnswer({ session: SESSION, ask: 1 }, "allow", 1500);
        expect(c.posted.filter((m) => m.action !== "open" && m.action !== "close")).toEqual([]);
        expect(await said).toEqual({ ok: false, why: "not-a-page" });
    });
    it("no word comes: `no-answer`, once the dock's wait for an answer is over, and a word that comes after it is nobody's", async () => {
        vi.useFakeTimers();
        const { carry, posted, told, opens, says, answers } = made();
        const channel = opens(3, "activity");
        says(channel, asks("activity"));
        let word: SignedSaid | undefined;
        void carry.signedAnswer({ session: SESSION, ask: 1 }, "allow", 1500).then((said) => void (word = said));
        const id = posted.at(-1)!.id as number;
        await vi.advanceTimersByTimeAsync(ASK_WAIT_MS - 1);
        expect(word).toBeUndefined();
        await vi.advanceTimersByTimeAsync(1);
        expect(word).toEqual({ ok: false, why: "no-answer" });
        // (Late: not the dock's any more. It goes where every reply on a page's channel goes.)
        answers(channel, { id, ok: true });
        expect(told).toHaveLength(1);
    });
    it("an answer about background transactions and one about the record, on one page's channel: each is answered by the word with its own id", async () => {
        const { carry, opens, says, answers, sent } = made();
        const channel = opens(3, "activity");
        says(channel, asks("activity", 1));
        says(channel, { kind: "dock-background-ask", session: 4, ask: 1, app: "activity", reason: "Read what you sent while you are away" });
        const line = carry.signedAnswer({ session: SESSION, ask: 1 }, "allow", 1500);
        const background = carry.backgroundAnswer({ session: 4, ask: 1 }, "not-now", 1500);
        const [lineId, backgroundId] = [sent("signed-allow")[0].id as number, sent("background-answer")[0].id as number];
        expect(lineId).not.toBe(backgroundId);
        answers(channel, { id: backgroundId, ok: false, why: "not-a-page" });
        answers(channel, { id: lineId, ok: true });
        expect([await line, await background]).toEqual([{ ok: true }, { ok: false, why: "not-a-page" }]);
    });
});

describe("the switches: the frame's live list, on the dock's own channel", () => {
    const lines = (...apps: [string, boolean][]) => apps.map(([app, allowed], i) => ({ app, allowed, at: i + 1 }));
    const listed = (c: ReturnType<typeof made>) => {
        const said: ({ ok: true; apps: SignedLine[] } | { ok: false; why: SignedWhy })[] = [];
        const stop = c.carry.signedList((now) => void said.push(now));
        return { said, stop, id: c.sent("signed-list").at(-1)?.id as number };
    };
    it("opened: the dock's channel is opened once and the list is asked for, live; each answer with its id is handed on, the first and every later one", () => {
        const c = made();
        const { said, id } = listed(c);
        expect(c.posted).toEqual([
            { type: REQUEST, channel: "dock", action: "open" },
            { type: REQUEST, channel: "dock", action: "signed-list", id, live: true },
        ]);
        c.answers("dock", { id, ok: true, apps: lines(["activity", false]) });
        c.answers("dock", { id, ok: true, apps: lines(["activity", true], ["explorer", true]) });
        expect(said).toEqual([
            { ok: true, apps: [{ app: "activity", allowed: false, at: 1 }] },
            {
                ok: true,
                apps: [
                    { app: "activity", allowed: true, at: 1 },
                    { app: "explorer", allowed: true, at: 2 },
                ],
            },
        ]);
        // (Nothing was asked a second time: the later list came by itself.)
        expect(c.sent("signed-list")).toHaveLength(1);
    });
    it("nobody asked: the empty list", () => {
        const c = made();
        const { said, id } = listed(c);
        c.answers("dock", { id, ok: true, apps: [] });
        expect(said).toEqual([{ ok: true, apps: [] }]);
    });
    it("let go of: the frame is told with the list's own id, and what it says of that list afterwards is handed to nobody", () => {
        const c = made();
        const { said, stop, id } = listed(c);
        stop();
        expect(c.sent("signed-unwatch")).toEqual([{ type: REQUEST, channel: "dock", action: "signed-unwatch", id }]);
        c.answers("dock", { id, ok: true, apps: lines(["activity", true]) });
        expect(said).toEqual([]);
        // (Let go of twice: the frame is told once.)
        stop();
        expect(c.sent("signed-unwatch")).toHaveLength(1);
    });
    it("another list opened ends the one before, as the frame keeps one: the first is handed nothing more, and its stop tells the frame nothing", () => {
        const c = made();
        const first = listed(c);
        const second = listed(c);
        c.answers("dock", { id: first.id, ok: true, apps: lines(["activity", true]) });
        c.answers("dock", { id: second.id, ok: true, apps: lines(["explorer", true]) });
        expect([first.said, second.said.length]).toEqual([[], 1]);
        first.stop();
        expect(c.sent("signed-unwatch")).toEqual([]);
    });
    it("it is its own list beside the list of the background switches: each is handed the answers with its own id, in its own shape", () => {
        const c = made();
        const mine = listed(c);
        const others: unknown[] = [];
        c.carry.backgroundList((now) => void others.push(now));
        const otherId = c.sent("background-list")[0].id as number;
        expect(otherId).not.toBe(mine.id);
        c.answers("dock", { id: otherId, ok: true, apps: [{ app: "mail", on: true, reason: "Fetch new mail", at: 1 }] });
        c.answers("dock", { id: mine.id, ok: true, apps: lines(["activity", true]) });
        expect([mine.said, others]).toEqual([[{ ok: true, apps: [{ app: "activity", allowed: true, at: 1 }] }], [{ ok: true, apps: [{ app: "mail", on: true, reason: "Fetch new mail", at: 1 }] }]]);
    });
    it("a reply with the list's id on a PAGE'S channel is that page's (its library counts its ids from one as well): the list is handed nothing of it", () => {
        const c = made();
        const { said, id } = listed(c);
        const channel = c.opens(3, "activity");
        const reply = { kind: "reply", id, ok: true, apps: lines(["activity", true]), json: "true" };
        c.says(channel, reply);
        expect([said, c.told]).toEqual([[], [{ page: 3, message: { type: MESSAGE, channel: "c1", payload: reply } }]]);
    });
    it.each(["not-the-dock", "not-signed-in", "unavailable"] as const)("refused (%s): handed on as that word", (why) => {
        const c = made();
        const { said, id } = listed(c);
        c.answers("dock", { id, ok: false, why });
        expect(said).toEqual([{ ok: false, why }]);
    });
    it("refused in a word the dock does not know: handed on as `refused`, and nothing of the word", () => {
        const c = made();
        const { said, id } = listed(c);
        c.answers("dock", { id, ok: false, why: "quota-exceeded" });
        expect(said).toEqual([{ ok: false, why: "refused" }]);
    });
    it.each([
        ["no list", { apps: "none" }],
        ["a line that is not a line", { apps: [{ app: "activity", allowed: "yes", at: 1 }] }],
        ["an app listed twice", { apps: [...lines(["activity", true]), ...lines(["activity", false])] }],
        ["an app that is no account's name", { apps: [{ app: "../x", allowed: true, at: 1 }] }],
    ])("what came is %s: no switch is shown on a guess (`no-answer`)", (_name, wrong) => {
        const c = made();
        const { said, id } = listed(c);
        c.answers("dock", { id, ok: true, ...wrong });
        expect(said).toEqual([{ ok: false, why: "no-answer" }]);
    });
    it.each([
        ["nobody is signed in", { who: () => null }],
        ["this device's supervisor is not entered as the dock's account", { parted: () => true }],
    ])("%s: nothing is asked of the frame, and the list is told so once this call has returned; stopped before that, it is told nothing", async (_name, how) => {
        const c = made(how);
        const { said } = listed(c);
        expect([c.posted, said]).toEqual([[], []]);
        await turn();
        expect(said).toEqual([{ ok: false, why: "not-signed-in" }]);
        const stopped = listed(c);
        stopped.stop();
        await turn();
        expect([stopped.said, c.posted]).toEqual([[], []]);
    });
    it("NOTHING RUNS ON A CLOCK: opening the list sets no timer, and none asks for it again", () => {
        vi.useFakeTimers();
        const c = made();
        listed(c);
        const timers = vi.getTimerCount();
        vi.advanceTimersByTime(10 * 60_000);
        expect([timers, c.sent("signed-list").length]).toEqual([0, 1]);
    });
});

describe("a switch is a line written on the dock's own channel", () => {
    it("on: `signed-allow`, with the app and the question the person answered (the same app, and how long its row was in view); taken: yes", async () => {
        const { carry, posted, answers } = made();
        const said = carry.signedSet("activity", true, 2100);
        expect(posted).toEqual([
            { type: REQUEST, channel: "dock", action: "open" },
            { type: REQUEST, channel: "dock", id: posted[1].id, action: "signed-allow", app: "activity", asked: { app: "activity", shown_ms: 2100 } },
        ]);
        expect(posted[1].id as number).toBeGreaterThan(0);
        answers("dock", { id: posted[1].id as number, ok: true });
        expect(await said).toEqual({ ok: true });
    });
    it("off: `signed-deny`, with the app and nothing of a question", () => {
        const { carry, posted } = made();
        void carry.signedSet("activity", false, 2100);
        expect(posted[1]).toEqual({ type: REQUEST, channel: "dock", id: posted[1].id, action: "signed-deny", app: "activity" });
    });
    it.each(["not-the-dock", "not-signed-in", "not-this-app", "not-a-line", "too-soon", "not-asked", "unavailable"] as const)("refused (%s): answered that word", async (why) => {
        const { carry, posted, answers } = made();
        const said = carry.signedSet("activity", true, 2100);
        answers("dock", { id: posted.at(-1)!.id as number, ok: false, why });
        expect(await said).toEqual({ ok: false, why });
    });
    it("two at once: each is answered by the word with its own id", async () => {
        const { carry, posted, answers } = made();
        const one = carry.signedSet("activity", true, 2100);
        const two = carry.signedSet("explorer", false, 0);
        const [first, second] = [posted[1].id as number, posted[2].id as number];
        answers("dock", { id: second, ok: false, why: "not-asked" });
        answers("dock", { id: first, ok: true });
        expect([await one, await two]).toEqual([{ ok: true }, { ok: false, why: "not-asked" }]);
    });
    it("no word comes: `no-answer`, once the dock's wait is over (20 s), and not before", async () => {
        vi.useFakeTimers();
        const { carry } = made();
        let word: SignedSaid | undefined;
        void carry.signedSet("activity", true, 2100).then((said) => void (word = said));
        expect(ASK_WAIT_MS).toBe(20_000);
        await vi.advanceTimersByTimeAsync(ASK_WAIT_MS - 1);
        expect(word).toBeUndefined();
        await vi.advanceTimersByTimeAsync(1);
        expect(word).toEqual({ ok: false, why: "no-answer" });
    });
    it.each([
        ["nobody is signed in", { who: () => null }],
        ["this device's supervisor is not entered as the dock's account", { parted: () => true }],
    ])("%s: `not-signed-in`, and nothing is sent", async (_name, how) => {
        const { carry, posted } = made(how);
        expect(await carry.signedSet("activity", true, 2100)).toEqual({ ok: false, why: "not-signed-in" });
        expect(posted).toEqual([]);
    });
    it("the word on a switch about background transactions is not taken for this one, nor this one's for that", async () => {
        const { carry, sent, answers } = made();
        const line = carry.signedSet("activity", false, 0);
        const background = carry.backgroundSet("mail", true);
        answers("dock", { id: sent("background-set")[0].id as number, ok: false, why: "not-asked" });
        answers("dock", { id: sent("signed-deny")[0].id as number, ok: true });
        expect([await line, await background]).toEqual([{ ok: true }, { ok: false, why: "not-asked" }]);
    });
});

describe("a transaction applied as the account that this browser did not send: taken on whichever channel it comes", () => {
    it.each([
        ["the channel of an app's page", "activity:3:c1"],
        ["the channel of another app's page", "chat:4:c1"],
        ["the dock's channel to a plugin", "dock/appstore"],
        ["the dock's own channel", "dock"],
        ["a channel the dock has closed since", "activity:9:gone"],
    ])("on %s: whoever hears is told it as the frame said it, and no page is told", (_name, channel) => {
        const { carry, heard, told, dropped, opens, says } = made();
        opens(3, "activity");
        opens(4, "chat");
        carry.listen("appstore");
        says(channel, seen());
        expect(heard).toEqual([{ kind: "dock-signed-elsewhere", session: 7, account: "alice1", id: ID, block: 379, at: 1_800_000_000_500 }]);
        expect([told, dropped]).toEqual([[], []]);
    });
    it("ONLY FOR WHO THE DOCK IS SIGNED IN AS: one that names another account is dropped and said in the log", () => {
        const { heard, dropped, says } = made();
        says("dock", seen("bob22"));
        expect(heard).toEqual([]);
        expect(dropped).toEqual(["a notice of a transaction applied as bob22, who is not who Home is signed in as, was dropped"]);
    });
    it("nobody is signed in: dropped", () => {
        const { heard, dropped, says } = made({ who: () => null });
        says("dock", seen());
        expect([heard, dropped.length]).toEqual([[], 1]);
    });
    it.each([
        ["an id that is no transaction's", { id: "abc" }],
        ["no block", { block: undefined }],
        ["no moment", { at: "now" }],
        ["no number of its host", { session: undefined }],
        ["an account that is no account's name", { account: "Alice 1" }],
    ])("not in its shape (%s): dropped and said in the log", (_name, wrong) => {
        const { heard, dropped, says } = made();
        says("dock", seen("alice1", wrong));
        expect(heard).toEqual([]);
        expect(dropped).toEqual(["a notice of a transaction that this browser did not send, which is not in its shape, was dropped"]);
    });
});
