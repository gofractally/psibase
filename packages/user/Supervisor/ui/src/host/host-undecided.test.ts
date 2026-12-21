// @vitest-environment node
// HOW A QUESTION ENDED WITH NOTHING DECIDED, IN THE HOST'S REPLY TO THE PAGE THAT ASKED (host.ts `undecided`,
// `process`). Through the dock another app's question is shown over the page that asked, and the call is held.
// When the question ends with nothing decided the dock says so on that page's channel, with HOW; the call then
// ends in the plugin's own refusal, as before, and the reply carries the dock's word beside it: `undecided`, one of
// four. The word is the host's, taken from the dock's channel: nothing of it is read out of a plugin's text, and
// nothing else is added (no id of the request, no owning app). A page of its own is handed none.
import { describe, expect, it } from "vitest";

import type { HostCall, Outcome } from "./broker";
import { type Channel, ClientHost, type HostDeps, type Payload } from "./host";

const ID = "0123456789abcdef0123456789abcdef";
const LATER = "fedcba9876543210fedcba9876543210";
const REFUSAL = `needs-user: tokens ${ID}: Wallet needs your OK: shop asks to move 1.0000 psi`;
const ACROSS = { app: "tokens", origin: "shop", root: 5 };
const OWN = { app: "tokens", origin: "tokens", root: 6 };
const presentation = (id: string) => ({ app: "tokens", route: "request", request: id, asker: "shop", origin: "shop" });
/** What the broker hands out when the call at the root `inReplyTo` ends in a plugin's failure. */
const ended = (inReplyTo: number, text: string): Outcome => ({ log: [], outside: [{ to: "shop/view", inReplyTo, method: "error", json: JSON.stringify(text) }], hostCalls: [], error: null, request: 0 }) as unknown as Outcome;

const made = () => {
    const host = new ClientHost({ user: "alice", chain: "c0ffee", session: 7, now: () => 0, setTimeout: () => undefined, clearTimeout: () => undefined, log: () => undefined } as unknown as HostDeps);
    const inner = host as unknown as {
        channels: Set<Channel>;
        open: Map<number, { channel: Channel; id: number; how?: string }>;
        broker: unknown;
        hostCall(call: HostCall): void;
        process(outcome: Outcome): void;
        answer(id: number, method: string, json: string): void;
    };
    // (No broker runs here: what the host would answer it is dropped.)
    inner.answer = () => undefined;
    const page = (app: string, more: Partial<Channel> = {}) => {
        const got: Payload[] = [];
        const channel: Channel = { app, ...more, send: (payload) => void got.push(payload) };
        inner.channels.add(channel);
        return { channel, got, replies: () => got.filter((p) => p.kind === "reply") };
    };
    let last = 100;
    const call = (method: string, stamps: { app: string; origin: string; root: number }, args: unknown, extra: Partial<HostCall> = {}) =>
        inner.hostCall({ from: stamps.app, own: stamps.origin === stamps.app && stamps.root !== 0, notification: false, confirm: false, method, json: JSON.stringify(args), ...stamps, ...extra, id: extra.notification ? 0 : ++last });
    /** The broker, told that a presentation was left undecided: it lets the held refusal go (`outcome`), or has nothing to hand out yet. */
    const broker = (outcome: () => Outcome | undefined) => {
        const told: string[] = [];
        inner.broker = { presentationUndecided: (app: string, request: string) => (told.push(`${app} ${request}`), outcome()) };
        return told;
    };
    return { host, inner, page, call, broker };
};

/** shop's page in the dock made the call 1 (the broker's request 5), and tokens' question `ID` is shown over it. */
const asked = () => {
    const h = made();
    // (`page`: a page of shop that the dock carries, by its frame's word. Only a page has another page put over it.)
    const shop = h.page("shop", { shell: "home", page: true });
    h.inner.open.set(5, { channel: shop.channel, id: 1 });
    h.call("present", ACROSS, presentation(ID));
    return { h, shop };
};

describe("how a question ended with nothing decided, in the reply to the page that asked", () => {
    it("the dock's word goes to the page that asked, each of the four as it was said, beside the plugin's own text and with nothing else", () => {
        for (const how of ["closed", "busy", "blocked", "cannot-show"] as const) {
            const { h, shop } = asked();
            h.broker(() => ended(5, REFUSAL));
            h.host.undecided(shop.channel, "tokens", ID, how);
            // (Every key of it: no id of the request and no owning app beside the word.)
            expect(shop.replies(), how).toEqual([{ kind: "reply", id: 1, ok: false, source: "plugin", message: REFUSAL, undecided: how }]);
        }
    });

    it("the word waits for the call to end: the broker hands the refusal out in a later turn, and the word is with it", () => {
        const { h, shop } = asked();
        h.broker(() => undefined);
        h.host.undecided(shop.channel, "tokens", ID, "busy");
        h.inner.process(ended(5, REFUSAL));
        expect(shop.replies()).toEqual([{ kind: "reply", id: 1, ok: false, source: "plugin", message: REFUSAL, undecided: "busy" }]);
    });

    it("only the call the question was shown for: another call of the same page that ends meanwhile has no word", () => {
        const { h, shop } = asked();
        h.inner.open.set(8, { channel: shop.channel, id: 2 });
        h.broker(() => undefined);
        h.host.undecided(shop.channel, "tokens", ID, "closed");
        h.inner.process(ended(8, "no such market"));
        expect(shop.replies()).toEqual([{ kind: "reply", id: 2, ok: false, source: "plugin", message: "no such market" }]);
    });

    it("taken only from the channel the question was shown on: what another page says of it is no word", () => {
        const { h, shop } = asked();
        const other = h.page("symbol", { shell: "home" });
        h.broker(() => undefined);
        h.host.undecided(other.channel, "tokens", ID, "blocked");
        h.inner.process(ended(5, REFUSAL));
        expect(shop.replies()).toEqual([{ kind: "reply", id: 1, ok: false, source: "plugin", message: REFUSAL }]);
    });

    it("no word, or one that is none of the four: the call ends as it did before, with no field", () => {
        for (const how of [undefined, "declined", "", "CLOSED", 3, { how: "closed" }, "toString"]) {
            const { h, shop } = asked();
            h.broker(() => ended(5, REFUSAL));
            h.host.undecided(shop.channel, "tokens", ID, how as never);
            expect(shop.replies(), JSON.stringify(how)).toEqual([{ kind: "reply", id: 1, ok: false, source: "plugin", message: REFUSAL }]);
        }
    });

    it("the word is of the question it was said of: after it the plugin asked again, that question was decided, and the call failed for a reason of its own: no word", () => {
        const { h, shop } = asked();
        h.broker(() => undefined);
        h.host.undecided(shop.channel, "tokens", ID, "busy");
        // The same call: its plugin asks again, and this time the person decides.
        h.call("present", ACROSS, presentation(LATER));
        h.call("dismiss", OWN, { app: "tokens", request: LATER }, { notification: true });
        expect(shop.got.map((p) => p.kind)).toEqual(["dock-present", "dock-present", "dock-dismiss"]);
        h.inner.process(ended(5, "insufficient balance"));
        expect(shop.replies()).toEqual([{ kind: "reply", id: 1, ok: false, source: "plugin", message: "insufficient balance" }]);
    });

    it("a call that succeeds after all says nothing of it", () => {
        const { h, shop } = asked();
        h.broker(() => undefined);
        h.host.undecided(shop.channel, "tokens", ID, "closed");
        h.inner.process({ log: [], outside: [{ to: "shop/view", inReplyTo: 5, method: "ok", json: "7" }], hostCalls: [], error: null, request: 0 } as unknown as Outcome);
        expect(shop.replies()).toEqual([{ kind: "reply", id: 1, ok: true, json: "7" }]);
    });

    it("ONLY A PAGE IN THE DOCK is handed the word: a page of its own keeps what it had (the hop to the owning app's page), and the terminal page in the dock its own way", () => {
        // A page of its own: the question is not shown, the refusal is its answer at once, with the hop.
        const h = made();
        const own = h.page("shop");
        h.inner.open.set(5, { channel: own.channel, id: 1 });
        h.call("present", ACROSS, presentation(ID), { notification: true });
        h.broker(() => undefined);
        // (Whatever such a page says: it was shown nothing.)
        h.host.undecided(own.channel, "tokens", ID, "closed");
        // (And were the word noted on its call all the same: it is not said to it.)
        h.inner.open.get(5)!.how = "closed";
        h.inner.process(ended(5, REFUSAL));
        const reply = own.replies()[0] as Extract<Payload, { kind: "reply"; ok: false }> & { undecided?: unknown };
        expect(reply.needsUser?.app).toBe("tokens");
        expect("undecided" in reply).toBe(false);
        // The terminal page in the dock.
        const terminal = h.page("shop", { shell: "home", terminal: true });
        h.inner.open.set(9, { channel: terminal.channel, id: 4, how: "blocked" });
        h.inner.process(ended(9, REFUSAL));
        expect(terminal.replies()).toEqual([{ kind: "reply", id: 4, ok: false, source: "plugin", message: REFUSAL }]);
    });
});
