// @vitest-environment node
// What the host does with the broker's host call `present` (host.ts): ONE
// flow for a request made for ANOTHER app's page. It is never presented,
// whether or not a page of the asked app is open: the plugin's `present`
// fails, so its `needs-user` with the request's id is the asking page's
// answer at once. Open pages of the asked app are told a HINT, as an event
// of the host's own. A chain the asked app's OWN page started is a real
// presentation, as before.
import { describe, expect, it } from "vitest";

import type { HostCall, Outcome } from "./broker";
import { type Channel, ClientHost, type HostDeps, type Payload, REQUEST_WAITING } from "./host";

const made = () => {
    const answers: { id: number; method: string; json: string }[] = [];
    const logged: string[] = [];
    const host = new ClientHost({
        user: "alice",
        chain: "c0ffee",
        session: 7,
        now: () => 0,
        setTimeout: () => undefined,
        clearTimeout: () => undefined,
        log: (line: string) => void logged.push(line),
    } as unknown as HostDeps);
    const inner = host as unknown as {
        channels: Set<Channel>;
        open: Map<number, { channel: Channel; id: number }>;
        hostCall(call: HostCall): void;
        process(outcome: Outcome): void;
        answer(id: number, method: string, json: string): void;
    };
    // (No broker runs here: what the host would answer it is recorded.)
    inner.answer = (id, method, json) => void answers.push({ id, method, json });
    /** A page of `app`, attached (no plugin is started for it here); what it was sent. */
    const page = (app: string) => {
        const got: Payload[] = [];
        const channel: Channel = { app, send: (payload) => void got.push(payload) };
        inner.channels.add(channel);
        return { channel, got };
    };
    let last = 100;
    const call = (method: string, stamps: { app: string; origin: string; root: number }, args: unknown, extra: Partial<HostCall> = {}) => {
        const id = extra.notification ? 0 : ++last;
        inner.hostCall({ from: stamps.app, notification: false, confirm: false, method, json: JSON.stringify(args), ...stamps, ...extra, id });
        return id;
    };
    const answerTo = (id: number) => answers.filter((a) => a.id === id);
    return { host, inner, page, call, answers, answerTo, logged };
};

/** The broker's `Presentation` for tokens2's request `id`, asked by shop's plugin for shop's page. */
const presentation = (id: string) => ({ app: "tokens2", route: "request", request: id, asker: "shop", origin: "shop" });
const ID = "0123456789abcdef0123456789abcdef";
const ACROSS = { app: "tokens2", origin: "shop", root: 5 };
const OWN = { app: "tokens2", origin: "tokens2", root: 6 };

describe("present, for a request another app's page started", () => {
    it("is NOT presented though a page of the asked app is open: the plugin is answered at once with a failure, the open page is told the hint, the asking page nothing; a later dismiss is harmless", () => {
        const h = made();
        const wallet = h.page("tokens2");
        const other = h.page("tokens2");
        const shop = h.page("shop");
        const id = h.call("present", ACROSS, presentation(ID));
        // Answered in the same turn: nothing waits on a page.
        const answer = h.answerTo(id);
        expect(answer).toHaveLength(1);
        expect(answer[0].method).toBe("error");
        expect(JSON.parse(answer[0].json)).toMatch(/^host: tokens2's page is not brought to the front from a page of shop/);
        // Every open page of the asked app is told, as an EVENT of the host's; none is told `present`.
        for (const told of [wallet.got, other.got]) {
            expect(told).toHaveLength(1);
            expect(told[0]).toEqual({ kind: "event", session: 7, name: REQUEST_WAITING, json: JSON.stringify({ route: "request", request: ID, asker: "shop", origin: "shop" }) });
        }
        expect(shop.got).toEqual([]);
        // The user decides later on the wallet's page: its plugin's `dismiss` is answered, and tells nobody anything.
        const dismissed = h.call("dismiss", OWN, { app: "tokens2", request: ID, route: "", asker: "", origin: "" });
        expect(h.answerTo(dismissed)).toEqual([{ id: dismissed, method: "ok", json: "null" }]);
        h.call("dismiss", OWN, { app: "tokens2", request: ID, route: "", asker: "", origin: "" }, { notification: true });
        expect(h.answers).toHaveLength(2);
        expect(wallet.got).toHaveLength(1);
        expect(shop.got).toEqual([]);
    });

    it("as this tree's broker hands it out (a notification: nothing to answer): the open page is told the hint and the host answers nothing", () => {
        const h = made();
        const wallet = h.page("tokens2");
        h.call("present", ACROSS, presentation(ID), { notification: true });
        expect(h.answers).toEqual([]);
        expect(wallet.got.map((p) => p.kind === "event" && p.name)).toEqual([REQUEST_WAITING]);
    });

    it("with no page of the asked app open: the same failure at once, and nobody is told anything", () => {
        const h = made();
        const shop = h.page("shop");
        const id = h.call("present", ACROSS, presentation(ID));
        expect(h.answerTo(id).map((a) => a.method)).toEqual(["error"]);
        expect(shop.got).toEqual([]);
        h.call("present", ACROSS, presentation(ID), { notification: true });
        expect(h.answers).toHaveLength(1);
        expect(shop.got).toEqual([]);
    });

    it("is never answered ok, whatever the call's arguments say: whose chain it is are the broker's stamps on the call", () => {
        const h = made();
        const wallet = h.page("tokens2");
        const shop = h.page("shop");
        // Arguments that name the asked app as the origin, or the asking app as the one to show.
        for (const args of [
            { ...presentation(ID), origin: "tokens2" },
            { ...presentation(ID), app: "shop" },
            { ...presentation(ID), app: "shop", origin: "shop", asker: "tokens2" },
            {},
        ]) {
            const id = h.call("present", ACROSS, args);
            expect(h.answerTo(id).map((a) => a.method), JSON.stringify(args)).toEqual(["error"]);
        }
        expect(h.answers.every((a) => a.method === "error")).toBe(true);
        // Nothing went to a page of the ASKING app, and no page was told `present`.
        expect(shop.got).toEqual([]);
        expect(wallet.got.every((p) => p.kind === "event")).toBe(true);
    });

    it("the hint carries the plugin's route and id and who asked as the broker stamped it, and nothing else: no text, title or address", () => {
        const h = made();
        const wallet = h.page("tokens2");
        h.call("present", ACROSS, {
            ...presentation(ID),
            // What is not the broker's record of who asked is not carried, wherever it came from.
            origin: "tokens2",
            title: "Pay the shop",
            text: "the shop asks 5 PSI",
            back: "https://evil.example/",
            memo: "m",
        });
        expect(wallet.got).toHaveLength(1);
        const told = wallet.got[0] as Extract<Payload, { kind: "event" }>;
        expect(Object.keys(told).sort()).toEqual(["json", "kind", "name", "session"]);
        const hint = JSON.parse(told.json);
        expect(Object.keys(hint).sort()).toEqual(["asker", "origin", "request", "route"]);
        // (The origin is the stamp on the call, not the argument.)
        expect(hint).toEqual({ route: "request", request: ID, asker: "shop", origin: "shop" });
    });

    it("a plugin cannot emit the hint itself: its event of one of the host's names is not passed on to a page", () => {
        const h = made();
        const wallet = h.page("tokens2");
        const outside = (method: string) => ({ to: "tokens2/view", from: "tokens2", inReplyTo: null, method, json: "{}" });
        h.inner.process({ error: null, request: 0, hostCalls: [], log: [], nextDeadline: 0, outside: [outside(REQUEST_WAITING), outside("host:anything"), outside("balance_changed")] });
        expect(wallet.got).toEqual([{ kind: "event", session: 7, name: "balance_changed", json: "{}" }]);
        expect(h.logged.filter((l) => /a name of the host's own events/.test(l))).toHaveLength(2);
    });
});

describe("present, for a request the app's own page started", () => {
    it("is a real presentation, as before: every open page of the app is told `present` with who asked, and the plugin is answered ok (the broker then holds until dismiss)", () => {
        const h = made();
        const wallet = h.page("tokens2");
        const shop = h.page("shop");
        const own = { app: "tokens2", route: "request", request: ID, asker: "tokens2", origin: "tokens2" };
        const id = h.call("present", OWN, own);
        expect(h.answerTo(id)).toEqual([{ id, method: "ok", json: "null" }]);
        expect(wallet.got).toEqual([{ kind: "present", session: 7, route: "request", request: ID, asker: "tokens2", origin: "tokens2" }]);
        expect(shop.got).toEqual([]);
        const dismissed = h.call("dismiss", OWN, { ...own, route: "" });
        expect(h.answerTo(dismissed).map((a) => a.method)).toEqual(["ok"]);
    });

    it("with no page of the app open (it was closed meanwhile) fails, as before: the broker then ends the presentation and nothing is held", () => {
        const h = made();
        const id = h.call("present", OWN, { app: "tokens2", route: "request", request: ID, asker: "tokens2", origin: "tokens2" });
        const answer = h.answerTo(id);
        expect(answer.map((a) => a.method)).toEqual(["error"]);
        expect(JSON.parse(answer[0].json)).toBe("host: no page of tokens2 is open to decide this");
    });
});
