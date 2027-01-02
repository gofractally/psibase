// "ERASE WHAT THIS BROWSER KEPT", THROUGH THE DOCK'S ONE FRAME OF THE SUPERVISOR (carry.ts `eraseTaken`, `eraseKept`;
// Supervisor host/erase-dock.ts; gofractally/psibase#3342). The frame's side is the test's hand: what the dock posts to
// it is kept, and what it says comes through `back`, in the envelope the frame answers the dock's own words in.
//   - whether the frame takes the word is what its hello names, said when the hello has come and not before;
//   - the word goes on the dock's own channel, only to a frame that has come up and named it;
//   - nothing ends the wait but the frame's answer, taken only on the dock's own channel with the word's own id; or the
//     frame's saying hello again, which means the document that was asked is gone: ended there, as interrupted;
//   - a page's `erase-kept` is not carried;
//   - where the frame is made: the word goes to that one frame's window at the supervisor's origin, and the hello and
//     the answer are taken from that window at that origin and from no other.
import { afterEach, describe, expect, it, vi } from "vitest";

import { MESSAGE, PROTOCOL, READY, REQUEST, carrier, startCarrier, startHostFrame } from "./carry";
import type { ErasedSaid } from "./hooks";

/** What the frame of a supervisor that has the word says it answers; and one from before it. */
const WITH = ["session", "network-name", "accounts", "sign-out", "switch-intent", "seal", "user-preferences", "intro-ticket", "key-rows", "live", "signed", "erase-kept"];
const WITHOUT = WITH.filter((one) => one !== "erase-kept");
/** The frame has not come up yet. */
const NOT_UP = Symbol("not up");
const made = (hello: unknown = WITH, more: Partial<Parameters<typeof carrier>[0]> = {}) => {
    const posted: Record<string, unknown>[] = [];
    const told: { page: number; message: object }[] = [];
    const carry = carrier({
        parted: () => false,
        unpublished: () => undefined,
        post: (m) => void posted.push(m as Record<string, unknown>),
        tell: (page, message) => void told.push({ page, message }),
        who: () => "alice1",
        present: () => undefined,
        dismiss: () => undefined,
        serves: () => true,
        asks: () => true,
        device: () => undefined,
        ...more,
    });
    if (hello !== NOT_UP) carry.frameUp(hello);
    /** The frame's word on something of the dock's own: in the envelope it answers the dock's actions in. */
    const answers = (channel: string, word: { id: unknown; ok: unknown; why?: unknown; left?: unknown }) => carry.back({ type: MESSAGE, channel, action: "reply", ...word, payload: { kind: "reply", ...word } });
    /** The word is sent: what it is answered, as far as it has been; and the id it went with (none: it was not sent). */
    const erase = () => {
        const said: ErasedSaid[] = [];
        const before = posted.length;
        void carry.eraseKept().then((word) => void said.push(word));
        const sent = posted.slice(before).find((m) => m.action === "erase-kept");
        return { said, id: sent?.id as number | undefined };
    };
    return { carry, posted, told, answers, erase };
};
const turn = async () => {
    for (let i = 0; i < 4; ++i) await Promise.resolve();
};

afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
});

describe("WHETHER THE FRAME TAKES THE WORD: what its hello names, and nothing before the hello", () => {
    const taken = (carry: ReturnType<typeof made>["carry"]) => {
        const said: boolean[] = [];
        carry.eraseTaken((now) => void said.push(now));
        return said;
    };
    it("it came up and named `erase-kept`: yes, said at once", () => {
        expect(taken(made().carry)).toEqual([true]);
    });
    it("it came up and named everything but that: no, said at once", () => {
        expect(taken(made(WITHOUT).carry)).toEqual([false]);
    });
    it("its hello's answers are no list: no", () => {
        expect(taken(made({ "erase-kept": true }).carry)).toEqual([false]);
    });
    it("IT HAS NOT COME UP: nothing is said; when it does, what its hello names is said, once", () => {
        const c = made(NOT_UP);
        const said = taken(c.carry);
        const before = [...said];
        c.carry.frameUp(WITH);
        expect([before, said]).toEqual([[], [true]]);
    });
    it("it has not come up, and then names none of it: no, once", () => {
        const c = made(NOT_UP);
        const said = taken(c.carry);
        c.carry.frameUp(WITHOUT);
        expect(said).toEqual([false]);
    });
    it("asking sends the frame nothing", () => {
        const c = made();
        taken(c.carry);
        expect(c.posted).toEqual([]);
    });
});

describe("THE WORD: `erase-kept`, on the dock's own channel", () => {
    it("the dock's own channel is opened, and the word goes on it with an id; nothing else is sent, and nothing says who is signed in", () => {
        const c = made();
        c.erase();
        expect(c.posted).toEqual([
            { type: REQUEST, channel: "dock", action: "open" },
            { type: REQUEST, channel: "dock", action: "erase-kept", id: expect.any(Number) },
        ]);
    });
    it("it is sent whoever is signed in, and where nobody is: the erasing is of every account's", () => {
        const c = made(WITH, { who: () => null, parted: () => true });
        c.erase();
        expect(c.posted.map((m) => m.action)).toEqual(["open", "erase-kept"]);
    });
    it("NO CLOCK: nothing is said before the frame's answer however long it takes, and no time is set for it", async () => {
        vi.useFakeTimers();
        const c = made();
        const { said } = c.erase();
        const timers = vi.getTimerCount();
        await vi.advanceTimersByTimeAsync(7 * 24 * 60 * 60 * 1000);
        expect([timers, said]).toEqual([0, []]);
    });
    it("the frame's answer that all is gone ends it: said so", async () => {
        const c = made();
        const { said, id } = c.erase();
        c.answers("dock", { id, ok: true });
        await turn();
        expect(said).toEqual([{ ok: true }]);
    });
    it.each([
        ["a part could not be emptied", { ok: false, why: "not-erased", left: ["outside"] }, "not-erased"],
        ["the word was not taken", { ok: false, why: "not-the-dock" }, "not-the-dock"],
        ["a word Home does not know", { ok: false, why: "busy" }, "refused"],
        ["a yes that is not the frame's yes", { ok: 1 }, "refused"],
    ])("an answer that is not that (%s) ends it as a failure, in the frame's word or as refused", async (_name, word, why) => {
        const c = made();
        const { said, id } = c.erase();
        c.answers("dock", { id, ...word });
        await turn();
        expect(said).toEqual([{ ok: false, why }]);
    });
    it("THE ANSWER IS TAKEN ONLY ON THE DOCK'S OWN CHANNEL, WITH THE WORD'S OWN ID: on the dock's channel to an app's plugin, on a page's channel, or with another id, it ends nothing", async () => {
        const c = made();
        c.carry.from(1, "ex", { type: REQUEST, channel: "c1", action: "open" });
        const { said, id } = c.erase();
        c.answers("dock/ex", { id, ok: true });
        c.answers("ex:1:c1", { id, ok: true });
        c.answers("dock", { id: (id as number) + 1, ok: true });
        c.answers("dock", { id: String(id), ok: true });
        await turn();
        const before = [...said];
        c.answers("dock", { id, ok: true });
        await turn();
        expect([before, said]).toEqual([[], [{ ok: true }]]);
    });
    it("two words: each goes with an id of its own, and each is ended by its own answer", async () => {
        const c = made();
        const [one, two] = [c.erase(), c.erase()];
        c.answers("dock", { id: two.id, ok: false, why: "not-erased" });
        await turn();
        expect([one.id === two.id, one.said, two.said]).toEqual([false, [], [{ ok: false, why: "not-erased" }]]);
    });
});

describe("THE WORD IS SENT ONLY TO A FRAME THAT HAS COME UP AND NAMED IT: any other is answered for at once, and nothing is sent", () => {
    it("its hello does not name the word: `not-taken`, and nothing is posted", async () => {
        const c = made(WITHOUT);
        const { said } = c.erase();
        await turn();
        expect([said, c.posted]).toEqual([[{ ok: false, why: "not-taken" }], []]);
    });
    it("IT HAS NOT COME UP: `not-taken` at once, and the word is NOT sent later when it does come up", async () => {
        const c = made(NOT_UP);
        const { said } = c.erase();
        await turn();
        c.carry.frameUp(WITH);
        await turn();
        expect([said, c.posted]).toEqual([[{ ok: false, why: "not-taken" }], []]);
    });
});

describe("THE FRAME SAYS HELLO AGAIN WHILE AN ERASING WAITS: its document was loaded anew, and the one that was asked is gone", () => {
    it("EVERY ERASING THAT WAITS IS ENDED THERE, as interrupted: not as erased, and not as nothing erased, which nobody knows", async () => {
        const c = made();
        const [one, two] = [c.erase(), c.erase()];
        await turn();
        const before = [[...one.said], [...two.said]];
        c.carry.frameUp(WITH);
        await turn();
        expect([before, one.said, two.said]).toEqual([[[], []], [{ ok: false, why: "interrupted" }], [{ ok: false, why: "interrupted" }]]);
    });
    it('"Erase" pressed again after that goes to the frame that is there now: the word alone, with an id of its own, and that one\'s answer ends it', async () => {
        const c = made();
        const first = c.erase();
        c.carry.frameUp(WITH);
        await turn();
        const before = c.posted.length;
        const again = c.erase();
        c.answers("dock", { id: again.id, ok: true });
        await turn();
        expect([c.posted.slice(before), again.id === first.id, again.said]).toEqual([[{ type: REQUEST, channel: "dock", action: "erase-kept", id: expect.any(Number) }], false, [{ ok: true }]]);
    });
});

describe("A PAGE'S `erase-kept` IS NOT CARRIED: the word is the dock's own", () => {
    it("on a channel the page opened: nothing reaches the frame, and the page is told nothing", () => {
        const c = made();
        c.carry.from(1, "ex", { type: REQUEST, channel: "c1", action: "open" });
        const before = c.posted.length;
        const took = c.carry.from(1, "ex", { type: REQUEST, channel: "c1", action: "erase-kept", id: 5 });
        expect([took, c.posted.length - before, c.told]).toEqual([true, 0, []]);
    });
    it("a page that names its channel `dock`: the frame knows it under the page's app and number, never as the dock's own, and the word is not carried on it either", () => {
        const c = made();
        c.carry.from(1, "ex", { type: REQUEST, channel: "dock", action: "open" });
        c.carry.from(1, "ex", { type: REQUEST, channel: "dock", action: "erase-kept", id: 5 });
        expect(c.posted).toEqual([{ type: REQUEST, channel: "ex:1:dock", action: "open", view: "ex" }]);
    });
});

describe("WHERE THE FRAME IS MADE (`startHostFrame`, the carrier on it by `startCarrier`): one frame, one window, one origin", () => {
    const SUPERVISOR = "https://supervisor.example";
    /** The dock's page with its one frame of the supervisor's host, and the hand that delivers a message to the page as the browser would. */
    const page = () => {
        const frame = { id: "", dataset: {} as Record<string, string>, src: "", hidden: false, title: "", contentWindow: { postMessage: vi.fn() } };
        const listeners: ((event: object) => void)[] = [];
        vi.stubGlobal("document", { createElement: () => frame, body: { append: () => undefined } });
        vi.stubGlobal("window", { addEventListener: (_type: string, hear: (event: object) => void) => void listeners.push(hear) });
        const carry = startCarrier(startHostFrame(SUPERVISOR), { parted: () => false, unpublished: () => undefined, tell: () => undefined, who: () => "alice1", present: () => undefined, dismiss: () => undefined, serves: () => true, asks: () => true, device: () => undefined });
        const hears = (source: unknown, origin: string, data: object) => listeners.forEach((hear) => hear({ source, origin, data }));
        const HELLO = { type: READY, protocol: PROTOCOL, answers: WITH };
        const posted = () => frame.contentWindow.postMessage.mock.calls as [Record<string, unknown>, string][];
        return { frame, carry, hears, HELLO, posted };
    };
    /** Another window of the page: an app's slot that loaded a page of the supervisor's. */
    const SLOT = { postMessage: vi.fn() };

    it("a hello that is not from that frame's window at the supervisor's origin brings nothing up: an app's slot that loaded a supervisor page, or that window at another origin", () => {
        const p = page();
        const said: boolean[] = [];
        p.carry.eraseTaken((now) => void said.push(now));
        p.hears(SLOT, SUPERVISOR, p.HELLO);
        p.hears(p.frame.contentWindow, "https://ex.example", p.HELLO);
        const before = [...said];
        p.hears(p.frame.contentWindow, SUPERVISOR, p.HELLO);
        expect([before, said]).toEqual([[], [true]]);
    });
    it("THE WORD IS POSTED TO THE WINDOW OF THE ONE FRAME THE DOCK MADE, ADDRESSED TO THE SUPERVISOR'S ORIGIN", () => {
        const p = page();
        p.hears(p.frame.contentWindow, SUPERVISOR, p.HELLO);
        void p.carry.eraseKept();
        expect(p.posted().filter(([message]) => message.action === "erase-kept")).toEqual([[{ type: REQUEST, channel: "dock", action: "erase-kept", id: expect.any(Number) }, SUPERVISOR]]);
    });
    it("THE ANSWER IS TAKEN ONLY FROM THAT WINDOW AT THAT ORIGIN: from an app's slot at the supervisor's origin, or from that window at another origin, it ends nothing", async () => {
        const p = page();
        p.hears(p.frame.contentWindow, SUPERVISOR, p.HELLO);
        const said: ErasedSaid[] = [];
        void p.carry.eraseKept().then((word) => void said.push(word));
        const id = p.posted().find(([message]) => message.action === "erase-kept")?.[0].id;
        const answer = { type: MESSAGE, channel: "dock", action: "reply", id, ok: true, payload: { kind: "reply", id, ok: true } };
        p.hears(SLOT, SUPERVISOR, answer);
        p.hears(p.frame.contentWindow, "https://ex.example", answer);
        await turn();
        const before = [...said];
        p.hears(p.frame.contentWindow, SUPERVISOR, answer);
        await turn();
        expect([before, said]).toEqual([[], [{ ok: true }]]);
    });
    it("A LATER HELLO FROM THAT WINDOW AT THAT ORIGIN ends an erasing that waits, as interrupted; one from an app's slot, at another origin, or of another protocol ends nothing", async () => {
        const p = page();
        p.hears(p.frame.contentWindow, SUPERVISOR, p.HELLO);
        const said: ErasedSaid[] = [];
        void p.carry.eraseKept().then((word) => void said.push(word));
        p.hears(SLOT, SUPERVISOR, p.HELLO);
        p.hears(p.frame.contentWindow, "https://ex.example", p.HELLO);
        p.hears(p.frame.contentWindow, SUPERVISOR, { ...p.HELLO, protocol: "another" });
        await turn();
        const before = [...said];
        p.hears(p.frame.contentWindow, SUPERVISOR, p.HELLO);
        await turn();
        expect([before, said]).toEqual([[], [{ ok: false, why: "interrupted" }]]);
    });
    it("a later hello does nothing else of the first: nothing is posted to the frame for it, and what the page's library reads of the frame is what the first hello said", () => {
        const p = page();
        p.hears(p.frame.contentWindow, SUPERVISOR, p.HELLO);
        const posted = p.posted().length;
        p.hears(p.frame.contentWindow, SUPERVISOR, { ...p.HELLO, answers: WITHOUT });
        expect([p.posted().length - posted, p.frame.dataset.answers]).toEqual([0, JSON.stringify(WITH)]);
    });
});
