// THE RECORD OF WHAT THIS BROWSER SENT, THROUGH THE DOCK'S ONE FRAME OF THE SUPERVISOR (carry.ts `signedHeard`,
// `signedAnswer`, `signedList`, `signedSet`, `frameUp`, and a page's `signed`; Supervisor SIGNED-LOG.md, "For Home").
// The frame's side is the test's hand: what the dock posts to it is kept, and what it says comes through `back`, in
// the envelopes the frame uses. The frame has come up and named what it answers (`WITH`), but where a test says not.
//   - a page's reading (`signed`) is carried as a call is, and its answer back to that page; under a supervisor that
//     has no such call the page is told so at once, and the dock's own asking of one is harmless;
//   - the question is taken only on the channel of a page of that same app, and is over at the frame's word and when
//     that channel closes;
//   - the dock's answer is the app's line, written on the channel the question came on;
//   - the list is the frame's live one, on the dock's own channel, let go of with `signed-unwatch`;
//   - a switch is a line written on the dock's own channel, and every refusal comes back as its word;
//   - a transaction this browser did not send is taken on whichever channel it comes, for an account the dock is
//     entered as (who it is signed in as, of whatever length the chain takes; in a role, the role's account too), with
//     its row's place in the record;
//   - what the frame's hello does not name is not sent to it;
//   - what the person was not told of is asked once (`signed-missed`), and what they were shown is said
//     (`signed-told`), both on the dock's own channel.
import { readFileSync, readdirSync } from "node:fs";
import { afterEach, describe, expect, it, vi } from "vitest";

import { ASK_WAIT_MS, CARRIES, MESSAGE, NOT_CARRIED, NO_SIGNED_CALL, PROTOCOL, READY, REQUEST, carrier, startCarrier } from "./carry";
import type { BackgroundAsked, BackgroundOver, SignedAsked, SignedElsewhere, SignedLine, SignedMissed, SignedOver, SignedSaid, SignedWhy } from "./hooks";
import { signedNotices } from "./signed-core";

const SESSION = 1_800_000_000_000;
/** What the frame of a supervisor that has all of it says it answers; one from before any of it; and one that has each half alone. */
const WITH = ["session", "network-name", "accounts", "sign-out", "switch-intent", "seal", "user-preferences", "intro-ticket", "key-rows", "live", "signed", "signed-elsewhere"];
const WITHOUT = WITH.filter((one) => one !== "signed" && one !== "signed-elsewhere");
const NO_LEAVE = WITH.filter((one) => one !== "signed");
const NO_NOTICE = WITH.filter((one) => one !== "signed-elsewhere");
/** The frame has not come up yet. */
const NOT_UP = Symbol("not up");
const made = (more: Partial<Parameters<typeof carrier>[0]> = {}, hello: unknown = WITH) => {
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
    if (hello !== NOT_UP) carry.frameUp(hello);
    const heard: (SignedAsked | SignedOver | SignedElsewhere)[] = [];
    const unheard = carry.signedHeard((event) => void heard.push(event));
    /** The page `page`, a frame the dock made for `app`, opens its channel `own`: the name the frame knows it by. */
    const opens = (page: number, app: string, own = "c1", view?: string) => {
        carry.from(page, app, { type: REQUEST, channel: own, action: "open", ...(view ? { view } : {}) });
        return `${app}:${page}:${own}`;
    };
    const says = (channel: string, payload: object) => carry.back({ type: MESSAGE, channel, payload });
    /** The frame's word on something of the dock's own: in the envelope it answers the dock's actions in. */
    const answers = (channel: string, word: { id: number; ok: boolean; why?: string; apps?: unknown; missed?: unknown; more?: unknown }) => carry.back({ type: MESSAGE, channel, action: "reply", ...word, payload: { kind: "reply", ...word } });
    const sent = (action: string) => posted.filter((m) => m.action === action);
    return { carry, posted, told, dropped, heard, unheard, opens, says, answers, sent };
};
const asks = (app: string, ask = 1, session = SESSION) => ({ kind: "dock-signed-ask", session, ask, app });
const over = (ask = 1, session = SESSION) => ({ kind: "dock-signed-over", session, ask });
const ID = "0123456789abcdef".repeat(4);
const seen = (account = "alice1", more: object = {}) => ({ kind: "dock-signed-elsewhere", session: 7, account, id: ID, block: 379, at: 1_800_000_000_500, name: ID.slice(0, 24), ...more });
const state = (session: number, user = "alice1") => ({ kind: "state", state: { user, status: session ? "live" : "starting", session } });
const turn = () => Promise.resolve().then(() => undefined);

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
        expect([posted.slice(1), told]).toEqual([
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
        const { carry, sent, opens } = made({}, NOT_UP);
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
    it("THE DOCK'S OWN LIST IS NOT ASKED OF IT: nothing is posted, not the opening of the dock's channel and not the stop; no timer waits; and the list is said to be of no app, once the call has returned", async () => {
        vi.useFakeTimers();
        const { carry, posted } = made({}, WITHOUT);
        const said: unknown[] = [];
        const stop = carry.signedList((now) => void said.push(now));
        const [atOnce, timers] = [[...said], vi.getTimerCount()];
        await turn();
        stop();
        expect([atOnce, timers, said, posted]).toEqual([[], 0, [{ ok: true, apps: [] }], []]);
    });
    it("that list let go of before the call has returned is told nothing", async () => {
        const { carry, posted } = made({}, WITHOUT);
        const said: unknown[] = [];
        carry.signedList((now) => void said.push(now))();
        await turn();
        expect([said, posted]).toEqual([[], []]);
    });
    it("A SWITCH IS NOT SENT TO IT: answered at once that the app has no line (`not-asked`), and no timer waits", async () => {
        vi.useFakeTimers();
        const { carry, posted } = made({}, WITHOUT);
        const said: unknown[] = [];
        void carry.signedSet("activity", false, 0).then((word) => void said.push(word));
        await turn();
        await turn();
        expect([said, posted, vi.getTimerCount()]).toEqual([[{ ok: false, why: "not-asked" }], [], 0]);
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
        expect(heard).toEqual([{ kind: "dock-signed-elsewhere", session: 7, account: "alice1", id: ID, block: 379, at: 1_800_000_000_500, name: ID.slice(0, 24) }]);
        expect([told, dropped]).toEqual([[], []]);
    });
    it("ONLY FOR AN ACCOUNT THE DOCK IS ENTERED AS: one that names another account is dropped and said in the log", () => {
        const { heard, dropped, says } = made();
        says("dock", seen("bob22"));
        expect(heard).toEqual([]);
        expect(dropped).toEqual(["a notice of a transaction applied as bob22, which is not an account Home is entered as, was dropped"]);
    });
    it("nobody is signed in: dropped", () => {
        const { heard, dropped, says } = made({ who: () => null });
        says("dock", seen());
        expect([heard, dropped.length]).toEqual([[], 1]);
    });
    it("SIGNED IN AS AN ACCOUNT OF TWENTY-FOUR CHARACTERS, the longest the chain takes: its notice is heard, the name whole", () => {
        const long = "a".repeat(24);
        const { heard, dropped, says } = made({ who: () => long });
        says("dock", seen(long));
        expect([heard.map((event) => (event as SignedElsewhere).account), dropped]).toEqual([[long], []]);
    });
    it("signed in as that account, one applied as an account of eighteen of those characters is another account's: dropped and said in the log", () => {
        const long = "a".repeat(24);
        const { heard, dropped, says } = made({ who: () => long });
        says("dock", seen(long.slice(0, 18)));
        expect([heard, dropped]).toEqual([[], [`a notice of a transaction applied as ${long.slice(0, 18)}, which is not an account Home is entered as, was dropped`]]);
    });
    // IN A ROLE the dock is entered as the person and as the role's account (`actsAs`): the frame tells it of either.
    it("IN A ROLE: one applied as the role's account is heard, as the frame said it", () => {
        const { heard, dropped, says } = made({ actsAs: () => "acme-treasury" });
        says("dock/appstore", seen("acme-treasury"));
        expect([heard, dropped]).toEqual([[{ kind: "dock-signed-elsewhere", session: 7, account: "acme-treasury", id: ID, block: 379, at: 1_800_000_000_500, name: ID.slice(0, 24) }], []]);
    });
    it("in a role, one applied as the person is heard as it is with none", () => {
        const { heard, dropped, says } = made({ actsAs: () => "acme-treasury" });
        says("dock", seen("alice1"));
        expect([heard.map((event) => (event as SignedElsewhere).account), dropped]).toEqual([["alice1"], []]);
    });
    it("in a role, one applied as an account that is neither the person nor the role is dropped and said in the log", () => {
        const { heard, dropped, says } = made({ actsAs: () => "acme-treasury" });
        says("dock", seen("bob22"));
        expect([heard, dropped]).toEqual([[], ["a notice of a transaction applied as bob22, which is not an account Home is entered as, was dropped"]]);
    });
    it("THE ROLE IS LEFT: one applied as its account after that is dropped and said in the log; the one before was heard", () => {
        let role: string | null = "acme-treasury";
        const { heard, dropped, says } = made({ actsAs: () => role });
        says("dock", seen("acme-treasury"));
        role = null;
        says("dock", seen("acme-treasury", { id: ID.replace("0", "f") }));
        expect([heard.map((event) => (event as SignedElsewhere).id), dropped]).toEqual([[ID], ["a notice of a transaction applied as acme-treasury, which is not an account Home is entered as, was dropped"]]);
    });
    it("nobody is signed in, whatever role is said: one applied as that role's account is dropped", () => {
        const { heard, dropped, says } = made({ who: () => null, actsAs: () => "acme-treasury" });
        says("dock", seen("acme-treasury"));
        expect([heard, dropped]).toEqual([[], ["a notice of a transaction applied as acme-treasury, which is not an account Home is entered as, was dropped"]]);
    });
    it.each([
        ["an id that is no transaction's", { id: "abc" }],
        ["no block", { block: undefined }],
        ["no moment", { at: "now" }],
        ["no number of its host", { session: undefined }],
        ["an account that is no account's name", { account: "Alice 1" }],
        ["an account's name of twenty-five characters", { account: "a".repeat(25) }],
        ["an account with no name", { account: "" }],
        ["NO NAME OF ITS ROW, as a frame of before said it", { name: undefined }],
        ["a name of its row that is no hex", { name: "../tx/0123456789ab" }],
    ])("not in its shape (%s): dropped and said in the log", (_name, wrong) => {
        const { heard, dropped, says } = made();
        says("dock", seen("alice1", wrong));
        expect(heard).toEqual([]);
        expect(dropped).toEqual(["a notice of a transaction that this browser did not send, which is not in its shape, was dropped"]);
    });
});

describe("WHAT THE FRAME'S HELLO DOES NOT NAME IS NOT SENT TO IT, and what it names waits for the hello", () => {
    /** Everything of the dock's own about the record, asked now: what each was answered, as far as it has been. */
    const all = (c: ReturnType<typeof made>) => {
        const said = { list: [] as unknown[], set: [] as SignedSaid[], missed: [] as SignedMissed[], told: [] as SignedSaid[] };
        c.carry.signedList((now) => void said.list.push(now));
        void c.carry.signedSet("activity", true, 2100).then((word) => void said.set.push(word));
        void c.carry.signedMissed().then((word) => void said.missed.push(word));
        void c.carry.signedTold([ID]).then((word) => void said.told.push(word));
        return said;
    };
    const actions = (c: ReturnType<typeof made>) => c.posted.map((message) => message.action);
    it("it names both: all four are sent, on the dock's own channel, opened once", () => {
        const c = made();
        all(c);
        expect([actions(c), new Set(c.posted.map((message) => message.channel))]).toEqual([["open", "signed-list", "signed-allow", "signed-missed", "signed-told"], new Set(["dock"])]);
    });
    it("it names `signed` and no `signed-elsewhere`: the list and the switch are sent; what was missed is asked of nobody (nothing was, and nothing is said in the log), and what was seen is `no-answer` at once", async () => {
        const c = made({}, NO_NOTICE);
        const said = all(c);
        await turn();
        await turn();
        expect([actions(c), said.missed, said.told]).toEqual([["open", "signed-list", "signed-allow"], [{ ok: true, missed: [], more: false }], [{ ok: false, why: "no-answer" }]]);
        expect(c.dropped.filter((why) => why.includes("could not be asked"))).toEqual([]);
    });
    it("it names `signed-elsewhere` and no `signed`: what was missed and what was seen are sent; the list is of no app and the switch `not-asked`", async () => {
        const c = made({}, NO_LEAVE);
        const said = all(c);
        await turn();
        expect([actions(c), said.list, said.set]).toEqual([["open", "signed-missed", "signed-told"], [{ ok: true, apps: [] }], [{ ok: false, why: "not-asked" }]]);
    });
    it("ASKED BEFORE THE FRAME HAS COME UP: nothing is sent and nothing answered; at its hello what it names is sent, in the order it was asked", async () => {
        const c = made({}, NOT_UP);
        const said = all(c);
        await turn();
        const before = [actions(c), said];
        c.carry.frameUp(WITH);
        expect([before, actions(c)]).toEqual([[[], { list: [], set: [], missed: [], told: [] }], ["open", "signed-list", "signed-allow", "signed-missed", "signed-told"]]);
    });
    it("asked before, of a frame whose hello then names none of it: nothing is ever sent, and each is answered as above", async () => {
        const c = made({}, NOT_UP);
        const said = all(c);
        c.carry.frameUp(WITHOUT);
        await turn();
        await turn();
        expect([c.posted, said]).toEqual([[], { list: [{ ok: true, apps: [] }], set: [{ ok: false, why: "not-asked" }], missed: [{ ok: true, missed: [], more: false }], told: [{ ok: false, why: "no-answer" }] }]);
    });
    it("a list let go of before the hello is never asked for", () => {
        const c = made({}, NOT_UP);
        c.carry.signedList(() => undefined)();
        c.carry.frameUp(WITH);
        expect(c.posted).toEqual([]);
    });
    it("WHERE THE FRAME IS MADE: what waited for the hello is posted AFTER what was posted before it, so that the dock's channel is opened before anything is asked on it", () => {
        const frame = { id: "", dataset: {} as Record<string, string>, src: "", hidden: false, title: "", contentWindow: { postMessage: vi.fn() } };
        const listeners: ((event: object) => void)[] = [];
        vi.stubGlobal("document", { createElement: () => frame, body: { append: () => undefined } });
        vi.stubGlobal("window", { addEventListener: (_type: string, hear: (event: object) => void) => void listeners.push(hear) });
        const carry = startCarrier("https://supervisor.example", { parted: () => false, unpublished: () => undefined, tell: () => undefined, who: () => "alice1", present: () => undefined, dismiss: () => undefined, serves: () => true, asks: () => true, device: () => undefined });
        carry.backgroundList(() => undefined);
        carry.signedList(() => undefined);
        void carry.signedMissed();
        const before = frame.contentWindow.postMessage.mock.calls.length;
        for (const hear of listeners) hear({ source: frame.contentWindow, origin: "https://supervisor.example", data: { type: READY, protocol: PROTOCOL, answers: WITH, signedReader: "activity" } });
        expect([before, frame.contentWindow.postMessage.mock.calls.map((call) => (call[0] as { action: string }).action)]).toEqual([0, ["open", "background-list", "signed-list", "signed-missed"]]);
    });
    it("HOME'S PAGE SAYS THE ROLE IN USE FROM ONE PLACE (main.ts `actsAs`: the account in use, where the person acts in a role), to the door, which keeps a notice by it, and to the notices, which draw a line for it", () => {
        const main = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
        expect([
            main.includes("const actsAs = (): string | null => (who && rolePath.length ? inUse(who, rolePath) : null);\n"),
            /\n {8}onStack: [^\n]*\n {8}actsAs,\n/.test(main),
            /\n {4}backgroundNotice\.draw\(who, who, hooks, \{[^\n]*\}, actsAs\(\) \?\? undefined\);\n/.test(main),
        ]).toEqual([true, true, true]);
    });
    it("NOTHING OF HOME'S READS WHICH APP THE HELLO NAMES AS THE READER (`signedReader`): no file of its source has the word", () => {
        const folder = new URL("./", import.meta.url);
        const sources = readdirSync(folder).filter((name) => /\.(ts|tsx)$/.test(name) && !/\.test\.tsx?$/.test(name));
        expect([sources.includes("carry.ts"), sources.filter((name) => /signedReader/i.test(readFileSync(new URL(name, folder), "utf8")))]).toEqual([true, []]);
    });
});

describe("what the person was not told of: `signed-missed`, on the dock's own channel", () => {
    const IDN = (n: number) => n.toString(16).padStart(64, "0");
    const ROW = (n: number) => ({ id: IDN(n), block: 300 + n, at: 1_800_000_000_000 + n, name: IDN(n).slice(0, 24) });
    const NOT_ASKED = (why: string) => `what was applied as the account, not sent from this browser, that the person was not told of could not be asked (${why}): nothing of it is shown`;
    const asked = (c: ReturnType<typeof made>) => {
        const said: SignedMissed[] = [];
        void c.carry.signedMissed().then((word) => void said.push(word));
        return { said, id: c.sent("signed-missed").at(-1)?.id as number };
    };
    it("asked: the dock's channel is opened and the one action is posted with its id and nothing else; the frame's rows, in its order, are the answer", async () => {
        const c = made();
        const { said, id } = asked(c);
        expect(c.posted).toEqual([
            { type: REQUEST, channel: "dock", action: "open" },
            { type: REQUEST, channel: "dock", action: "signed-missed", id },
        ]);
        c.answers("dock", { id, ok: true, missed: [ROW(2), ROW(1)], more: true });
        await turn();
        expect([said, c.dropped]).toEqual([[{ ok: true, missed: [ROW(2), ROW(1)], more: true }], []]);
    });
    it("ASKED ONCE: neither its answer nor any clock asks again", async () => {
        vi.useFakeTimers();
        const c = made();
        const { id } = asked(c);
        c.answers("dock", { id, ok: true, missed: [], more: false });
        await vi.advanceTimersByTimeAsync(10 * 60_000);
        expect([c.sent("signed-missed").length, vi.getTimerCount()]).toEqual([1, 0]);
    });
    it("a reply with its id on a page's channel is that page's: the dock still waits for its own", async () => {
        const c = made();
        const { said, id } = asked(c);
        const channel = c.opens(3, "activity");
        c.says(channel, { kind: "reply", id, ok: true, missed: [ROW(1)], more: false });
        await turn();
        expect([said, c.told.length]).toEqual([[], 1]);
    });
    it.each(["not-the-dock", "not-signed-in", "unavailable"] as const)("refused (%s): answered that word, SAID IN THE LOG, and not asked again", async (why) => {
        vi.useFakeTimers();
        const c = made();
        const { said, id } = asked(c);
        c.answers("dock", { id, ok: false, why });
        await vi.advanceTimersByTimeAsync(10 * 60_000);
        expect([said, c.dropped, c.sent("signed-missed").length]).toEqual([[{ ok: false, why }], [NOT_ASKED(why)], 1]);
    });
    it.each([
        ["a row with no name of its own", { missed: [ROW(2), { ...ROW(1), name: undefined }], more: false }],
        ["more rows than the frame lists", { missed: Array.from({ length: 51 }, (_, i) => ROW(i + 1)), more: true }],
        ["no word on whether there are others", { missed: [ROW(1)] }],
    ])("what came is not in its shape (%s): nothing of it is the answer (`no-answer`), and it is said in the log", async (_name, wrong) => {
        const c = made();
        const { said, id } = asked(c);
        c.answers("dock", { id, ok: true, ...wrong });
        await turn();
        expect([said, c.dropped]).toEqual([[{ ok: false, why: "no-answer" }], [NOT_ASKED("no-answer")]]);
    });
    // THE SAME, WITH HOME'S NOTICE ON THE DOOR (signed-core.ts `signedNotices`, as the page has it): an answer that is
    // not in its shape is no answer at all. Nothing of it is shown, it is said in the log, AND THE FRAME IS TOLD OF NONE
    // OF ITS ROWS THAT THE PERSON HAS SEEN IT, so every one of them is listed again at the next load.
    it.each([
        ["a row with no name of its own", { missed: [ROW(2), { ...ROW(1), name: undefined }], more: false }],
        ["more rows than the frame lists", { missed: Array.from({ length: 51 }, (_, i) => ROW(i + 1)), more: true }],
        ["no word on whether there are others", { missed: [ROW(1)] }],
    ])("what came is not in its shape (%s), and the notice: no line, said in the log, and NO `signed-told` IS SENT OF ANY OF ITS ROWS, in view for however long and closed after", async (_name, wrong) => {
        vi.useFakeTimers();
        const c = made();
        const notices = signedNotices(
            {
                signedElsewhere: (onEvent) => c.carry.signedHeard((event) => void (event.kind === "dock-signed-elsewhere" && onEvent(event))),
                signedList: () => () => undefined,
                signedMissed: () => c.carry.signedMissed(),
                signedTold: (ids) => c.carry.signedTold(ids),
            },
            "alice1",
        );
        notices.start();
        notices.seen(true);
        c.answers("dock", { id: c.sent("signed-missed")[0].id as number, ok: true, ...wrong });
        await vi.advanceTimersByTimeAsync(10 * 60_000);
        const shown = [notices.snapshot(), notices.rows()];
        notices.close();
        await vi.advanceTimersByTimeAsync(10 * 60_000);
        expect([shown, c.sent("signed-told"), c.dropped, c.sent("signed-missed").length]).toEqual([[undefined, []], [], [NOT_ASKED("no-answer")], 1]);
    });
    it("an answer in its shape, with the notice on the door: its rows are the line, and are said as seen once it has been in view (the control of the test above)", async () => {
        vi.useFakeTimers();
        const c = made();
        const notices = signedNotices(
            {
                signedElsewhere: (onEvent) => c.carry.signedHeard((event) => void (event.kind === "dock-signed-elsewhere" && onEvent(event))),
                signedList: () => () => undefined,
                signedMissed: () => c.carry.signedMissed(),
                signedTold: (ids) => c.carry.signedTold(ids),
            },
            "alice1",
        );
        notices.start();
        notices.seen(true);
        c.answers("dock", { id: c.sent("signed-missed")[0].id as number, ok: true, missed: [ROW(2), ROW(1)], more: false });
        await vi.advanceTimersByTimeAsync(1200);
        const told = c.sent("signed-told");
        c.answers("dock", { id: told[0]?.id as number, ok: true });
        await vi.advanceTimersByTimeAsync(10 * 60_000);
        expect([notices.snapshot()?.count, told.map((message) => message.ids), c.sent("signed-told").length, c.dropped]).toEqual([2, [[IDN(2), IDN(1)]], 1, []]);
    });
    it("no word comes: `no-answer` once the dock's wait is over (20 s) and not before, said in the log, and not asked again", async () => {
        vi.useFakeTimers();
        const c = made();
        const { said } = asked(c);
        await vi.advanceTimersByTimeAsync(ASK_WAIT_MS - 1);
        const before = [...said];
        await vi.advanceTimersByTimeAsync(10 * 60_000);
        expect([before, said, c.dropped, c.sent("signed-missed").length]).toEqual([[], [{ ok: false, why: "no-answer" }], [NOT_ASKED("no-answer")], 1]);
    });
    it.each([
        ["nobody is signed in", { who: () => null }],
        ["this device's supervisor is not entered as the dock's account", { parted: () => true }],
    ])("%s: `not-signed-in`, nothing is sent, and it is said in the log", async (_name, how) => {
        const c = made(how);
        const said: unknown[] = [];
        void c.carry.signedMissed().then((word) => void said.push(word));
        await turn();
        await turn();
        expect([said, c.posted, c.dropped]).toEqual([[{ ok: false, why: "not-signed-in" }], [], [NOT_ASKED("not-signed-in")]]);
    });
});

describe("what the person was shown: `signed-told`, on the dock's own channel", () => {
    const IDN = (n: number) => n.toString(16).padStart(64, "0");
    const ids = (count: number) => Array.from({ length: count }, (_, i) => IDN(i + 1));
    const NOT_TAKEN = (count: number, why: string) => `the frame did not take that the person was shown ${count} of the transactions applied as the account, not sent from this browser (${why}): it is not said again`;
    it("said: one action on the dock's channel with its id and the ids as they were given; the frame's yes is the answer", async () => {
        const c = made();
        const said = c.carry.signedTold(ids(3));
        const id = c.sent("signed-told")[0]?.id as number;
        expect(c.posted).toEqual([
            { type: REQUEST, channel: "dock", action: "open" },
            { type: REQUEST, channel: "dock", id, action: "signed-told", ids: ids(3) },
        ]);
        c.answers("dock", { id, ok: true });
        expect([await said, c.dropped]).toEqual([{ ok: true }, []]);
    });
    it("AN ID THAT IS NOT 64 HEX DIGITS IN SMALL LETTERS IS NOT SENT, and is said in the log; the others are sent", () => {
        const c = made();
        void c.carry.signedTold([IDN(1), "AB".repeat(32), "abc", IDN(3)]);
        expect([c.sent("signed-told").map((message) => message.ids), c.dropped]).toEqual([[[IDN(1), IDN(3)]], ["2 of the ids of transactions the person was shown are not 64 hex digits in small letters, and were not sent"]]);
    });
    it("none of them is an id: nothing is sent", async () => {
        const c = made();
        const word = await c.carry.signedTold(["abc"]);
        expect([word, c.posted, c.dropped.length]).toEqual([{ ok: true }, [], 1]);
    });
    it("64 ids are one call; 65 are none: `not-a-line`, as the frame would say, nothing is sent, and it is said in the log", async () => {
        const c = made();
        void c.carry.signedTold(ids(64));
        const said: unknown[] = [];
        void c.carry.signedTold(Array.from({ length: 65 }, (_, i) => IDN(1000 + i))).then((word) => void said.push(word));
        await turn();
        await turn();
        expect([c.sent("signed-told").map((message) => (message.ids as string[]).length), said, c.dropped]).toEqual([[64], [{ ok: false, why: "not-a-line" }], [NOT_TAKEN(65, "not-a-line")]]);
    });
    it("AN ID IS SENT ONCE WHILE THE PAGE IS LOADED: said again after the frame took it, it is not sent; the answer is a yes, and nothing is in the log", async () => {
        const c = made();
        const first = c.carry.signedTold(ids(2));
        c.answers("dock", { id: c.sent("signed-told")[0]?.id as number, ok: true });
        await first;
        const said: unknown[] = [];
        void c.carry.signedTold(ids(2)).then((word) => void said.push(word));
        await turn();
        await turn();
        expect([c.sent("signed-told").map((message) => message.ids), said, c.dropped]).toEqual([[ids(2)], [{ ok: true }], []]);
    });
    it.each([
        ["the frame refused", (c: ReturnType<typeof made>) => c.answers("dock", { id: c.sent("signed-told")[0]?.id as number, ok: false, why: "unavailable" }), "unavailable"],
        ["the frame gave no answer in the dock's time", () => vi.advanceTimersByTimeAsync(ASK_WAIT_MS), "no-answer"],
    ] as const)("said again after %s: NOT SENT AGAIN, while the page is loaded", async (_name, how, why) => {
        vi.useFakeTimers();
        const c = made();
        const first = c.carry.signedTold(ids(2));
        await how(c);
        const before = await first;
        const again: unknown[] = [];
        void c.carry.signedTold(ids(2)).then((word) => void again.push(word));
        await turn();
        await turn();
        expect([before, c.sent("signed-told").map((message) => message.ids), again, c.dropped]).toEqual([{ ok: false, why }, [ids(2)], [{ ok: true }], [NOT_TAKEN(2, why)]]);
    });
    it("of the ids of a call, those a call before took with it are left out, and the others are sent; refused, the log counts what was sent", async () => {
        const c = made();
        void c.carry.signedTold(ids(2));
        const said = c.carry.signedTold(ids(5));
        const calls = c.sent("signed-told");
        c.answers("dock", { id: calls[1]?.id as number, ok: false, why: "unavailable" });
        expect([calls.map((message) => message.ids), await said, c.dropped]).toEqual([[ids(2), [IDN(3), IDN(4), IDN(5)]], { ok: false, why: "unavailable" }, [NOT_TAKEN(3, "unavailable")]]);
    });
    it("the most a call takes is counted of what is left to send: 65 ids of which 64 went before are a call of one", () => {
        const c = made();
        void c.carry.signedTold(ids(64));
        void c.carry.signedTold(ids(65));
        expect(c.sent("signed-told").map((message) => (message.ids as string[]).length)).toEqual([64, 1]);
    });
    it("what was not sent, as nobody was signed in, is sent when it is said with somebody signed in", async () => {
        let who: string | null = null;
        const c = made({ who: () => who });
        const before = await c.carry.signedTold(ids(2));
        who = "alice";
        void c.carry.signedTold(ids(2));
        expect([before, c.sent("signed-told").map((message) => message.ids)]).toEqual([{ ok: false, why: "not-signed-in" }, [ids(2)]]);
    });
    it.each(["not-the-dock", "not-signed-in", "not-a-line", "unavailable"] as const)("refused (%s): answered that word, SAID IN THE LOG, and NOT SENT AGAIN", async (why) => {
        vi.useFakeTimers();
        const c = made();
        const said = c.carry.signedTold(ids(2));
        c.answers("dock", { id: c.sent("signed-told")[0].id as number, ok: false, why });
        const word = await said;
        await vi.advanceTimersByTimeAsync(10 * 60_000);
        expect([word, c.dropped, c.sent("signed-told").length, vi.getTimerCount()]).toEqual([{ ok: false, why }, [NOT_TAKEN(2, why)], 1, 0]);
    });
    it("no word comes: `no-answer` once the dock's wait is over (20 s) and not before, said in the log, and not sent again", async () => {
        vi.useFakeTimers();
        const c = made();
        const said: SignedSaid[] = [];
        void c.carry.signedTold(ids(2)).then((word) => void said.push(word));
        await vi.advanceTimersByTimeAsync(ASK_WAIT_MS - 1);
        const before = [...said];
        await vi.advanceTimersByTimeAsync(10 * 60_000);
        expect([before, said, c.dropped, c.sent("signed-told").length]).toEqual([[], [{ ok: false, why: "no-answer" }], [NOT_TAKEN(2, "no-answer")], 1]);
    });
    it.each([
        ["nobody is signed in", { who: () => null }],
        ["this device's supervisor is not entered as the dock's account", { parted: () => true }],
    ])("%s: `not-signed-in`, and nothing is sent", async (_name, how) => {
        const c = made(how);
        const said: unknown[] = [];
        void c.carry.signedTold(ids(1)).then((word) => void said.push(word));
        await turn();
        await turn();
        expect([said, c.posted]).toEqual([[{ ok: false, why: "not-signed-in" }], []]);
    });
    it("two at once: each is answered by the word with its own id", async () => {
        const c = made();
        const [one, two] = [c.carry.signedTold([IDN(1)]), c.carry.signedTold([IDN(2)])];
        const [first, second] = c.sent("signed-told").map((message) => message.id as number);
        c.answers("dock", { id: second, ok: false, why: "unavailable" });
        c.answers("dock", { id: first, ok: true });
        expect([await one, await two]).toEqual([{ ok: true }, { ok: false, why: "unavailable" }]);
    });
});
