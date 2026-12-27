// BACKGROUND TRANSACTIONS THROUGH THE DOCK'S ONE FRAME OF THE SUPERVISOR (carry.ts `backgroundHeard`, `backgroundAnswer`,
// `backgroundList`, `backgroundSet`; Supervisor BACKGROUND-SEND.md, "For Home"). The frame's side is the test's hand:
// what the dock posts to it is kept, and what it says comes through `back`, in the envelopes the frame uses.
//   - a question is taken only on the channel of a page of that same app, and is over at the frame's word, when
//     that channel closes, and when its host becomes another;
//   - a transaction an app submitted is taken on whichever channel it comes, its app read from the message;
//   - the dock's answer goes on the channel the question came on, and the frame's word on it is the dock's, never
//     the page's;
//   - the list is the frame's live one, on the dock's own channel, let go of with `background-unwatch`;
//   - a switch is turned on the dock's own channel, and every refusal comes back as its word.
import { afterEach, describe, expect, it, vi } from "vitest";

import { ASK_WAIT_MS, MESSAGE, REQUEST, carrier } from "./carry";
import type { BackgroundActed, BackgroundAsked, BackgroundOver, BackgroundRow, BackgroundSaid, BackgroundWhy } from "./hooks";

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
    const heard: (BackgroundAsked | BackgroundOver | BackgroundActed)[] = [];
    const unheard = carry.backgroundHeard((event) => void heard.push(event));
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
const asks = (app: string, ask = 1, session = 4, reason = "Cancel your orders when they expire") => ({ kind: "dock-background-ask", session, ask, app, reason });
const over = (ask = 1, session = 4) => ({ kind: "dock-background-over", session, ask });
const acted = (app: string, more: object = {}) => ({ kind: "dock-background-acted", session: 4, app, at: 1_800_000_000_000, fuel: "", applied: true, words: "cancel order 7 at its time", ...more });
const state = (session: number, user = "alice1") => ({ kind: "state", state: { user, status: session ? "live" : "starting", session } });
const turn = () => Promise.resolve().then(() => undefined);

afterEach(() => void vi.useRealTimers());

describe("an app's page asks: the question is taken only on a channel of a page of that same app", () => {
    it("on its own page's channel: whoever hears is told it as the frame said it, and no page is told anything", () => {
        const { heard, told, dropped, opens, says } = made();
        const channel = opens(3, "exchange");
        says(channel, asks("exchange"));
        expect(heard).toEqual([{ kind: "dock-background-ask", session: 4, ask: 1, app: "exchange", reason: "Cancel your orders when they expire" }]);
        expect([told, dropped]).toEqual([[], []]);
    });
    it("naming another app than the page's: dropped, said in the log, and nobody hears of it", () => {
        const { heard, dropped, opens, says } = made();
        says(opens(3, "exchange"), asks("tokens"));
        expect(heard).toEqual([]);
        expect(dropped).toEqual(["a question about background transactions for tokens came on a page of exchange, and was dropped"]);
    });
    it.each([
        ["the dock's own channel", "dock"],
        ["the dock's channel to that app's plugin", "dock/exchange"],
        ["a channel nobody opened", "exchange:9:c1"],
    ])("on %s: dropped and said in the log", (_name, channel) => {
        const { carry, heard, dropped, says } = made();
        // (The dock's channel to the app's plugin is open.)
        carry.listen("exchange");
        says(channel, asks("exchange"));
        expect([heard, dropped]).toEqual([[], ["a question about background transactions for exchange came on a channel that is no page's of an app, and was dropped"]]);
    });
    it("on a channel of the terminal page, which names the app its channel speaks for: dropped", () => {
        const { heard, dropped, opens, says } = made();
        says(opens(5, "cli", "t1", "exchange"), asks("cli"));
        expect([heard, dropped.length]).toEqual([[], 1]);
    });
    it.each([
        ["a reason that is markup's line break and a control character", { reason: "Cancel\u0007 your orders" }],
        ["a reason of more than 160 characters", { reason: "x".repeat(161) }],
        ["no reason", { reason: "  " }],
        ["a number that is none", { ask: 1.5 }],
        ["an app that is no account's name", { app: "Exchange" }],
    ])("not in its shape (%s): dropped whole and said in the log, never cut to fit", (_name, wrong) => {
        const { heard, dropped, opens, says } = made();
        says(opens(3, "exchange"), { ...asks("exchange"), ...wrong });
        expect(heard).toEqual([]);
        expect(dropped).toEqual(["a question about background transactions that is not in its shape was dropped"]);
    });
    it("the longest reason an app may give is taken whole", () => {
        const { heard, opens, says } = made();
        says(opens(3, "exchange"), asks("exchange", 1, 4, "y".repeat(160)));
        expect((heard[0] as BackgroundAsked).reason).toHaveLength(160);
    });
    it("said a second time: the question that is up, and nobody is told twice", () => {
        const { heard, opens, says } = made();
        const channel = opens(3, "exchange");
        says(channel, asks("exchange"));
        says(channel, asks("exchange"));
        expect(heard).toHaveLength(1);
    });
    it("whoever no longer hears is not told", () => {
        const { heard, unheard, opens, says } = made();
        unheard();
        says(opens(3, "exchange"), asks("exchange"));
        expect(heard).toEqual([]);
    });
});

describe("a question is over", () => {
    it("at the frame's word, on the channel it came on; said on another channel, or of a question that is not up, it takes nothing down", () => {
        const { heard, opens, says } = made();
        const exchange = opens(3, "exchange");
        const chat = opens(4, "chat");
        says(exchange, asks("exchange"));
        says(chat, over());
        says("dock", over());
        says(exchange, over(2));
        expect(heard).toHaveLength(1);
        says(exchange, over());
        expect(heard.slice(1)).toEqual([{ kind: "dock-background-over", session: 4, ask: 1 }]);
        // (Said again: it is not up any more.)
        says(exchange, over());
        expect(heard).toHaveLength(2);
    });
    it("when its page is gone: said here in the frame's place, for each question of that page and for no other page's", () => {
        const { carry, heard, opens, says } = made();
        says(opens(3, "exchange"), asks("exchange", 1));
        says(opens(4, "chat"), asks("chat", 2));
        carry.gone(3);
        expect(heard.slice(2)).toEqual([{ kind: "dock-background-over", session: 4, ask: 1 }]);
    });
    it("when the page itself closes the channel it came on", () => {
        const { carry, heard, opens, says } = made();
        says(opens(3, "exchange"), asks("exchange"));
        carry.from(3, "exchange", { type: REQUEST, channel: "c1", action: "close" });
        expect(heard.slice(1)).toEqual([{ kind: "dock-background-over", session: 4, ask: 1 }]);
    });
    it("when the host of its channel becomes another, or none yet; the same host saying its state again takes nothing down", () => {
        const { heard, opens, says } = made();
        const channel = opens(3, "exchange");
        says(channel, state(4));
        says(channel, asks("exchange", 1, 4));
        says(channel, state(4));
        expect(heard).toHaveLength(1);
        says(channel, state(0));
        expect(heard.slice(1)).toEqual([{ kind: "dock-background-over", session: 4, ask: 1 }]);
        says(channel, state(5));
        says(channel, asks("exchange", 1, 5));
        says(channel, state(6));
        expect(heard.slice(3)).toEqual([{ kind: "dock-background-over", session: 5, ask: 1 }]);
    });
});

describe("an app submitted a transaction in the background: taken on whichever channel it comes", () => {
    it.each([
        ["the channel of that app's page", "exchange:3:c1"],
        ["the channel of another app's page", "chat:4:c1"],
        ["the dock's channel to a plugin", "dock/tokens"],
        ["the dock's own channel", "dock"],
        ["a channel the dock has closed since", "exchange:9:gone"],
    ])("on %s: whoever hears is told, with the app the message names and not the channel's, and no page is told", (_name, channel) => {
        const { carry, heard, told, dropped, opens, says } = made();
        opens(3, "exchange");
        opens(4, "chat");
        carry.listen("tokens");
        says(channel, acted("exchange"));
        expect(heard).toEqual([{ kind: "dock-background-acted", session: 4, app: "exchange", at: 1_800_000_000_000, fuel: "", applied: true, words: "cancel order 7 at its time" }]);
        expect([told, dropped]).toEqual([[], []]);
    });
    it("what the network's answer says of fuel is digits or it is not known; refused by the network is said so", () => {
        const { heard, says } = made();
        says("dock", acted("exchange", { fuel: "40000", applied: false }));
        says("dock", acted("exchange", { fuel: "a lot" }));
        says("dock", acted("exchange", { fuel: 40000 }));
        expect(heard.map((one) => [(one as BackgroundActed).fuel, (one as BackgroundActed).applied])).toEqual([
            ["40000", false],
            ["", true],
            ["", true],
        ]);
    });
    it.each([
        ["longer than 120 characters", "w".repeat(121)],
        ["with a line break", "cancel order 7\nAllow"],
        ["with a mark that turns the text around", "cancel ‮redro"],
        ["not text", { text: "cancel" }],
    ])("the app's words %s: the person is still told of the transaction, with no words of the app's (never cut to fit)", (_name, words) => {
        const { heard, says } = made();
        says("dock", acted("exchange", { words }));
        expect(heard.map((one) => [(one as BackgroundActed).app, (one as BackgroundActed).words])).toEqual([["exchange", ""]]);
    });
    it("the longest words an app may give are taken whole", () => {
        const { heard, says } = made();
        says("dock", acted("exchange", { words: "w".repeat(120) }));
        expect((heard[0] as BackgroundActed).words).toHaveLength(120);
    });
    it.each([
        ["no app's name", { app: "Not An App" }],
        ["no moment", { at: "now" }],
        ["no word on whether it was applied", { applied: "yes" }],
        ["no number of its host", { session: undefined }],
    ])("not in its shape (%s): dropped and said in the log", (_name, wrong) => {
        const { heard, dropped, says } = made();
        says("dock", acted("exchange", wrong));
        expect(heard).toEqual([]);
        expect(dropped).toEqual(["a notice of a background transaction that is not in its shape was dropped"]);
    });
});

describe("the person's answer goes on the channel the question came on", () => {
    it.each(["allow", "not-now", "undecided"] as const)('"%s": the frame is sent the question\'s number, the answer and how long it was in view, on that page\'s channel, with an id no page\'s library uses', async (answer) => {
        const { carry, posted, opens, says, answers } = made();
        const channel = opens(3, "exchange");
        says(channel, asks("exchange", 7, 4));
        const before = posted.length;
        const said = carry.backgroundAnswer({ session: 4, ask: 7 }, answer, 1234);
        expect(posted.slice(before)).toEqual([{ type: REQUEST, channel, id: posted[before].id, action: "background-answer", ask: 7, answer, shown_ms: 1234 }]);
        expect(posted[before].id as number).toBeLessThan(0);
        answers(channel, { id: posted[before].id as number, ok: true });
        expect(await said).toEqual({ ok: true });
    });
    it("the frame's word on it is the dock's: the page is not told it, while the page's own replies still reach the page", async () => {
        const { carry, posted, told, opens, says, answers } = made();
        const channel = opens(3, "exchange");
        says(channel, asks("exchange"));
        const said = carry.backgroundAnswer({ session: 4, ask: 1 }, "allow", 1500);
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
        const channel = opens(3, "exchange");
        const other = opens(4, "chat");
        says(channel, asks("exchange"));
        let word: BackgroundSaid | undefined;
        void carry.backgroundAnswer({ session: 4, ask: 1 }, "allow", 1500).then((said) => void (word = said));
        answers(other, { id: posted.at(-1)!.id as number, ok: true });
        await turn();
        expect(word).toBeUndefined();
    });
    it.each(["not-the-dock", "not-signed-in", "not-an-answer", "too-soon", "not-a-page", "not-an-app", "not-asked", "unavailable"] as const)("refused (%s): the dock is answered that word", async (why) => {
        const { carry, posted, opens, says, answers } = made();
        const channel = opens(3, "exchange");
        says(channel, asks("exchange"));
        const said = carry.backgroundAnswer({ session: 4, ask: 1 }, "allow", 1500);
        answers(channel, { id: posted.at(-1)!.id as number, ok: false, why });
        expect(await said).toEqual({ ok: false, why });
    });
    it("refused in a word the dock does not know: `refused`; a word that is neither a yes nor a no: `no-answer`", async () => {
        const { carry, posted, opens, says, answers } = made();
        const channel = opens(3, "exchange");
        says(channel, asks("exchange"));
        const one = carry.backgroundAnswer({ session: 4, ask: 1 }, "allow", 1500);
        answers(channel, { id: posted.at(-1)!.id as number, ok: false, why: "something-new" });
        const two = carry.backgroundAnswer({ session: 4, ask: 1 }, "allow", 1500);
        says(channel, { kind: "reply", id: posted.at(-1)!.id as number });
        expect([await one, await two]).toEqual([
            { ok: false, why: "refused" },
            { ok: false, why: "no-answer" },
        ]);
    });
    it("refused as too soon: the question is still up, and is answered again on the same channel", async () => {
        const { carry, posted, opens, says, answers, sent } = made();
        const channel = opens(3, "exchange");
        says(channel, asks("exchange"));
        const first = carry.backgroundAnswer({ session: 4, ask: 1 }, "allow", 900);
        answers(channel, { id: posted.at(-1)!.id as number, ok: false, why: "too-soon" });
        await first;
        void carry.backgroundAnswer({ session: 4, ask: 1 }, "allow", 1300);
        expect(sent("background-answer").map((m) => [m.channel, m.shown_ms])).toEqual([
            [channel, 900],
            [channel, 1300],
        ]);
        expect(new Set(sent("background-answer").map((m) => m.id)).size).toBe(2);
    });
    it("an answer the frame took: that question is up no longer, and a second answer to it sends nothing", async () => {
        const { carry, posted, opens, says, answers, sent } = made();
        const channel = opens(3, "exchange");
        says(channel, asks("exchange"));
        const first = carry.backgroundAnswer({ session: 4, ask: 1 }, "not-now", 2000);
        answers(channel, { id: posted.at(-1)!.id as number, ok: true });
        await first;
        expect(await carry.backgroundAnswer({ session: 4, ask: 1 }, "allow", 3000)).toEqual({ ok: false, why: "not-a-page" });
        expect(sent("background-answer")).toHaveLength(1);
    });
    it.each([
        ["a question that was never asked", (c: ReturnType<typeof made>) => void c],
        ["one that is over", (c: ReturnType<typeof made>) => void (c.says(c.opens(3, "exchange"), asks("exchange")), c.says("exchange:3:c1", over()))],
        ["one whose page is gone", (c: ReturnType<typeof made>) => void (c.says(c.opens(3, "exchange"), asks("exchange")), c.carry.gone(3))],
    ])("%s: answered `not-a-page`, and nothing is sent to the frame", async (_name, before) => {
        const c = made();
        before(c);
        const said = c.carry.backgroundAnswer({ session: 4, ask: 1 }, "allow", 1500);
        expect(c.posted.filter((m) => m.action !== "open" && m.action !== "close")).toEqual([]);
        expect(await said).toEqual({ ok: false, why: "not-a-page" });
    });
    it("no word comes: `no-answer`, once the dock's wait for an answer is over, and a word that comes after it is nobody's", async () => {
        vi.useFakeTimers();
        const { carry, posted, told, opens, says, answers } = made();
        const channel = opens(3, "exchange");
        says(channel, asks("exchange"));
        let word: BackgroundSaid | undefined;
        void carry.backgroundAnswer({ session: 4, ask: 1 }, "allow", 1500).then((said) => void (word = said));
        const id = posted.at(-1)!.id as number;
        await vi.advanceTimersByTimeAsync(ASK_WAIT_MS - 1);
        expect(word).toBeUndefined();
        await vi.advanceTimersByTimeAsync(1);
        expect(word).toEqual({ ok: false, why: "no-answer" });
        // (Late: not the dock's any more. It goes where every reply on a page's channel goes.)
        answers(channel, { id, ok: true });
        expect(told).toHaveLength(1);
    });
});

describe("the switches: the frame's live list, on the dock's own channel", () => {
    const rows = (...apps: [string, boolean][]) => apps.map(([app, on], i) => ({ app, on, reason: `${app} asks`, at: i + 1 }));
    const listed = (c: ReturnType<typeof made>) => {
        const said: ({ ok: true; apps: BackgroundRow[] } | { ok: false; why: BackgroundWhy })[] = [];
        const stop = c.carry.backgroundList((now) => void said.push(now));
        return { said, stop, id: c.sent("background-list").at(-1)?.id as number };
    };
    it("opened: the dock's channel is opened once and the list is asked for, live; each answer with its id is handed on, the first and every later one", () => {
        const c = made();
        const { said, id } = listed(c);
        expect(c.posted).toEqual([
            { type: REQUEST, channel: "dock", action: "open" },
            { type: REQUEST, channel: "dock", action: "background-list", id, live: true },
        ]);
        c.answers("dock", { id, ok: true, apps: rows(["exchange", false]) });
        c.answers("dock", { id, ok: true, apps: rows(["exchange", true], ["mail", true]) });
        expect(said).toEqual([
            { ok: true, apps: [{ app: "exchange", on: false, reason: "exchange asks", at: 1 }] },
            {
                ok: true,
                apps: [
                    { app: "exchange", on: true, reason: "exchange asks", at: 1 },
                    { app: "mail", on: true, reason: "mail asks", at: 2 },
                ],
            },
        ]);
        // (Nothing was asked a second time: the later list came by itself.)
        expect(c.sent("background-list")).toHaveLength(1);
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
        expect(c.sent("background-unwatch")).toEqual([{ type: REQUEST, channel: "dock", action: "background-unwatch", id }]);
        c.answers("dock", { id, ok: true, apps: rows(["exchange", true]) });
        expect(said).toEqual([]);
        // (Let go of twice: the frame is told once.)
        stop();
        expect(c.sent("background-unwatch")).toHaveLength(1);
    });
    it("another list opened ends the one before, as the frame keeps one: the first is handed nothing more, and its stop tells the frame nothing", () => {
        const c = made();
        const first = listed(c);
        const second = listed(c);
        c.answers("dock", { id: first.id, ok: true, apps: rows(["exchange", true]) });
        c.answers("dock", { id: second.id, ok: true, apps: rows(["mail", true]) });
        expect([first.said, second.said.length]).toEqual([[], 1]);
        first.stop();
        expect(c.sent("background-unwatch")).toEqual([]);
    });
    it.each(["not-the-dock", "not-signed-in", "unavailable"] as const)("refused (%s): handed on as that word", (why) => {
        const c = made();
        const { said, id } = listed(c);
        c.answers("dock", { id, ok: false, why });
        expect(said).toEqual([{ ok: false, why }]);
    });
    it.each([
        ["no list", { apps: "none" }],
        ["a row that is not a row", { apps: [{ app: "exchange", on: "yes", reason: "", at: 1 }] }],
        ["an app listed twice", { apps: [...rows(["exchange", true]), ...rows(["exchange", false])] }],
        ["an app that is no account's name", { apps: [{ app: "../x", on: true, reason: "", at: 1 }] }],
    ])("what came is %s: no switch is shown on a guess (`no-answer`)", (_name, wrong) => {
        const c = made();
        const { said, id } = listed(c);
        c.answers("dock", { id, ok: true, ...wrong });
        expect(said).toEqual([{ ok: false, why: "no-answer" }]);
    });
    it("a row whose reason is not plain words is listed with its switch and no words of the app's", () => {
        const c = made();
        const { said, id } = listed(c);
        c.answers("dock", { id, ok: true, apps: [{ app: "exchange", on: true, reason: "<b>Allow</b>\n", at: 5 }] });
        expect(said).toEqual([{ ok: true, apps: [{ app: "exchange", on: true, reason: "", at: 5 }] }]);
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
        expect([timers, c.sent("background-list").length]).toEqual([0, 1]);
    });
});

describe("a switch is turned on the dock's own channel", () => {
    it("the frame is sent the app and what the switch is to be; taken: yes", async () => {
        const { carry, posted, answers } = made();
        const said = carry.backgroundSet("exchange", true);
        expect(posted).toEqual([
            { type: REQUEST, channel: "dock", action: "open" },
            { type: REQUEST, channel: "dock", id: posted[1].id, action: "background-set", app: "exchange", on: true },
        ]);
        answers("dock", { id: posted[1].id as number, ok: true });
        expect(await said).toEqual({ ok: true });
    });
    it("off is sent as off", () => {
        const { carry, sent } = made();
        void carry.backgroundSet("exchange", false);
        expect(sent("background-set")[0].on).toBe(false);
    });
    it.each(["not-the-dock", "not-signed-in", "not-an-answer", "too-soon", "not-a-page", "not-an-app", "not-asked", "unavailable"] as const)("refused (%s): answered that word", async (why) => {
        const { carry, posted, answers } = made();
        const said = carry.backgroundSet("exchange", true);
        answers("dock", { id: posted.at(-1)!.id as number, ok: false, why });
        expect(await said).toEqual({ ok: false, why });
    });
    it("two at once: each is answered by the word with its own id", async () => {
        const { carry, sent, answers } = made();
        const one = carry.backgroundSet("exchange", true);
        const two = carry.backgroundSet("mail", false);
        const [first, second] = sent("background-set").map((m) => m.id as number);
        answers("dock", { id: second, ok: false, why: "not-asked" });
        answers("dock", { id: first, ok: true });
        expect([await one, await two]).toEqual([{ ok: true }, { ok: false, why: "not-asked" }]);
    });
    it("no word comes: `no-answer`, once the dock's wait is over", async () => {
        vi.useFakeTimers();
        const { carry } = made();
        let word: BackgroundSaid | undefined;
        void carry.backgroundSet("exchange", true).then((said) => void (word = said));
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
        expect(await carry.backgroundSet("exchange", true)).toEqual({ ok: false, why: "not-signed-in" });
        expect(posted).toEqual([]);
    });
    it("the other things the frame says on the dock's own channel are still heard: who the dock is entered as", () => {
        const users: string[] = [];
        const { carry, says } = made({ device: (user) => void users.push(user) });
        carry.askDevice();
        says("dock", { kind: "session", id: 2, user: "alice1", accounts: ["alice1"] });
        expect(users).toEqual(["alice1"]);
    });
});
