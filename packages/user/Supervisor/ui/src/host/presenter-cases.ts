// THE CASES EVERY PRESENTER PASSES (./presenter.ts): what the core does
// around its presenter is the same whichever one it has. Each presenter's
// own test file calls `presenterCases` with a way to make it and with a
// channel it shows approvals for, where it has one. Today: the headless
// presenter (presenter.test.ts). The dock's presenter, when it is built,
// runs these same cases.
import { describe, expect, it } from "vitest";

import type { HostCall, Outcome } from "./broker";
import { type Channel, ClientHost, type HostDeps, type Payload, REQUEST_WAITING, type SubmitRequest } from "./host";
import { memoryVouches } from "./vouches";
import type { Presenter, Shown } from "./presenter";

export type Made = {
    presenter: Presenter;
    /** A channel of app `app` that this presenter shows another app's approval page for; undefined: it has none (it never shows). */
    shows?: (app: string, send: (payload: Payload) => void) => Channel;
    /** A channel of app `app` that this presenter does NOT show for (an app's page on its own host). */
    plain: (app: string, send: (payload: Payload) => void) => Channel;
};

const ID = "0123456789abcdef0123456789abcdef";
const presentation = (id: string) => ({ app: "tokens", route: "request", request: id, asker: "shop", origin: "shop" });

/** The core with `made.presenter`, a recording of what the presenter was asked, and pages to attach. */
const core = (made: Made) => {
    const asked: string[] = [];
    const inner = made.presenter;
    const presenter: Presenter = {
        showsFor: (channel) => inner.showsFor(channel),
        showApproval(on, app, request, session) {
            const shown = inner.showApproval(on, app, request, session);
            asked.push(`show ${app} ${request} on ${(on as Shown).app}: ${shown}`);
            return shown;
        },
        endApproval(on, app, request, session) {
            asked.push(`end ${app} ${request} on ${(on as Shown).app}`);
            inner.endApproval(on, app, request, session);
        },
        askFirstWrite: (on, app, user) => inner.askFirstWrite(on, app, user),
        transaction: (on, told) => inner.transaction(on, told),
        account: (app, user) => inner.account(app, user),
    };
    const answers: { id: number; method: string; json: string }[] = [];
    const submitted: SubmitRequest[] = [];
    const enteredAsked: string[] = [];
    /** app -> who it is entered as, for the core's own check; an app not named is nobody's. */
    const entered: Record<string, string> = {};
    const host = new ClientHost({
        presenter,
        user: "alice",
        chain: "c0ffee",
        session: 7,
        vouches: memoryVouches(),
        submit: async (request: SubmitRequest) => (submitted.push(request), { id: "tx" }),
        enteredAs: async (app: string) => (enteredAsked.push(app), entered[app]),
        query: async () => new TextEncoder().encode("{}"),
        now: () => 0,
        setTimeout: () => undefined,
        clearTimeout: () => undefined,
        log: () => undefined,
    } as unknown as HostDeps);
    const h = host as unknown as {
        channels: Set<Channel>;
        open: Map<number, { channel: Channel; id: number }>;
        hostCall(call: HostCall): void;
        process(outcome: Outcome): void;
        answer(id: number, method: string, json: string): void;
        broker: unknown;
    };
    h.answer = (id, method, json) => void answers.push({ id, method, json });
    const attach = (make: (app: string, send: (payload: Payload) => void) => Channel, app: string) => {
        const got: Payload[] = [];
        const channel = make(app, (payload) => void got.push(payload));
        h.channels.add(channel);
        return { channel, got };
    };
    let last = 100;
    const call = (method: string, stamps: { app: string; origin: string; root: number }, args: unknown, extra: Partial<HostCall> = {}) => {
        const id = extra.notification ? 0 : ++last;
        h.hostCall({ from: stamps.app, notification: false, confirm: false, method, json: JSON.stringify(args), ...stamps, ...extra, id });
        return id;
    };
    return { host, h, asked, answers, submitted, entered, enteredAsked, attach, call, answerTo: (id: number) => answers.filter((a) => a.id === id) };
};

export const presenterCases = (name: string, make: () => Made) => {
    describe(`the core around a presenter: ${name}`, () => {
        it("for a page the presenter does not show for: another app's approval is NOT shown; the owning plugin is failed at once, the owning app's open pages get the hint, and the presenter is not asked to show anything", () => {
            const made = make();
            const c = core(made);
            const wallet = c.attach(made.plain, "tokens");
            const shop = c.attach(made.plain, "shop");
            c.h.open.set(5, { channel: shop.channel, id: 1 });
            const id = c.call("present", { app: "tokens", origin: "shop", root: 5 }, presentation(ID));
            expect(c.answerTo(id).map((a) => a.method)).toEqual(["error"]);
            expect(wallet.got.map((p) => p.kind === "event" && p.name)).toEqual([REQUEST_WAITING]);
            expect(shop.got).toEqual([]);
            expect(c.asked).toEqual([]);
        });

        it("the first-write question, the telling of a transaction and the account are the presenter's to answer; a presenter that has nobody to ask says so and nothing is told", async () => {
            const made = make();
            const page = made.plain("shop", () => undefined);
            const answer = await made.presenter.askFirstWrite(page, "shop", "alice");
            expect(["once", "always", "no", "not-asked"]).toContain(answer);
            expect(() => made.presenter.transaction(page, { app: "shop", id: "", block: 0 })).not.toThrow();
            const said = made.presenter.account("shop", "alice");
            expect(said === undefined || said === "alice").toBe(true);
        });

        // TWO APPS IN ONE CORE. One core serves every page of a user: under an app's own page that is one app, in the
        // dock it is one for each frame. Whichever opened first, a transaction is the app's whose page asked.
        for (const order of [["tokens", "shop"], ["shop", "tokens"]] as const)
            it(`two apps open in one core (${order.join(" first, then ")}): what shop's page asks to have signed is checked as SHOP's, with shop's own entry, and handed on with shop's channel; tokens being open, or entered, gives it nothing`, async () => {
                const made = make();
                const c = core(made);
                // (An app's own page under this presenter: in the dock a frame it shows for, elsewhere a plain page.)
                const pages = Object.fromEntries(order.map((app) => [app, c.attach(made.shows ?? made.plain, app)]));
                c.h.open.set(7, { channel: pages.tokens.channel, id: 1 });
                c.h.open.set(8, { channel: pages.shop.channel, id: 1 });
                const turns = () => new Promise((r) => setTimeout(r, 5));
                const submit = (service: string) => c.call("submit", { app: "shop", origin: "shop", root: 8 }, { actions: [{ service, method: "act", data: "010203" }] });
                // Shop is not entered, though tokens is: nothing of shop's is signed.
                c.entered.tokens = "alice";
                let id = submit("shop");
                await turns();
                expect(c.answerTo(id)[0]?.method).toBe("error");
                expect(c.answerTo(id)[0]?.json).toMatch(/not-signed-in: shop is not entered as alice/);
                expect(c.submitted).toEqual([]);
                expect(c.enteredAsked).toEqual(["shop"]);
                // Shop entered: its OWN action goes on, with shop's channel and no other.
                c.entered.shop = "alice";
                id = submit("shop");
                await turns();
                expect(c.submitted).toHaveLength(1);
                expect(c.submitted[0].channel).toBe(pages.shop.channel);
                expect(c.submitted[0].channel).not.toBe(pages.tokens.channel);
                expect(c.submitted[0].app).toBe("shop");
                // An action of tokens' service asked for by shop's page: refused, whichever opened first.
                id = submit("tokens");
                await turns();
                expect(c.answerTo(id)[0]?.method).toBe("error");
                expect(c.submitted).toHaveLength(1);
            });

        const shows = make().shows;
        const forShown = shows ? it : it.skip;

        forShown("for a page the presenter shows for: it is asked ONCE to show the owning app's page (the broker's stamp and that plugin's id), the plugin is answered that it is shown, and no hint is sent", () => {
            const made = make();
            const c = core(made);
            const wallet = c.attach(made.plain, "tokens");
            const shop = c.attach(made.shows!, "shop");
            c.h.open.set(5, { channel: shop.channel, id: 1 });
            const id = c.call("present", { app: "tokens", origin: "shop", root: 5 }, { ...presentation(ID), app: "evil", origin: "evil" });
            expect(c.answerTo(id)).toEqual([{ id, method: "ok", json: "null" }]);
            expect(c.asked).toEqual([`show tokens ${ID} on shop: true`]);
            expect(wallet.got).toEqual([]);
        });

        forShown("an id that is not in the form of one is not shown: the plugin is failed and the presenter is not asked", () => {
            const made = make();
            const c = core(made);
            const shop = c.attach(made.shows!, "shop");
            c.h.open.set(5, { channel: shop.channel, id: 1 });
            const id = c.call("present", { app: "tokens", origin: "shop", root: 5 }, presentation("../approve?x=1"));
            expect(c.answerTo(id).map((a) => a.method)).toEqual(["error"]);
            expect(c.asked).toEqual([]);
        });

        forShown("not for a notification, a request that is not open, or the owning app's own page: those are never the presenter's", () => {
            const made = make();
            const c = core(made);
            const shop = c.attach(made.shows!, "shop");
            c.attach(made.shows!, "tokens");
            c.h.open.set(5, { channel: shop.channel, id: 1 });
            c.call("present", { app: "tokens", origin: "shop", root: 5 }, presentation(ID), { notification: true });
            c.call("present", { app: "tokens", origin: "shop", root: 99 }, presentation(ID));
            c.call("present", { app: "tokens", origin: "tokens", root: 5 }, presentation(ID));
            expect(c.asked).toEqual([]);
        });

        forShown("when the owning plugin says the request is decided, the presenter is told ONCE to take it away, on the channel it was shown on; a second dismiss tells it nothing", () => {
            const made = make();
            const c = core(made);
            const shop = c.attach(made.shows!, "shop");
            c.h.open.set(5, { channel: shop.channel, id: 1 });
            c.call("present", { app: "tokens", origin: "shop", root: 5 }, presentation(ID));
            const own = { app: "tokens", origin: "tokens", root: 6 };
            c.call("dismiss", own, { app: "tokens", request: ID, route: "", asker: "", origin: "" });
            c.call("dismiss", own, { app: "tokens", request: ID, route: "", asker: "", origin: "" });
            expect(c.asked).toEqual([`show tokens ${ID} on shop: true`, `end tokens ${ID} on shop`]);
        });

        forShown("closed without deciding: taken only from the channel the request was shown on, and only once", () => {
            const made = make();
            const c = core(made);
            const shop = c.attach(made.shows!, "shop");
            const other = c.attach(made.shows!, "other");
            c.h.open.set(5, { channel: shop.channel, id: 1 });
            c.call("present", { app: "tokens", origin: "shop", root: 5 }, presentation(ID));
            const undecided: string[] = [];
            c.h.broker = { presentationUndecided: (app: string, request: string) => (undecided.push(`${app} ${request}`), undefined) };
            c.host.undecided(other.channel, "tokens", ID);
            expect(undecided).toEqual([]);
            c.host.undecided(shop.channel, "tokens", ID);
            c.host.undecided(shop.channel, "tokens", ID);
            expect(undecided).toEqual([`tokens ${ID}`]);
        });
    });
};
