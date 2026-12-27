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
import { record, utf8 } from "../../../../../../external/psio/js/src/types";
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
        inner.hostCall({ from: stamps.app, own: stamps.origin === stamps.app && stamps.root !== 0, notification: false, confirm: false, method, json: JSON.stringify(args), ...stamps, ...extra, id });
        return id;
    };
    const answerTo = (id: number) => answers.filter((a) => a.id === id);
    return { host, inner, page, call, answers, answerTo, logged };
};

/** The broker's `Presentation` for tokens's request `id`, asked by shop's plugin for shop's page. */
const presentation = (id: string) => ({ app: "tokens", route: "request", request: id, asker: "shop", origin: "shop" });
const ID = "0123456789abcdef0123456789abcdef";
const ACROSS = { app: "tokens", origin: "shop", root: 5 };
const OWN = { app: "tokens", origin: "tokens", root: 6 };

describe("present, for a request another app's page started", () => {
    it("is NOT presented though a page of the asked app is open: the plugin is answered at once with a failure, the open page is told the hint, the asking page nothing; a later dismiss is harmless", () => {
        const h = made();
        const wallet = h.page("tokens");
        const other = h.page("tokens");
        const shop = h.page("shop");
        const id = h.call("present", ACROSS, presentation(ID));
        // Answered in the same turn: nothing waits on a page.
        const answer = h.answerTo(id);
        expect(answer).toHaveLength(1);
        expect(answer[0].method).toBe("error");
        expect(JSON.parse(answer[0].json)).toMatch(/^host: tokens's page is not brought to the front from a page of shop/);
        // Every open page of the asked app is told, as an EVENT of the host's; none is told `present`.
        for (const told of [wallet.got, other.got]) {
            expect(told).toHaveLength(1);
            expect(told[0]).toEqual({ kind: "event", session: 7, name: REQUEST_WAITING, json: JSON.stringify({ route: "request", request: ID, asker: "shop", origin: "shop" }) });
        }
        expect(shop.got).toEqual([]);
        // The user decides later on the wallet's page: its plugin's `dismiss` is answered, and tells nobody anything.
        const dismissed = h.call("dismiss", OWN, { app: "tokens", request: ID, route: "", asker: "", origin: "" });
        expect(h.answerTo(dismissed)).toEqual([{ id: dismissed, method: "ok", json: "null" }]);
        h.call("dismiss", OWN, { app: "tokens", request: ID, route: "", asker: "", origin: "" }, { notification: true });
        expect(h.answers).toHaveLength(2);
        expect(wallet.got).toHaveLength(1);
        expect(shop.got).toEqual([]);
    });

    it("as this tree's broker hands it out (a notification: nothing to answer): the open page is told the hint and the host answers nothing", () => {
        const h = made();
        const wallet = h.page("tokens");
        h.call("present", ACROSS, presentation(ID), { notification: true });
        expect(h.answers).toEqual([]);
        expect(wallet.got.map((p) => p.kind === "event" && p.name)).toEqual([REQUEST_WAITING]);
    });

    it("sends only the packed host-owned hint to a typed page", () => {
        const h = made(), wallet = h.page("tokens");
        wallet.channel.packed = true;
        h.call("present", ACROSS, presentation(ID), { notification: true });
        const data = record("RequestWaiting", { route: utf8, request: utf8, asker: utf8, origin: utf8 });
        expect(wallet.got).toEqual([{
            kind: "event", session: 7, name: REQUEST_WAITING, json: "",
            packed: data.encodeChecked({ route: "request", request: ID, asker: "shop", origin: "shop" }),
        }]);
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
        const wallet = h.page("tokens");
        const shop = h.page("shop");
        // Arguments that name the asked app as the origin, or the asking app as the one to show.
        for (const args of [
            { ...presentation(ID), origin: "tokens" },
            { ...presentation(ID), app: "shop" },
            { ...presentation(ID), app: "shop", origin: "shop", asker: "tokens" },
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
        const wallet = h.page("tokens");
        h.call("present", ACROSS, {
            ...presentation(ID),
            // What is not the broker's record of who asked is not carried, wherever it came from.
            origin: "tokens",
            title: "Pay the shop",
            text: "the shop asks 5 psi",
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
        const wallet = h.page("tokens");
        const outside = (method: string) => ({ to: "tokens/view", from: "tokens", inReplyTo: null, method, json: "{}" });
        h.inner.process({ error: null, request: 0, hostCalls: [], log: [], nextDeadline: 0, outside: [outside(REQUEST_WAITING), outside("host:anything"), outside("balance_changed")] });
        expect(wallet.got).toEqual([{ kind: "event", session: 7, name: "balance_changed", json: "{}" }]);
        expect(h.logged.filter((l) => /a name of the host's own events/.test(l))).toHaveLength(2);
    });
});

describe("present, for a request the app's own page started", () => {
    it("is a real presentation, as before: every open page of the app is told `present` with who asked, and the plugin is answered ok (the broker then holds until dismiss)", () => {
        const h = made();
        const wallet = h.page("tokens");
        const shop = h.page("shop");
        const own = { app: "tokens", route: "request", request: ID, asker: "tokens", origin: "tokens" };
        const id = h.call("present", OWN, own);
        expect(h.answerTo(id)).toEqual([{ id, method: "ok", json: "null" }]);
        expect(wallet.got).toEqual([{ kind: "present", session: 7, route: "request", request: ID, asker: "tokens", origin: "tokens" }]);
        expect(shop.got).toEqual([]);
        const dismissed = h.call("dismiss", OWN, { ...own, route: "" });
        expect(h.answerTo(dismissed).map((a) => a.method)).toEqual(["ok"]);
    });

    it("with no page of the app open (it was closed meanwhile) fails, as before: the broker then ends the presentation and nothing is held", () => {
        const h = made();
        const id = h.call("present", OWN, { app: "tokens", route: "request", request: ID, asker: "tokens", origin: "tokens" });
        const answer = h.answerTo(id);
        expect(answer.map((a) => a.method)).toEqual(["error"]);
        expect(JSON.parse(answer[0].json)).toBe("host: no page of tokens is open to decide this");
    });
});

describe("present, for a request made through THE DOCK (gofractally/psibase#2444)", () => {
    /**
     * A page of `app` in the dock: its channel is the dock's (the frame said so from the page's origin), and A PAGE
     * (`Channel.page`, as the frame makes the channel of a page the dock carries). Only such a channel has another
     * app's page put over it; the dock's own channel to an app's plugin has not (host-reads-only.test.ts).
     */
    const docked = (h: ReturnType<typeof made>, app: string) => {
        const got: Payload[] = [];
        const channel: Channel = { app, shell: "home", page: true, send: (payload) => void got.push(payload) };
        h.inner.channels.add(channel);
        return { channel, got };
    };
    it("the dock is told, on the channel of the page that asked, whose approval page to put on top; the plugin is answered that it is shown; no hint is sent", () => {
        const h = made();
        const shop = docked(h, "shop");
        const wallet = docked(h, "tokens");
        h.inner.open.set(5, { channel: shop.channel, id: 1 });
        const id = h.call("present", ACROSS, presentation(ID));
        expect(h.answerTo(id)).toEqual([{ id, method: "ok", json: "null" }]);
        expect(shop.got).toEqual([{ kind: "dock-present", session: 7, app: "tokens", request: ID }]);
        expect(wallet.got).toEqual([]);
        // Decided: the plugin's `dismiss` takes the page down, on the same channel, once.
        h.call("dismiss", OWN, { app: "tokens", request: ID }, { notification: true });
        expect(shop.got[1]).toEqual({ kind: "dock-dismiss", session: 7, app: "tokens", request: ID });
        h.call("dismiss", OWN, { app: "tokens", request: ID }, { notification: true });
        expect(shop.got).toHaveLength(2);
    });
    it("only for a page in the dock, a request still open, a call handed out to be answered, and an id in the form of one", () => {
        const h = made();
        // A page of its own (no dock): as ever, not presented.
        const own = h.page("shop");
        h.inner.open.set(5, { channel: own.channel, id: 1 });
        expect(h.answerTo(h.call("present", ACROSS, presentation(ID)))[0].method).toBe("error");
        expect(own.got).toEqual([]);
        // In the dock, but the broker only told (a notification: the request was not carried as one to be shown).
        const g = made();
        const shop = docked(g, "shop");
        g.inner.open.set(5, { channel: shop.channel, id: 1 });
        g.call("present", ACROSS, presentation(ID), { notification: true });
        expect(shop.got).toEqual([]);
        // An id that is not one: refused, nothing told.
        const bad = g.answerTo(g.call("present", ACROSS, presentation("../approve.html?x=")));
        expect(bad[0].method).toBe("error");
        expect(shop.got).toEqual([]);
        // The page that asked is gone.
        g.inner.channels.delete(shop.channel);
        expect(g.answerTo(g.call("present", ACROSS, presentation(ID)))[0].method).toBe("error");
    });
    it("closed without deciding: taken only from the channel the request was shown on", () => {
        const h = made();
        const shop = docked(h, "shop");
        const other = docked(h, "symbol");
        h.inner.open.set(5, { channel: shop.channel, id: 1 });
        h.call("present", ACROSS, presentation(ID));
        const told: string[] = [];
        (h.inner as unknown as { broker: unknown }).broker = { presentationUndecided: (app: string, request: string) => (told.push(`${app} ${request}`), undefined) };
        h.host.undecided(other.channel, "tokens", ID);
        expect(told).toEqual([]);
        h.host.undecided(shop.channel, "tokens", ID);
        expect(told).toEqual([`tokens ${ID}`]);
        // Once: it is no longer shown.
        h.host.undecided(shop.channel, "tokens", ID);
        expect(told).toHaveLength(1);
    });
});

describe("ON A PAGE OF ITS OWN: the hop to the owning app's approval page, and back (WHO-NAVIGATES.md)", () => {
    const outside = (inReplyTo: number, text: string): Outcome => ({ log: [], outside: [{ to: "shop/view", inReplyTo, method: "error", json: JSON.stringify(text) }], hostCalls: [], error: null, request: 0 }) as unknown as Outcome;
    const refusal = `needs-user: tokens ${ID}: shop asks to move 1.0000 psi: that is yours to decide, in tokens`;
    const asking = () => {
        const h = made();
        const shop = h.page("shop");
        h.inner.open.set(5, { channel: shop.channel, id: 1 });
        // The broker told of the wallet's `present` on this chain (not shown: a notification), then the call ended.
        h.call("present", ACROSS, presentation(ID), { notification: true });
        h.inner.process(outside(5, refusal));
        const reply = shop.got.at(-1) as Extract<Payload, { kind: "reply"; ok: false }>;
        return { h, shop, reply };
    };
    it("ONE OUTCOME carries both, the reply first and the `present` after it, as the broker hands them out: the hop is offered all the same", () => {
        // (What the broker does: the plugin's `present` is a host call of the same pump that answers the asking
        // call with its `needs-user`. A host that answered the reply before it looked at the host calls offered no
        // hop, and the page showed the raw refusal with no button.)
        const h = made();
        const shop = h.page("shop");
        h.inner.open.set(5, { channel: shop.channel, id: 1 });
        const both = {
            log: [],
            outside: [{ to: "shop/view", inReplyTo: 5, method: "error", json: JSON.stringify(refusal) }],
            hostCalls: [{ id: 0, from: "tokens", app: "tokens", origin: "shop", root: 5, method: "present", json: JSON.stringify(presentation(ID)), notification: true, confirm: false }],
            error: null,
            request: 0,
        } as unknown as Outcome;
        h.inner.process(both);
        const reply = shop.got.find((p) => p.kind === "reply") as Extract<Payload, { kind: "reply"; ok: false }>;
        expect(reply.message).toBe(refusal);
        expect(reply.needsUser?.app).toBe("tokens");
        expect(reply.needsUser?.hop).toMatch(/^[0-9a-f]{32}$/);
        // And the hop leads where it should.
        h.host.proceed(shop.channel, reply.needsUser!.hop);
        expect(shop.got.at(-1)).toEqual({ kind: "go", app: "tokens", path: `/approve.html?request=${ID}&user=alice` });
        // The `present` itself was still carried out in its turn (the hint to open pages of the asked app), once,
        // and left nothing behind for a request that is over.
        expect((h.inner as unknown as { refused: Map<number, unknown> }).refused.size).toBe(0);
    });
    it("in one outcome, only a `present` that was not shown is noted: one handed out to be answered, one for the app's own page, one for a request that is not open, are not", () => {
        const h = made();
        const shop = h.page("shop");
        h.inner.open.set(5, { channel: shop.channel, id: 1 });
        const outcome = (call: object) =>
            ({ log: [], outside: [{ to: "shop/view", inReplyTo: 5, method: "error", json: JSON.stringify(refusal) }], hostCalls: [{ id: 0, from: "tokens", app: "tokens", origin: "shop", root: 5, method: "present", json: JSON.stringify(presentation(ID)), notification: true, confirm: false, ...call }], error: null, request: 0 }) as unknown as Outcome;
        for (const call of [{ origin: "tokens" }, { root: 99 }, { method: "dismiss" }, { json: "not json" }, { json: JSON.stringify(presentation("a b")) }]) {
            h.inner.open.set(5, { channel: shop.channel, id: 1 });
            shop.got.length = 0;
            h.inner.process(outcome(call));
            const reply = shop.got.find((p) => p.kind === "reply") as { needsUser?: unknown };
            expect(reply.needsUser, JSON.stringify(call)).toBeUndefined();
        }
    });
    it("the refusal carries the owning app (the broker's stamp) and a token; nothing of the request's id or of an address", () => {
        const { reply } = asking();
        expect(reply.ok).toBe(false);
        expect(reply.message).toBe(refusal);
        expect(reply.needsUser?.app).toBe("tokens");
        expect(reply.needsUser?.hop).toMatch(/^[0-9a-f]{32}$/);
        expect(reply.needsUser?.hop).not.toBe(ID);
    });
    it("nothing is offered for a refusal the host saw no `present` for, for another request's id, or for a failure that is not needs-user", () => {
        const h = made();
        const shop = h.page("shop");
        h.inner.open.set(5, { channel: shop.channel, id: 1 });
        h.inner.process(outside(5, refusal));
        expect((shop.got[0] as { needsUser?: unknown }).needsUser).toBeUndefined();
        h.inner.open.set(6, { channel: shop.channel, id: 2 });
        h.call("present", { ...ACROSS, root: 6 }, presentation(ID), { notification: true });
        h.inner.process(outside(6, `needs-user: tokens ${"f".repeat(32)}: another`));
        expect((shop.got[1] as { needsUser?: unknown }).needsUser).toBeUndefined();
        h.inner.open.set(7, { channel: shop.channel, id: 3 });
        h.call("present", { ...ACROSS, root: 7 }, presentation(ID), { notification: true });
        h.inner.process(outside(7, "declined: no"));
        expect((shop.got[2] as { needsUser?: unknown }).needsUser).toBeUndefined();
    });
    it("proceed: only the page it was offered to, once; it is told the owning app, a fixed path, that plugin's id and the host's user", () => {
        const { h, shop, reply } = asking();
        const other = h.page("symbol");
        h.host.proceed(other.channel, reply.needsUser!.hop);
        expect(other.got).toEqual([]);
        h.host.proceed(shop.channel, "0".repeat(32));
        expect(shop.got.filter((p) => p.kind === "go")).toEqual([]);
        h.host.proceed(shop.channel, reply.needsUser!.hop);
        expect(shop.got.at(-1)).toEqual({ kind: "go", app: "tokens", path: `/approve.html?request=${ID}&user=alice` });
        const before = shop.got.length;
        h.host.proceed(shop.channel, reply.needsUser!.hop);
        expect(shop.got).toHaveLength(before);
    });
    it("dismiss_to: taken on a chain the owning app's own page started; an app's name and a path, and nothing else", () => {
        const h = made();
        const wallet = h.page("tokens");
        h.inner.open.set(6, { channel: wallet.channel, id: 1 });
        const ok = h.call("dismiss_to", OWN, { request: ID, asker: "shop", back: "/cart?from=approve" });
        expect(h.answerTo(ok)[0].method).toBe("ok");
        expect(wallet.got).toEqual([{ kind: "go", app: "shop", path: "/cart?from=approve" }]);
        for (const bad of [
            { asker: "shop", back: "//evil.example/x" },
            { asker: "shop", back: "https://evil.example/x" },
            { asker: "shop", back: "/a\\b" },
            { asker: "shop", back: "cart" },
            { asker: "Shop", back: "/" },
            { asker: "shop.evil", back: "/" },
            { asker: "", back: "/" },
        ])
            expect(h.answerTo(h.call("dismiss_to", OWN, { request: ID, ...bad }))[0].method, JSON.stringify(bad)).toBe("error");
        // On a chain another app's page started: refused.
        expect(h.answerTo(h.call("dismiss_to", ACROSS, { request: ID, asker: "shop", back: "/" }))[0].method).toBe("error");
        expect(wallet.got).toHaveLength(1);
        // In the dock nobody navigates: answered, and the page is told nothing.
        const docked: Payload[] = [];
        const channel: Channel = { app: "tokens", shell: "home", send: (payload) => void docked.push(payload) };
        h.inner.channels.add(channel);
        h.inner.open.set(8, { channel, id: 1 });
        expect(h.answerTo(h.call("dismiss_to", { ...OWN, root: 8 }, { request: ID, asker: "shop", back: "/" }))[0].method).toBe("ok");
        expect(docked).toEqual([]);
    });
});

describe("the terminal page running in the dock: a channel the dock marked `terminal`", () => {
    it("no approval page is asked of the dock for it: another app's `present` on its chain is not shown, as on any page of its own", () => {
        const h = made();
        const got: Payload[] = [];
        const terminal: Channel = { app: "shop", shell: "home", terminal: true, send: (payload) => void got.push(payload) };
        h.inner.channels.add(terminal);
        h.inner.open.set(5, { channel: terminal, id: 1 });
        const id = h.call("present", ACROSS, presentation(ID));
        expect(h.answerTo(id)[0].method).toBe("error");
        expect(got).toEqual([]);
    });
    it("is served what only the terminal page is (which apps have a terminal view); an app's page in the dock is not", () => {
        const h = made();
        const term: Payload[] = [];
        const app: Payload[] = [];
        h.host.views({ app: "cli", shell: "home", terminal: true, send: (p) => void term.push(p) }, 1, []);
        h.host.views({ app: "tokens", shell: "home", send: (p) => void app.push(p) }, 2, ["tokens"]);
        h.host.viewModule({ app: "tokens", shell: "home", send: (p) => void app.push(p) }, 3);
        h.host.viewModule({ app: "cli", shell: "home", terminal: true, send: (p) => void term.push(p) }, 4);
        expect(app).toEqual([
            { kind: "views", id: 2, apps: [] },
            { kind: "view-module", id: 3, ok: false, message: "only the network's terminal page runs an app's terminal view" },
        ]);
        // (The terminal page's own channel is not the view of an app: it runs no view for itself.)
        expect(term.at(-1)).toEqual({ kind: "view-module", id: 4, ok: false, message: "only the network's terminal page runs an app's terminal view" });
    });
});
