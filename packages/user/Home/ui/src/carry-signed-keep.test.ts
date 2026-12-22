// HOW MUCH OF THE RECORD OF WHAT THIS BROWSER SENT THIS DEVICE KEEPS, THROUGH THE DOCK'S ONE FRAME OF THE SUPERVISOR
// (carry.ts: a page's `signed` with its marks, `signedKeepHeard`, `signedKeepAnswer`; Supervisor SIGNED-LOG.md, "For
// Home"). The frame's side is the test's hand: what the dock posts to it is kept, and what it says comes through
// `back`, in the envelopes the frame uses.
//   - a page's `signed` is carried with its marks (`whole`, `space`, `keep`), each held to the page library's own
//     shape; a mark of the wrong shape is not carried at all, and a plain reading goes on as it did;
//   - what the frame answers a page goes back as it came: a whole row's actions with the bytes of each, the space;
//   - the question before a limit is lowered is taken only on the channel of a page of that same app, is over at the
//     frame's word and when that channel closes, and one that comes again takes the place of the one that was up;
//   - the dock's answer goes on the channel the question came on, and every refusal comes back as its word;
//   - a question that comes once more after a yes the frame took is marked so (`again`);
//   - and the whole way: the frame's messages played to the real carry, the live hooks on it, and the keeper of the
//     question's sheet (signed-keep-core.ts), with what the person then has before them for each word of the frame's.
import { afterEach, describe, expect, it, vi } from "vitest";

import { ASK_WAIT_MS, MESSAGE, REQUEST, carrier } from "./carry";
import type { SignedKeepAsked, SignedKeepOver, SignedSaid } from "./hooks";
import { hooksLive } from "./hooks-live";
import { keepQuestions } from "./signed-keep-core";

const SESSION = 1_800_000_000_000;
const MB = 1024 * 1024;
const WITH = ["session", "network-name", "accounts", "sign-out", "switch-intent", "seal", "user-preferences", "intro-ticket", "key-rows", "live", "signed", "signed-elsewhere"];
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
    carry.frameUp(WITH);
    const heard: (SignedKeepAsked | SignedKeepOver)[] = [];
    const unheard = carry.signedKeepHeard((event) => void heard.push(event));
    /** The page `page`, a frame the dock made for `app`, opens its channel `own`: the name the frame knows it by. */
    const opens = (page: number, app: string, own = "c1", terminal = false) => {
        carry.from(page, app, { type: REQUEST, channel: own, action: "open", ...(terminal ? { view: "tokens", terminal: true } : {}) });
        return `${app}:${page}:${own}`;
    };
    /** The page's `signed`, with what it wrote beside the account. */
    const reads = (page: number, app: string, id: number, marks: object, own = "c1") => carry.from(page, app, { type: REQUEST, channel: own, action: "signed", id, as: "alice1", ...marks });
    const says = (channel: string, payload: object) => carry.back({ type: MESSAGE, channel, payload });
    /** The frame's word on something of the dock's own: in the envelope it answers the dock's actions in. */
    const answers = (channel: string, word: { id: number; ok: boolean; why?: string }) => carry.back({ type: MESSAGE, channel, action: "reply", ...word, payload: { kind: "reply", ...word } });
    const sent = (action: string) => posted.filter((m) => m.action === action);
    return { carry, posted, told, dropped, heard, unheard, opens, reads, says, answers, sent };
};
const NO_LIMITS = { keepDays: 0, quota: 0 };
const LESS = { keepDays: 90, quota: 50 * MB };
const GOES = { toPruned: 12, toRemembered: 3, bytes: 4_404_019 };
const MORE_GOES = { toPruned: 14, toRemembered: 5, bytes: 7_130_317 };
/** What the frame answers a page whose change of the settings it has made. */
const SPACE_KEPT = { bytes: 0, rowBytes: 0, whole: 0, pruned: 0, remembered: 0, lines: 0, oldest: 0, keepDays: 90, quota: 50 * MB, ceiling: 0 };
/** The frame's question, as it puts it. */
const asks = (app: string, ask = 1, more: Partial<SignedKeepAsked> = {}): SignedKeepAsked => ({ kind: "dock-signed-keep", session: SESSION, ask, app, account: "alice1", was: NO_LIMITS, asked: LESS, removes: GOES, ...more });
const over = (ask = 1, session = SESSION) => ({ kind: "dock-signed-keep-over", session, ask });
const turn = () => Promise.resolve().then(() => undefined);
/** An answer to the question numbered 1 where it is not up: nothing is sent for it, and it is answered for here. */
const notUp = async ({ carry, posted }: Pick<ReturnType<typeof made>, "carry" | "posted">) => {
    const before = posted.length;
    const said = carry.signedKeepAnswer({ session: SESSION, ask: 1 }, true, 5000);
    expect(posted.slice(before)).toEqual([]);
    expect(await said).toEqual({ ok: false, why: "not-a-page" });
};

afterEach(() => {
    vi.useRealTimers();
});

describe("a page's `signed` is carried with its marks", () => {
    it("`whole`: the one row is asked for with the bytes that were sent", () => {
        const { posted, opens, reads } = made();
        const channel = opens(3, "activity");
        reads(3, "activity", 5, { at: 1_799_999_999_000, name: "n1", whole: true });
        expect(posted.at(-1)).toEqual({ type: REQUEST, channel, action: "signed", id: 5, as: "alice1", at: 1_799_999_999_000, name: "n1", whole: true });
    });
    it("`space`: what the records use is asked for", () => {
        const { posted, opens, reads } = made();
        const channel = opens(3, "activity");
        reads(3, "activity", 6, { space: true });
        expect(posted.at(-1)).toEqual({ type: REQUEST, channel, action: "signed", id: 6, as: "alice1", space: true });
    });
    it("`keep`: a change of the settings goes on as its two numbers, and nothing else the page wrote beside them", () => {
        const { posted, opens, reads } = made();
        const channel = opens(3, "activity");
        reads(3, "activity", 7, { keep: { keepDays: 30, quota: 100 * MB, removes: { bytes: 0 }, app: "tokens" }, app: "tokens" });
        expect(posted.at(-1)).toEqual({ type: REQUEST, channel, action: "signed", id: 7, as: "alice1", keep: { keepDays: 30, quota: 100 * MB } });
    });
    it("a plain reading goes on as it did: no mark is put to it", () => {
        const { posted, opens, reads } = made();
        const channel = opens(3, "activity");
        reads(3, "activity", 8, { before: 1_800_000_000_000, limit: 50, ask: true });
        reads(3, "activity", 9, { at: 1_799_999_999_000, name: "n1" });
        reads(3, "activity", 10, {});
        expect(posted.slice(1)).toEqual([
            { type: REQUEST, channel, action: "signed", id: 8, as: "alice1", before: 1_800_000_000_000, limit: 50, ask: true },
            { type: REQUEST, channel, action: "signed", id: 9, as: "alice1", at: 1_799_999_999_000, name: "n1" },
            { type: REQUEST, channel, action: "signed", id: 10, as: "alice1" },
        ]);
    });
    it.each([
        ["`whole` that is false", { at: 1, name: "n1", whole: false }],
        ["`whole` that is a word", { at: 1, name: "n1", whole: "yes" }],
        ["`whole` that is a number", { at: 1, name: "n1", whole: 1 }],
    ])("a mark of the wrong shape (%s) is not carried, and not sent on as a plain reading of that row", (_name, marks) => {
        const { posted, told, opens, reads } = made();
        opens(3, "activity");
        reads(3, "activity", 5, marks);
        expect([posted.slice(1), told]).toEqual([[], []]);
    });
    it.each([
        ["`space` that is false", { space: false }],
        ["`space` that is a number", { space: 1 }],
        ["`space` that is a word", { space: "all" }],
    ])("a mark of the wrong shape (%s) is not carried, and not sent on as a plain reading of rows", (_name, marks) => {
        const { posted, told, opens, reads } = made();
        opens(3, "activity");
        reads(3, "activity", 5, marks);
        expect([posted.slice(1), told]).toEqual([[], []]);
    });
    it.each([
        ["`keep` that is nothing", { keep: null }],
        ["`keep` that is a number", { keep: 30 }],
        ["`keep` with no numbers", { keep: {} }],
        ["`keep` with one number", { keep: { keepDays: 30 } }],
        ["`keep` whose days are a word", { keep: { keepDays: "30", quota: 0 } }],
        ["`keep` whose space is a word", { keep: { keepDays: 30, quota: "0" } }],
        ["`keep` that is a list", { keep: [30, 0] }],
    ])("a mark of the wrong shape (%s) is not carried, and not sent on as a plain reading of rows", (_name, marks) => {
        const { posted, told, opens, reads } = made();
        opens(3, "activity");
        reads(3, "activity", 5, marks);
        expect([posted.slice(1), told]).toEqual([[], []]);
    });
});

describe("what the frame answers a page goes back as it came", () => {
    /** One row as the frame hands it whole: its actions, each with the bytes of its arguments (hex), and the bytes that were sent. */
    const row = () => ({
        name: "n1",
        at: 1_799_999_999_000,
        path: "plugin",
        app: "tokens",
        shell: "home",
        account: "alice1",
        to: "https://tokens.psibase.example",
        id: "0123456789abcdef".repeat(4),
        actions: [
            { sender: "alice1", service: "tokens", method: "credit", size: 21, data: "0100000000000000a0860100000000000568656c6c6f" },
            { sender: "alice1", service: "symbol", method: "create", size: 9, data: "03505349e803000000" },
            { sender: "alice1", service: "tokens", method: "credit", size: 21, data: "0100000000000000a0860100000000000568656c6c6f" },
            { sender: "alice1", service: "files", method: "put", size: 70_000, hash: "ab".repeat(32) },
        ],
        actionCount: 4,
        tapos: { expiration: 1_800_000_030, refBlockIndex: 7, refBlockSuffix: 99, flags: 0 },
        claims: 1,
        proofs: 1,
        size: 70_211,
        bytes: "00ff".repeat(64),
        holds: "whole",
        state: "final",
        differs: false,
    });
    it("a whole row: every action arrives with its bytes untouched, the same hex in the same order, and the row with the bytes that were sent", () => {
        const { told, opens, reads, says } = made();
        const channel = opens(3, "activity");
        reads(3, "activity", 5, { at: 1_799_999_999_000, name: "n1", whole: true });
        says(channel, { kind: "signed", id: 5, ok: true, rows: [row()], more: false });
        const got = told.at(-1)?.message.payload as { rows?: { actions: { data?: string; hash?: string }[]; bytes?: string }[] };
        expect(got.rows?.[0].actions.map((action) => action.data ?? null)).toEqual(["0100000000000000a0860100000000000568656c6c6f", "03505349e803000000", "0100000000000000a0860100000000000568656c6c6f", null]);
        expect(got.rows?.[0].bytes).toBe("00ff".repeat(64));
    });
    it("and nothing else of the row is another: what the page is told is what the frame said, on the page's own channel", () => {
        const { told, opens, reads, says } = made();
        const channel = opens(3, "activity");
        reads(3, "activity", 5, { at: 1_799_999_999_000, name: "n1", whole: true });
        says(channel, { kind: "signed", id: 5, ok: true, rows: [row()], more: false });
        expect(told).toEqual([{ page: 3, message: { type: MESSAGE, channel: "c1", payload: { kind: "signed", id: 5, ok: true, rows: [row()], more: false } } }]);
    });
    it("the space, and the answer to a change of the settings", () => {
        const { told, opens, reads, says } = made();
        const channel = opens(3, "activity");
        const space = { bytes: 9_000_000, rowBytes: 8_000_000, whole: 40, pruned: 12, remembered: 3, lines: 55, oldest: 1_790_000_000_000, keepDays: 90, quota: 50 * MB, ceiling: 1024 * MB, kept: false };
        reads(3, "activity", 6, { space: true });
        says(channel, { kind: "signed", id: 6, ok: true, space });
        expect(told.at(-1)).toEqual({ page: 3, message: { type: MESSAGE, channel: "c1", payload: { kind: "signed", id: 6, ok: true, space } } });
    });
    it("that the request waits while the person is asked, and the frame's refusal with its sentence", () => {
        const { told, opens, reads, says } = made();
        const channel = opens(3, "activity");
        reads(3, "activity", 7, { keep: LESS });
        says(channel, { kind: "signed", id: 7, asking: true });
        says(channel, { kind: "signed", id: 7, ok: false, code: "refused", message: "Your records are kept as they were." });
        expect(told.map((one) => one.message.payload)).toEqual([
            { kind: "signed", id: 7, asking: true },
            { kind: "signed", id: 7, ok: false, code: "refused", message: "Your records are kept as they were." },
        ]);
    });
});

describe("the question before a limit is lowered (`dock-signed-keep`)", () => {
    it("taken on the channel of a page of that app: whoever hears is handed it as the frame put it, and no page is told, nothing sent", () => {
        const { heard, told, posted, opens, says } = made();
        const channel = opens(3, "activity");
        says(channel, asks("activity"));
        expect([heard, told, posted.slice(1)]).toEqual([[asks("activity")], [], []]);
    });
    it("one that is not in its shape is dropped, and said in the log", () => {
        const { heard, dropped, opens, says } = made();
        const channel = opens(3, "activity");
        says(channel, { ...asks("activity"), removes: undefined });
        expect([heard, dropped]).toEqual([[], ["a question about keeping less of the record of what was sent that is not in its shape was dropped"]]);
    });
    it("one that names another app than the page's is dropped, and said in the log", () => {
        const { heard, dropped, opens, says } = made();
        const channel = opens(3, "activity");
        says(channel, asks("tokens"));
        expect([heard, dropped]).toEqual([[], ["a question about keeping less of the record of what was sent, for tokens, came on a page of activity, and was dropped"]]);
    });
    it("one on the terminal page's channel, or on a channel that is no page's, is dropped, and said in the log", () => {
        const { heard, dropped, opens, says } = made();
        const terminal = opens(4, "cli", "t1", true);
        says(terminal, asks("tokens"));
        says("dock", asks("activity"));
        const NO_PAGE = (app: string) => `a question about keeping less of the record of what was sent, for ${app}, came on a channel that is no page's of an app, and was dropped`;
        expect([heard, dropped]).toEqual([[], [NO_PAGE("tokens"), NO_PAGE("activity")]]);
    });
    it("said a second time, it is the question that is up: heard once", () => {
        const { heard, opens, says } = made();
        const channel = opens(3, "activity");
        says(channel, asks("activity"));
        says(channel, asks("activity"));
        expect(heard).toEqual([asks("activity")]);
    });
    it("over at the frame's word on the channel it came on, and on no other", () => {
        const { heard, opens, says } = made();
        const channel = opens(3, "activity");
        const other = opens(4, "tokens");
        says(channel, asks("activity"));
        says(other, over());
        says(channel, over(2));
        expect(heard).toEqual([asks("activity")]);
        says(channel, over());
        expect(heard).toEqual([asks("activity"), over()]);
    });
    it("over when the page closes its channel: said here, in the frame's place", () => {
        const { carry, heard, opens, says } = made();
        const channel = opens(3, "activity");
        says(channel, asks("activity"));
        carry.from(3, "activity", { type: REQUEST, channel: "c1", action: "close" });
        expect(heard).toEqual([asks("activity"), over()]);
    });
    it("over when the page is gone", () => {
        const { carry, heard, opens, says } = made();
        const channel = opens(3, "activity");
        says(channel, asks("activity"));
        carry.gone(3);
        expect(heard).toEqual([asks("activity"), over()]);
    });
    it("stopped, nobody hears", () => {
        const { heard, unheard, opens, says } = made();
        const channel = opens(3, "activity");
        unheard();
        says(channel, asks("activity"));
        expect(heard).toEqual([]);
    });
    it("one that comes again with a new number takes the place of the one that was up: handed with its figures, nothing said of the one before, which can be answered no longer", async () => {
        const { carry, heard, posted, opens, says } = made();
        const channel = opens(3, "activity");
        says(channel, asks("activity"));
        says(channel, asks("activity", 2, { removes: MORE_GOES }));
        expect(heard).toEqual([asks("activity"), asks("activity", 2, { removes: MORE_GOES })]);
        await notUp({ carry, posted });
    });
    it("two apps' questions are up at a time, each on its own page's channel", async () => {
        const { carry, heard, sent, opens, says } = made();
        const first = opens(3, "activity");
        const second = opens(4, "mail");
        says(first, asks("activity"));
        says(second, asks("mail", 2));
        expect(heard).toEqual([asks("activity"), asks("mail", 2)]);
        void carry.signedKeepAnswer({ session: SESSION, ask: 2 }, false, 0);
        void carry.signedKeepAnswer({ session: SESSION, ask: 1 }, false, 0);
        expect(sent("signed-keep-no").map((m) => [m.channel, m.ask])).toEqual([
            [second, 2],
            [first, 1],
        ]);
    });
    it("a question of a frame that was replaced is not this one's: over when the next frame asks, and answered no longer", async () => {
        const { carry, heard, posted, opens, says } = made();
        const channel = opens(3, "activity");
        const other = opens(4, "mail");
        says(channel, asks("activity"));
        says(other, asks("mail", 1, { session: SESSION + 7 }));
        expect(heard).toEqual([asks("activity"), over(), asks("mail", 1, { session: SESSION + 7 })]);
        await notUp({ carry, posted });
    });
});

describe("the dock's answer goes on the channel the question came on", () => {
    it("yes: `signed-keep-yes` with the question's number and how long it was in view, under an id that is no page's; the frame's word is the answer, and no page is told it", async () => {
        const { carry, posted, told, opens, says, answers } = made();
        const channel = opens(3, "activity");
        says(channel, asks("activity", 4));
        const said = carry.signedKeepAnswer({ session: SESSION, ask: 4 }, true, 2600);
        const yes = posted.at(-1) as { id: number };
        expect(yes).toEqual({ type: REQUEST, channel, id: yes.id, action: "signed-keep-yes", ask: 4, shown_ms: 2600 });
        expect(yes.id).toBeLessThan(0);
        answers(channel, { id: yes.id, ok: true });
        expect([await said, told]).toEqual([{ ok: true }, []]);
    });
    it("no: `signed-keep-no` with the question's number, and no time", async () => {
        const { carry, posted, opens, says, answers } = made();
        const channel = opens(3, "activity");
        says(channel, asks("activity", 4));
        const said = carry.signedKeepAnswer({ session: SESSION, ask: 4 }, false, 2600);
        const no = posted.at(-1) as { id: number };
        expect(no).toEqual({ type: REQUEST, channel, id: no.id, action: "signed-keep-no", ask: 4 });
        answers(channel, { id: no.id, ok: true });
        expect(await said).toEqual({ ok: true });
    });
    it("a question that was never asked is answered for here, and nothing is sent", async () => {
        const { carry, posted, opens } = made();
        opens(3, "activity");
        await notUp({ carry, posted });
    });
    it("one the frame took is up no longer: a second answer is answered for here", async () => {
        const { carry, posted, opens, says, answers } = made();
        const channel = opens(3, "activity");
        says(channel, asks("activity"));
        const said = carry.signedKeepAnswer({ session: SESSION, ask: 1 }, false, 0);
        answers(channel, { id: (posted.at(-1) as { id: number }).id, ok: true });
        await said;
        await notUp({ carry, posted });
    });
    it("one that is over is answered for here", async () => {
        const { carry, posted, opens, says } = made();
        const channel = opens(3, "activity");
        says(channel, asks("activity"));
        says(channel, over());
        await notUp({ carry, posted });
    });
    it.each(["not-the-dock", "not-signed-in", "not-a-line", "too-soon", "unavailable"] as const)("the frame's refusal (%s) comes back as its word, and the question is still up: it can be answered again", async (why) => {
        const { carry, posted, opens, says, answers } = made();
        const channel = opens(3, "activity");
        says(channel, asks("activity"));
        const said = carry.signedKeepAnswer({ session: SESSION, ask: 1 }, true, 900);
        answers(channel, { id: (posted.at(-1) as { id: number }).id, ok: false, why });
        expect(await said).toEqual({ ok: false, why });
        void carry.signedKeepAnswer({ session: SESSION, ask: 1 }, true, 1300);
        expect(posted.slice(1).map((m) => [m.action, m.shown_ms])).toEqual([
            ["signed-keep-yes", 900],
            ["signed-keep-yes", 1300],
        ]);
    });
    it("refused because the frame has no such question any more (not-asked): the word comes back, the question is up no longer, and nobody is told that it is over", async () => {
        const { carry, heard, posted, opens, says, answers } = made();
        const channel = opens(3, "activity");
        says(channel, asks("activity"));
        const said = carry.signedKeepAnswer({ session: SESSION, ask: 1 }, true, 1300);
        answers(channel, { id: (posted.at(-1) as { id: number }).id, ok: false, why: "not-asked" });
        expect(await said).toEqual({ ok: false, why: "not-asked" });
        await notUp({ carry, posted });
        expect(heard).toEqual([asks("activity")]);
    });
    it("the frame's word on another channel than the question's is not that answer", async () => {
        vi.useFakeTimers();
        const { carry, posted, opens, says, answers } = made();
        const channel = opens(3, "activity");
        const other = opens(4, "mail");
        says(channel, asks("activity"));
        const said = carry.signedKeepAnswer({ session: SESSION, ask: 1 }, true, 5000);
        answers(other, { id: (posted.at(-1) as { id: number }).id, ok: true });
        vi.advanceTimersByTime(ASK_WAIT_MS);
        expect(await said).toEqual({ ok: false, why: "no-answer" });
    });
    it("no word in time: said so, and not before that time", async () => {
        vi.useFakeTimers();
        const { carry, opens, says } = made();
        const channel = opens(3, "activity");
        says(channel, asks("activity"));
        const said = carry.signedKeepAnswer({ session: SESSION, ask: 1 }, true, 5000);
        vi.advanceTimersByTime(ASK_WAIT_MS - 1);
        let done: SignedSaid | undefined;
        void said.then((word) => void (done = word));
        await turn();
        expect(done).toBeUndefined();
        vi.advanceTimersByTime(1);
        expect(await said).toEqual({ ok: false, why: "no-answer" });
    });
});

describe("asked once more after a yes: the dock's own mark, `again`", () => {
    /** The page asked for the change (its `signed` numbered 9), the frame put the question, the person said yes, and the frame took it (or said `word`). */
    const yesTaken = (word: { ok: boolean; why?: string } = { ok: true }, yes = true) => {
        const c = made();
        const channel = c.opens(3, "activity");
        c.reads(3, "activity", 9, { keep: LESS });
        c.says(channel, { kind: "signed", id: 9, asking: true });
        c.says(channel, asks("activity"));
        void c.carry.signedKeepAnswer({ session: SESSION, ask: 1 }, yes, 2000);
        c.answers(channel, { id: (c.posted.at(-1) as { id: number }).id, ...word });
        return { ...c, channel };
    };
    const AGAIN = { ...asks("activity", 2, { removes: MORE_GOES }), again: true };
    it("the same change, put once more on that channel before the frame answered the page: marked, with the new figures", () => {
        const { heard, says, channel } = yesTaken();
        says(channel, asks("activity", 2, { removes: MORE_GOES }));
        expect(heard.at(-1)).toEqual(AGAIN);
    });
    it("the mark is for that one question: the one after it has none", () => {
        const { carry, heard, posted, says, answers, channel } = yesTaken();
        says(channel, asks("activity", 2, { removes: MORE_GOES }));
        void carry.signedKeepAnswer({ session: SESSION, ask: 2 }, false, 0);
        answers(channel, { id: (posted.at(-1) as { id: number }).id, ok: true });
        says(channel, asks("activity", 3, { removes: MORE_GOES }));
        expect(heard.slice(-2)).toEqual([AGAIN, asks("activity", 3, { removes: MORE_GOES })]);
    });
    it("not after a no", () => {
        const { heard, says, channel } = yesTaken({ ok: true }, false);
        says(channel, asks("activity", 2, { removes: MORE_GOES }));
        expect(heard.at(-1)).toEqual(asks("activity", 2, { removes: MORE_GOES }));
    });
    it("not after a yes the frame did not take", () => {
        const { heard, says, channel } = yesTaken({ ok: false, why: "too-soon" });
        says(channel, over());
        says(channel, asks("activity", 2, { removes: MORE_GOES }));
        expect(heard.at(-1)).toEqual(asks("activity", 2, { removes: MORE_GOES }));
    });
    it.each([
        ["other settings asked for", { asked: { keepDays: 30, quota: 50 * MB } }],
        ["other settings that hold", { was: { keepDays: 0, quota: 256 * MB } }],
        ["another account's", { account: "bob22" }],
    ])("not a question about another change (%s)", (_name, other) => {
        const { heard, says, channel } = yesTaken();
        says(channel, asks("activity", 2, other));
        expect(heard.at(-1)).toEqual(asks("activity", 2, other));
    });
    it("not once the frame has answered the page's change: the yes is used up, and the next question is a new one", () => {
        const { heard, reads, says, channel } = yesTaken();
        says(channel, { kind: "signed", id: 9, ok: true, space: { bytes: 0, rowBytes: 0, whole: 0, pruned: 0, remembered: 0, lines: 0, oldest: 0, keepDays: 90, quota: 50 * MB, ceiling: 0 } });
        reads(3, "activity", 10, { keep: LESS });
        says(channel, asks("activity", 2, { removes: MORE_GOES }));
        expect(heard.at(-1)).toEqual(asks("activity", 2, { removes: MORE_GOES }));
    });
    it("that the request waits, and the answer to another reading of the page's, do not use the yes up", () => {
        const { heard, reads, says, channel } = yesTaken();
        reads(3, "activity", 11, { space: true });
        says(channel, { kind: "signed", id: 9, asking: true });
        says(channel, { kind: "signed", id: 11, ok: true, space: { bytes: 0, rowBytes: 0, whole: 0, pruned: 0, remembered: 0, lines: 0, oldest: 0, keepDays: 0, quota: 0, ceiling: 0 } });
        says(channel, asks("activity", 2, { removes: MORE_GOES }));
        expect(heard.at(-1)).toEqual(AGAIN);
    });
    it("nor does the frame's answer to ANOTHER change of that page's, refused at once while the first waits", () => {
        const { heard, reads, says, channel } = yesTaken();
        reads(3, "activity", 12, { keep: { keepDays: 7, quota: 0 } });
        says(channel, { kind: "signed", id: 12, ok: false, code: "refused", message: "Your records are kept as they were." });
        says(channel, asks("activity", 2, { removes: MORE_GOES }));
        expect(heard.at(-1)).toEqual(AGAIN);
    });
    it("a change that was never answered before its channel closed is forgotten with the channel: the next change there is used up by its own answer", () => {
        const c = made();
        let channel = c.opens(3, "activity");
        c.reads(3, "activity", 9, { keep: LESS });
        c.carry.from(3, "activity", { type: REQUEST, channel: "c1", action: "close" });
        channel = c.opens(3, "activity");
        c.reads(3, "activity", 10, { keep: LESS });
        c.says(channel, asks("activity", 2));
        void c.carry.signedKeepAnswer({ session: SESSION, ask: 2 }, true, 2000);
        c.answers(channel, { id: (c.posted.at(-1) as { id: number }).id, ok: true });
        c.says(channel, { kind: "signed", id: 10, ok: true, space: { bytes: 0, rowBytes: 0, whole: 0, pruned: 0, remembered: 0, lines: 0, oldest: 0, keepDays: 90, quota: 50 * MB, ceiling: 0 } });
        c.reads(3, "activity", 11, { keep: LESS });
        c.says(channel, asks("activity", 3));
        expect(c.heard.at(-1)).toEqual(asks("activity", 3));
    });
    it("not on another page's channel", () => {
        const { heard, opens, says } = yesTaken();
        const other = opens(4, "activity", "c2");
        says(other, asks("activity", 2, { removes: MORE_GOES }));
        expect(heard.at(-1)).toEqual(asks("activity", 2, { removes: MORE_GOES }));
    });
    it("not after the page closed its channel and opened it anew", () => {
        const { carry, heard, opens, says } = yesTaken();
        carry.from(3, "activity", { type: REQUEST, channel: "c1", action: "close" });
        const channel = opens(3, "activity");
        says(channel, asks("activity", 2, { removes: MORE_GOES }));
        expect(heard.at(-1)).toEqual(asks("activity", 2, { removes: MORE_GOES }));
    });

    // ---- WHEN THE QUESTION A YES WAS GIVEN TO IS OVER: the frame says nothing more of it, so the carry does ----
    it("the frame took the yes: while the page's change waits for it, nothing is said to be over", () => {
        const { heard } = yesTaken();
        expect(heard).toEqual([asks("activity")]);
    });
    it("the frame has answered the page's change: the question the yes was given to is said to be over", () => {
        const { heard, says, channel } = yesTaken();
        says(channel, { kind: "signed", id: 9, ok: true, space: SPACE_KEPT });
        expect(heard).toEqual([asks("activity"), over()]);
    });
    it("asked once more: the one the yes was given to is not said to be over, the question comes in its place", () => {
        const { heard, says, channel } = yesTaken();
        says(channel, asks("activity", 2, { removes: MORE_GOES }));
        expect(heard).toEqual([asks("activity"), AGAIN]);
    });
    it("another change is put on that channel: the one the yes was given to is over first", () => {
        const { heard, says, channel } = yesTaken();
        says(channel, asks("activity", 2, { asked: { keepDays: 30, quota: 50 * MB } }));
        expect(heard).toEqual([asks("activity"), over(), asks("activity", 2, { asked: { keepDays: 30, quota: 50 * MB } })]);
    });
    it("the page closes its channel: the one the yes was given to is over", () => {
        const { carry, heard } = yesTaken();
        carry.from(3, "activity", { type: REQUEST, channel: "c1", action: "close" });
        expect(heard).toEqual([asks("activity"), over()]);
    });
    it("a yes the frame took where no change of the page's waits on that channel: over at once", () => {
        const c = made();
        const channel = c.opens(3, "activity");
        c.says(channel, asks("activity"));
        void c.carry.signedKeepAnswer({ session: SESSION, ask: 1 }, true, 2000);
        c.answers(channel, { id: (c.posted.at(-1) as { id: number }).id, ok: true });
        expect(c.heard).toEqual([asks("activity"), over()]);
    });
});

// ---------------------------------------------------------------------------------------------------------
// THE WHOLE WAY IN HOME: the frame's messages played to the real carry, the live hooks on that carry, and the keeper
// of the sheet's question on those hooks. What the keeper holds is what the sheet draws (signed-keep.tsx).
// ---------------------------------------------------------------------------------------------------------
describe("from the frame's word to what the person has before them", () => {
    const home = () => {
        const c = made();
        const hooks = hooksLive();
        hooks.connect(c.carry);
        let clock = 10_000;
        /** The answer that is on its way to the frame, as the live hooks hand it back. */
        let onItsWay: Promise<SignedSaid> = Promise.resolve({ ok: true });
        const questions = keepQuestions({ signedKeepAsks: hooks.signedKeepAsks, signedKeepAnswer: (of, yes, shown_ms) => (onItsWay = hooks.signedKeepAnswer(of, yes, shown_ms)) }, () => clock);
        const stop = questions.start();
        const channel = c.opens(3, "activity");
        /** The frame's word has come back, and the keeper has taken it: waited for by that answer itself. */
        const taken = async () => {
            await onItsWay;
            await turn();
        };
        return { ...c, hooks, questions, stop, channel, taken, later: (ms: number) => void (clock += ms), last: () => c.posted.at(-1) as { id: number; action: string; ask: number; shown_ms?: number } };
    };
    it("the question comes up with the frame's figures; a yes after its moment is sent with how long it was in view; the sheet stays when the frame has taken it, and goes when the frame has answered the app's page", async () => {
        const { questions, reads, says, answers, channel, taken, later, last } = home();
        reads(3, "activity", 9, { keep: LESS });
        says(channel, asks("activity", 4));
        expect(questions.snapshot().up).toEqual(asks("activity", 4));
        later(1700);
        expect(questions.answer("yes")).toBe(true);
        expect(last()).toEqual({ type: REQUEST, channel, id: last().id, action: "signed-keep-yes", ask: 4, shown_ms: 1700 });
        expect(questions.snapshot().up).toEqual(asks("activity", 4));
        answers(channel, { id: last().id, ok: true });
        await taken();
        expect(questions.snapshot().up).toEqual(asks("activity", 4));
        says(channel, { kind: "signed", id: 9, ok: true, space: SPACE_KEPT });
        expect(questions.snapshot().up).toBeUndefined();
    });
    it("a yes before its moment is not sent at all", () => {
        const { questions, sent, says, channel, later } = home();
        says(channel, asks("activity"));
        later(1199);
        expect(questions.answer("yes")).toBe(false);
        expect(sent("signed-keep-yes")).toEqual([]);
        later(1);
        expect(questions.answer("yes")).toBe(true);
        expect(sent("signed-keep-yes").map((m) => m.shown_ms)).toEqual([1200]);
    });
    it("\"Not now\", and the sheet closed with nothing chosen, are a no on the same channel, and the sheet goes at once", () => {
        const { questions, sent, says, channel, later } = home();
        says(channel, asks("activity", 1));
        later(1300);
        questions.answer("no");
        expect(questions.snapshot().up).toBeUndefined();
        says(channel, asks("activity", 2));
        questions.answer("closed");
        expect(questions.snapshot().up).toBeUndefined();
        expect(sent("signed-keep-no").map((m) => [m.channel, m.ask, "shown_ms" in m])).toEqual([
            [channel, 1, false],
            [channel, 2, false],
        ]);
    });
    it("asked once more after the yes: the sheet that is up has the new figures, and is marked as asked again (it then says that the figures changed)", async () => {
        const { questions, reads, says, answers, channel, taken, later, last } = home();
        reads(3, "activity", 9, { keep: LESS });
        says(channel, asks("activity", 1));
        later(1300);
        questions.answer("yes");
        answers(channel, { id: last().id, ok: true });
        await taken();
        says(channel, asks("activity", 2, { removes: MORE_GOES }));
        expect(questions.snapshot().up).toEqual({ ...asks("activity", 2, { removes: MORE_GOES }), again: true });
    });
    it("from the yes to the question that comes once more the sheet is never down: every drawing of it has a question", async () => {
        const { questions, reads, says, answers, channel, taken, later, last } = home();
        reads(3, "activity", 9, { keep: LESS });
        says(channel, asks("activity", 1));
        later(1300);
        const drawn: (number | undefined)[] = [];
        questions.subscribe(() => void drawn.push(questions.snapshot().up?.ask));
        questions.answer("yes");
        answers(channel, { id: last().id, ok: true });
        await taken();
        says(channel, asks("activity", 2, { removes: MORE_GOES }));
        expect(drawn).toEqual([2]);
    });
    it("`dock-signed-keep-over` takes the sheet down, and nothing is answered", () => {
        const { questions, sent, says, channel } = home();
        says(channel, asks("activity"));
        expect(questions.snapshot().up).toEqual(asks("activity"));
        says(channel, over());
        expect([questions.snapshot().up, sent("signed-keep-yes"), sent("signed-keep-no")]).toEqual([undefined, [], []]);
    });
    it("the page that asked closes: the sheet goes with it", () => {
        const { carry, questions, says, channel } = home();
        says(channel, asks("activity"));
        expect(questions.snapshot().up).toEqual(asks("activity"));
        carry.gone(3);
        expect(questions.snapshot().up).toBeUndefined();
    });
    it("refused as too soon: the question stays as it was, and the next yes is sent", async () => {
        const { questions, sent, says, answers, channel, taken, later, last } = home();
        says(channel, asks("activity"));
        later(1300);
        questions.answer("yes");
        answers(channel, { id: last().id, ok: false, why: "too-soon" });
        await taken();
        expect([questions.snapshot().up, questions.snapshot().refused]).toEqual([asks("activity"), undefined]);
        later(200);
        expect(questions.answer("yes")).toBe(true);
        expect(sent("signed-keep-yes").map((m) => [m.ask, m.shown_ms])).toEqual([
            [1, 1300],
            [1, 1500],
        ]);
    });
    it.each(["not-the-dock", "not-signed-in", "not-a-line", "unavailable"] as const)("refused as %s: the sheet holds the question with that refusal (it then says that the history is kept as it was, and why) until it is closed; neither answer is taken there, and closing it tells the frame no", async (why) => {
        const { questions, sent, says, answers, channel, taken, later, last } = home();
        says(channel, asks("activity"));
        later(1300);
        questions.answer("yes");
        answers(channel, { id: last().id, ok: false, why });
        await taken();
        expect(questions.snapshot()).toMatchObject({ up: asks("activity"), refused: why });
        expect([questions.answer("yes"), questions.answer("no"), sent("signed-keep-no")]).toEqual([false, false, []]);
        questions.answer("closed");
        expect(questions.snapshot().up).toBeUndefined();
        expect(sent("signed-keep-no").map((m) => [m.channel, m.ask])).toEqual([[channel, 1]]);
    });
    it("no word from the frame in time: the sheet holds the question with that, and closing it tells the frame no", async () => {
        vi.useFakeTimers();
        const { questions, sent, says, channel, taken, later } = home();
        says(channel, asks("activity"));
        later(1300);
        questions.answer("yes");
        vi.advanceTimersByTime(ASK_WAIT_MS);
        await taken();
        expect(questions.snapshot()).toMatchObject({ up: asks("activity"), refused: "no-answer" });
        questions.answer("closed");
        expect(sent("signed-keep-no").map((m) => m.ask)).toEqual([1]);
    });
    it("refused as not asked (the frame has no such question any more): the sheet holds the question with that refusal until it is closed", async () => {
        const { questions, says, answers, channel, taken, later, last } = home();
        says(channel, asks("activity"));
        later(1300);
        questions.answer("yes");
        answers(channel, { id: last().id, ok: false, why: "not-asked" });
        await taken();
        expect(questions.snapshot()).toMatchObject({ up: asks("activity"), refused: "not-asked" });
        questions.answer("closed");
        expect(questions.snapshot().up).toBeUndefined();
    });
    it("another app's question, come meanwhile, waits its turn and is asked when the first is done", () => {
        const { questions, opens, says, channel, later } = home();
        const second = opens(4, "mail");
        says(channel, asks("activity", 1));
        says(second, asks("mail", 2, { asked: { keepDays: 30, quota: 0 } }));
        expect(questions.snapshot().up).toEqual(asks("activity", 1));
        later(1300);
        questions.answer("no");
        expect(questions.snapshot().up).toEqual(asks("mail", 2, { asked: { keepDays: 30, quota: 0 } }));
    });
});

describe("the live hooks with no supervisor yet", () => {
    it("an answer is said to have had none, and nothing is asked of anybody", async () => {
        const hooks = hooksLive();
        expect(await hooks.signedKeepAnswer({ session: SESSION, ask: 1 }, true, 5000)).toEqual({ ok: false, why: "no-answer" });
    });
    it("whoever hears before the supervisor is there hears its questions once it is; stopped, no more", () => {
        const c = made();
        const hooks = hooksLive();
        const heard: (SignedKeepAsked | SignedKeepOver)[] = [];
        const stop = hooks.signedKeepAsks((event) => void heard.push(event));
        hooks.connect(c.carry);
        const channel = c.opens(3, "activity");
        c.says(channel, asks("activity"));
        stop();
        c.says(channel, over());
        expect(heard).toEqual([asks("activity")]);
    });
    it("connected to another supervisor's frame, the questions of the one before are heard no longer", () => {
        const first = made();
        const second = made();
        const hooks = hooksLive();
        const heard: (SignedKeepAsked | SignedKeepOver)[] = [];
        hooks.signedKeepAsks((event) => void heard.push(event));
        hooks.connect(first.carry);
        hooks.connect(second.carry);
        first.says(first.opens(3, "activity"), asks("activity"));
        second.says(second.opens(3, "activity"), asks("activity", 5));
        expect(heard).toEqual([asks("activity", 5)]);
    });
});
