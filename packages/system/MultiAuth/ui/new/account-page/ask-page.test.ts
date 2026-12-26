// AUTH-MULTI'S ASK PAGE AND THE ACCOUNT'S RULE, drawn in happy-dom: the page's own module (../../site/ask.js) as it
// is, with the dock that frames it played.
//
// The page asks its service's plugin for the rule of the account it is asked about (`accountRule`) and says it over
// what the account is to send. THE PLUGIN HAS THREE ANSWERS, and each is said as what it is:
// - a rule: how many of its approvers must approve;
// - none (the account is not shown to whoever is signed in): its approvers decide;
// - THE READ FAILED, and the plugin says why in words. A FAILED READ IS NEVER "NO RULE": the page shows the plugin's
//   words in the rule's place, as they came. (It was caught, written to the console and drawn as no rule.) The way on
//   stays: the send goes by proposal either way.
/* eslint-disable @typescript-eslint/no-explicit-any */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const HOME = "https://home.psibase.localhost";
const ACCOUNT = "acme-treasury";
const PARENT = "alice";
const settle = async () => {
    for (let i = 0; i < 8; i++) await new Promise((done) => setTimeout(done, 0));
};
const page = () => document.getElementById("page")!;
const textOf = (what: string) => [...page().querySelectorAll<HTMLElement>(what)].map((node) => node.textContent);

/** What the dock was told, in order, by its type. */
let told: string[] = [];
/** The dock, played: it hands the whole when the page is ready, and says each action's line when it is asked. */
const dock = {
    postMessage: (message: any, origin: string) => {
        if (origin !== HOME || message?.dock !== 1) return;
        told.push(message.type);
        if (message.type === "wrap-ready") say({ type: "wrap-whole", account: ACCOUNT, parent: PARENT, actions: [{ sender: ACCOUNT, service: "tokens", method: "credit", rawData: "01" }] });
        if (message.type === "render-action") say({ type: "rendered", id: message.id, headline: "Send 5 tokens to bob", detail: null });
    },
};
const say = (data: Record<string, unknown>) => queueMicrotask(() => window.dispatchEvent(new MessageEvent("message", { origin: HOME, source: dock as any, data: { dock: 1, ...data } })));

/**
 * The page, framed by the dock and drawn, where the plugin answers `accountRule` as `rule` does. (The page's module
 * takes the whole once: each drawing is the module anew, with the stand-ins' world it is given anew.)
 */
const drawn = async (rule: () => Promise<unknown>) => {
    vi.resetModules();
    const { world } = (await import("./world")) as typeof import("./world");
    world.functionCall = async (call) => {
        if (call.service === "auth-multi" && call.plugin === "plugin" && call.intf === "api" && call.method === "accountRule" && call.params[0] === ACCOUNT) return rule();
        throw new Error(`not played: ${call.method}`);
    };
    await import("../../site/ask.js" as string);
    await settle();
};

const itself = window.parent;
beforeEach(() => {
    (window as any).happyDOM.setURL("https://auth-multi.psibase.localhost/ask.html?account=acme-treasury");
    (window as any).parent = dock;
    document.body.innerHTML = `<div class="frame"><div class="acct-page ask" id="page"><p class="dim">One moment…</p></div></div>`;
    told = [];
});
afterEach(() => {
    (window as any).parent = itself;
});

describe("auth-multi's ask page: the rule of the account it is asked about", () => {
    it("A RULE is said: how many of its approvers must approve, and who proposes", async () => {
        await drawn(async () => ({ needed: 2, approvers: 3, lifetime: 604800 }));
        expect([textOf("[data-rule]"), textOf("[data-unread]")]).toEqual([["2 of its 3 approvers must approve before this is sent. It is proposed by alice."], []]);
    });

    it("NO RULE (the account is not shown to whoever is signed in) is said as that: its approvers decide", async () => {
        await drawn(async () => undefined);
        expect([textOf("[data-rule]"), textOf("[data-unread]")]).toEqual([["It is proposed by alice; its approvers decide."], []]);
    });

    it("A READ THAT FAILED IS NOT NO RULE: the plugin's words are shown in the rule's place, as they came, and nothing is said of a rule", async () => {
        const WHY = "the rule of acme-treasury could not be read: the node answered 503 and said nothing";
        await drawn(async () => Promise.reject(Object.assign(new Error(WHY), { pluginId: { service: "auth-multi", plugin: "plugin" } })));
        expect([textOf("[data-unread]"), textOf("[data-rule]")]).toEqual([[WHY], []]);
        expect(page().textContent).not.toMatch(/approvers decide|must approve/);
    });

    it("the way on stays where the read failed, and who proposes is still said: the send goes by proposal either way", async () => {
        await drawn(async () => Promise.reject(new Error("the rule of acme-treasury could not be read: the node answered 503 and said nothing")));
        expect([textOf("h1"), textOf("[data-proposer]"), textOf("[data-whole] li b"), page().querySelector<HTMLButtonElement>('[data-do="continue"]')?.disabled]).toEqual([["acme-treasury sends by proposal"], ["It is proposed by alice."], ["Send 5 tokens to bob"], false]);
    });

    it.each([[new Error("")], [new Error("  ")], [undefined]])("a failure that came with no words (%o) is still a failed read: the page says so itself", async (thrown) => {
        await drawn(async () => Promise.reject(thrown));
        expect([textOf("[data-unread]"), textOf("[data-rule]")]).toEqual([["The rule of acme-treasury could not be read."], []]);
    });
});
