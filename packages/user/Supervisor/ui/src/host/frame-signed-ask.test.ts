// THE QUESTION "MAY THIS APP READ WHAT YOU SENT?", AT THE SUPERVISOR'S FRAME (frame.ts `handle`), with a person
// signed in to the dock and a page of an app that the dock carries: the first reading is put to the person by the
// dock and WAITS; the dock's answer on that page's channel is the line; and the reading is then answered. (When a
// question is put and what ends it: signed-ask.test.ts. The dock's actions: signed-reader.test.ts.)
import { CLIENT_PLUGIN_MESSAGE, CLIENT_PLUGIN_REQUEST, isClientPluginRequest } from "@psibase/common-lib/messaging";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

import type { Channel } from "./host";
import { ASK_AGAIN_MS } from "./signed-ask";

vi.mock("./worker.ts?worker&url", () => ({ default: "worker.js" }));
vi.mock("./deps", () => ({ makeDeps: async (given: unknown) => given }));
vi.mock("./host", async (original) => ({
    ...(await original<typeof import("./host")>()),
    ClientHost: class {
        attach(_channel: Channel) {}
        detach() {}
        notBelow() {}
        end() {}
    },
}));
// WHO IS SIGNED IN is the key store's record: here the dock, and every app, is entered as alice.
vi.mock("./session-reader", async (original) => ({
    ...(await original<typeof import("./session-reader")>()),
    readSession: async () => ({ ok: true, session: { user: "alice", accounts: ["alice"] }, names: undefined }),
}));

const NETWORK = "net.example:8443";
const DOCK = `https://home.${NETWORK}`;
const CHAIN = "c0ffee";
const turns = () => new Promise((r) => setTimeout(r, 20));
const until = async (there: () => boolean) => {
    for (let i = 0; i < 250 && !there(); ++i) await turns();
};

/** What the frame posted to the dock's top window (this frame's parent and top: here, the test's own window). */
const toDock: { message: any; to: string }[] = [];
const kinds = (channel: string) => toDock.filter((g) => g.message.channel === channel && g.message.payload).map((g) => g.message.payload);
let handle: (event: MessageEvent) => void;
let store: Awaited<ReturnType<typeof import("./signed-rows")["browserSigned"]>>;
beforeAll(async () => {
    (window as unknown as { happyDOM: { setURL(url: string): void } }).happyDOM.setURL(`https://supervisor.${NETWORK}/host.html?host=frame`);
    Object.defineProperty(window, "origin", { configurable: true, value: `https://supervisor.${NETWORK}` });
    vi.spyOn(window, "postMessage").mockImplementation(((message: unknown, to: string) => void toDock.push({ message, to })) as never);
    const { createClientPluginHost } = await import("./frame");
    handle = createClientPluginHost({ identity: async () => ({ user: undefined, token: undefined }), submit: async () => ({ block: 0, floor: 0 }) }, Promise.resolve(CHAIN)).handle;
    store = (await import("./signed-rows")).browserSigned();
});
beforeEach(() => void (toDock.length = 0));

/** A message from the dock's top page. */
const dock = (channel: string, more: object) => handle({ data: { type: CLIENT_PLUGIN_REQUEST, channel, ...more }, origin: DOCK, source: window } as unknown as MessageEvent);
/** The dock carries a page of `app` on `channel`, and that page is entered (it is answered who is signed in). */
const carry = async (app: string, channel: string) => {
    dock(channel, { action: "open", view: app });
    dock(channel, { action: "session", id: 900 });
    await until(() => kinds(channel).some((p) => p.kind === "session" && p.user === "alice"));
    // (And the page is on its host: only then is it read for.)
    for (let i = 0; i < 50; ++i) {
        dock(channel, { action: "signed", id: 901 + i, as: "nobody" });
        await turns();
        if (kinds(channel).some((p) => p.kind === "signed" && p.id === 901 + i && p.code === "another-account" && /not signed in as that account/.test(p.message))) break;
    }
    toDock.length = 0;
};
const answers = (channel: string, id: number) => kinds(channel).filter((p) => p.kind === "signed" && p.id === id);

describe("the first reading of an app the dock carries", () => {
    it("`ask` is a mark of the page's request, true or absent", () => {
        const ask = (more: object) => isClientPluginRequest({ type: CLIENT_PLUGIN_REQUEST, channel: "c", action: "signed", id: 1, as: "alice", ...more });
        expect(ask({ ask: true })).toBe(true);
        expect(ask({ ask: false })).toBe(false);
        expect(ask({ ask: "yes" })).toBe(false);
    });
    it("IS PUT TO THE PERSON BY THE DOCK AND WAITS; the dock's Allow on that page's channel is the leave, and the reading is answered", async () => {
        const PAGE = "activity:1:main";
        await carry("activity", PAGE);
        dock(PAGE, { action: "signed", id: 1, as: "alice" });
        await until(() => kinds(PAGE).some((p) => p.kind === "dock-signed-ask"));
        const asked = kinds(PAGE).find((p) => p.kind === "dock-signed-ask");
        expect(asked).toMatchObject({ kind: "dock-signed-ask", app: "activity" });
        expect(typeof asked.session === "number" && typeof asked.ask === "number").toBe(true);
        // Told to the dock's window at the dock's origin, on the page's channel, and to nobody else.
        expect(toDock.every((g) => g.to === DOCK)).toBe(true);
        // The page is told its request waits, and is not answered yet.
        expect(answers(PAGE, 1)).toEqual([{ kind: "signed", id: 1, asking: true }]);
        // A second reading joins the same question.
        dock(PAGE, { action: "signed", id: 2, as: "alice", limit: 5 });
        await until(() => answers(PAGE, 2).length > 0);
        expect(answers(PAGE, 2)).toEqual([{ kind: "signed", id: 2, asking: true }]);
        expect(kinds(PAGE).filter((p) => p.kind === "dock-signed-ask")).toHaveLength(1);
        // Too soon is no answer: the question stays up.
        dock(PAGE, { action: "signed-allow", id: 50, app: "activity", asked: { app: "activity", shown_ms: 100 } });
        await until(() => toDock.some((g) => g.message.id === 50));
        expect(toDock.find((g) => g.message.id === 50)!.message).toMatchObject({ ok: false, why: "too-soon" });
        expect(answers(PAGE, 1)).toHaveLength(1);
        // The person presses Allow.
        dock(PAGE, { action: "signed-allow", id: 51, app: "activity", asked: { app: "activity", shown_ms: 2400 } });
        await until(() => answers(PAGE, 1).length > 1 && answers(PAGE, 2).length > 1);
        expect(toDock.find((g) => g.message.id === 51)!.message).toMatchObject({ type: CLIENT_PLUGIN_MESSAGE, channel: PAGE, action: "reply", ok: true });
        expect(answers(PAGE, 1)[1]).toEqual({ kind: "signed", id: 1, ok: true, rows: [], more: false });
        expect(answers(PAGE, 2)[1]).toEqual({ kind: "signed", id: 2, ok: true, rows: [], more: false });
        expect(kinds(PAGE).filter((p) => p.kind === "dock-signed-over")).toEqual([{ kind: "dock-signed-over", session: asked.session, ask: asked.ask }]);
        expect(await store.reader(CHAIN, "alice", "activity")).toMatchObject({ allowed: true });
        // From then on a reading asks nobody.
        toDock.length = 0;
        dock(PAGE, { action: "signed", id: 3, as: "alice" });
        await until(() => answers(PAGE, 3).length > 0);
        expect(answers(PAGE, 3)).toEqual([{ kind: "signed", id: 3, ok: true, rows: [], more: false }]);
        expect(kinds(PAGE).some((p) => p.kind === "dock-signed-ask")).toBe(false);
    });
    it("NOT NOW is a line that says no: the reading is answered `no-leave`, the app is listed, and it is not asked for again of the supervisor's own accord", async () => {
        const PAGE = "wallet:1:main";
        await carry("wallet", PAGE);
        dock(PAGE, { action: "signed", id: 1, as: "alice" });
        await until(() => kinds(PAGE).some((p) => p.kind === "dock-signed-ask"));
        dock(PAGE, { action: "signed-deny", id: 60, app: "wallet" });
        await until(() => answers(PAGE, 1).length > 1);
        expect(answers(PAGE, 1)[1]).toMatchObject({ kind: "signed", id: 1, ok: false, code: "no-leave" });
        // The dock's settings list it, with no leave.
        dock("dock", { action: "signed-list", id: 61 });
        await until(() => toDock.some((g) => g.message.id === 61));
        const listed = toDock.find((g) => g.message.id === 61)!.message;
        expect(listed.ok && listed.apps.map((a: { app: string; allowed: boolean }) => [a.app, a.allowed])).toContainEqual(["wallet", false]);
        // Read again, with no press: answered at once, and nothing is put to the person.
        toDock.length = 0;
        dock(PAGE, { action: "signed", id: 2, as: "alice" });
        await until(() => answers(PAGE, 2).length > 0);
        expect(answers(PAGE, 2)).toHaveLength(1);
        expect(answers(PAGE, 2)[0]).toMatchObject({ ok: false, code: "no-leave" });
        // Saying it follows a press, within the minute after the no: the same.
        dock(PAGE, { action: "signed", id: 3, as: "alice", ask: true });
        await until(() => answers(PAGE, 3).length > 0);
        expect(answers(PAGE, 3)[0]).toMatchObject({ ok: false, code: "no-leave" });
        expect(kinds(PAGE).some((p) => p.kind === "dock-signed-ask")).toBe(false);
        // MORE THAN A MINUTE AFTER THE NO: a reading with no press still asks nobody...
        const real = Date.now;
        const later = vi.spyOn(Date, "now").mockImplementation(() => real() + ASK_AGAIN_MS + 1000);
        try {
            dock(PAGE, { action: "signed", id: 5, as: "alice" });
            await until(() => answers(PAGE, 5).length > 0);
            expect(answers(PAGE, 5)).toHaveLength(1);
            expect(answers(PAGE, 5)[0]).toMatchObject({ ok: false, code: "no-leave" });
            expect(kinds(PAGE).some((p) => p.kind === "dock-signed-ask")).toBe(false);
            // ...and one that says it follows the person's press is put to them once more.
            dock(PAGE, { action: "signed", id: 6, as: "alice", ask: true });
            await until(() => kinds(PAGE).some((p) => p.kind === "dock-signed-ask"));
            expect(answers(PAGE, 6)).toEqual([{ kind: "signed", id: 6, asking: true }]);
            dock(PAGE, { action: "signed-deny", id: 63, app: "wallet" });
            await until(() => answers(PAGE, 6).length > 1);
            expect(answers(PAGE, 6)[1]).toMatchObject({ ok: false, code: "no-leave" });
        } finally {
            later.mockRestore();
        }
        // The switch in the dock's settings gives it, with no question; the next reading is answered.
        dock("dock", { action: "signed-allow", id: 62, app: "wallet", asked: { app: "wallet", shown_ms: 3000 } });
        await until(() => toDock.some((g) => g.message.id === 62));
        expect(toDock.find((g) => g.message.id === 62)!.message).toMatchObject({ ok: true });
        dock(PAGE, { action: "signed", id: 4, as: "alice" });
        await until(() => answers(PAGE, 4).length > 0);
        expect(answers(PAGE, 4)[0]).toMatchObject({ ok: true, rows: [] });
    });
    it("THE PAGE'S CHANNEL CLOSES while the question is up: nothing is written, and the page's next channel is asked for afresh", async () => {
        const PAGE = "teams:1:main";
        await carry("teams", PAGE);
        dock(PAGE, { action: "signed", id: 1, as: "alice" });
        await until(() => kinds(PAGE).some((p) => p.kind === "dock-signed-ask"));
        dock(PAGE, { action: "close" });
        await turns();
        expect(await store.reader(CHAIN, "alice", "teams")).toBeUndefined();
        expect(kinds(PAGE).some((p) => p.kind === "dock-signed-over")).toBe(false);
        // An answer on the channel that closed is not the dock's on a page it carries.
        dock(PAGE, { action: "signed-allow", id: 70, app: "teams", asked: { app: "teams", shown_ms: 3000 } });
        await until(() => toDock.some((g) => g.message.id === 70));
        expect(toDock.find((g) => g.message.id === 70)!.message).toMatchObject({ ok: false, why: "not-the-dock" });
        expect(await store.reader(CHAIN, "alice", "teams")).toBeUndefined();
        // The app's page comes up again on a new channel: its reading is a question of its own, put on THAT channel
        // (a question left up on the closed one would have swallowed it, and the person would never be asked).
        const NEXT = "teams:2:main";
        await carry("teams", NEXT);
        dock(NEXT, { action: "signed", id: 1, as: "alice" });
        await until(() => kinds(NEXT).some((p) => p.kind === "dock-signed-ask"));
        expect(kinds(NEXT).filter((p) => p.kind === "dock-signed-ask")).toHaveLength(1);
        expect(kinds(NEXT).find((p) => p.kind === "dock-signed-ask").ask).toBeGreaterThan(0);
    });
});

describe("a page the dock does not carry", () => {
    it("is never asked for: at its own address a reading with no leave is answered `no-leave` at once, whatever it says of a press", async () => {
        const got: { message: any; to: string }[] = [];
        const page = { postMessage: (message: unknown, to: string) => void got.push({ message, to }) } as unknown as Window;
        const send = (more: object) => handle({ data: { type: CLIENT_PLUGIN_REQUEST, channel: "c", ...more }, origin: `https://forum.${NETWORK}`, source: page } as unknown as MessageEvent);
        send({ action: "open" });
        send({ action: "session", id: 1 });
        await until(() => got.some((g) => g.message.payload?.kind === "session" && g.message.payload.user === "alice"));
        let last: any;
        for (let i = 0; i < 50 && last?.code !== "no-leave"; ++i) {
            send({ action: "signed", id: 10 + i, as: "alice", ask: true });
            await turns();
            last = got.filter((g) => g.message.payload?.kind === "signed").at(-1)?.message.payload;
        }
        expect(last).toMatchObject({ ok: false, code: "no-leave" });
        expect(got.some((g) => g.message.payload?.kind === "dock-signed-ask" || g.message.payload?.asking)).toBe(false);
        expect(toDock.some((g) => g.message.payload?.kind === "dock-signed-ask")).toBe(false);
        expect(await store.reader(CHAIN, "alice", "forum")).toBeUndefined();
    });
});

describe("a frame that shows one stored action (the dock's channel `show/<ticket>`)", () => {
    it("is never asked for either, though the dock names its channel for an app: with no leave its request is answered `no-leave` at once, whatever it says of a press, and nothing is put to the person; a page of the same app that the dock carries is asked for", async () => {
        const [SHOWS, PAGE] = ["show/7", "shop:1:main"];
        const asked = (channel: string) => kinds(channel).filter((p) => p.kind === "dock-signed-ask").length;
        await carry("shop", SHOWS);
        dock(SHOWS, { action: "signed", id: 1, as: "alice", ask: true });
        await until(() => answers(SHOWS, 1).length > 0);
        const shown = [answers(SHOWS, 1).map((p) => ({ asking: p.asking, ok: p.ok, code: p.code })), asked(SHOWS)];
        // (The difference: the same request of the app's page under the dock waits on the question.)
        await carry("shop", PAGE);
        dock(PAGE, { action: "signed", id: 2, as: "alice", ask: true });
        await until(() => answers(PAGE, 2).length > 0);
        expect([shown, answers(PAGE, 2), asked(PAGE), asked(SHOWS)]).toEqual([[[{ asking: undefined, ok: false, code: "no-leave" }], 0], [{ kind: "signed", id: 2, asking: true }], 1, 0]);
    });
});
