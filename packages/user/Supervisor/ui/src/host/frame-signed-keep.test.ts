// THE SPACE THE RECORDS USE AND A CHANGE OF THE TWO SETTINGS, AT THE SUPERVISOR'S FRAME (frame.ts `handle`), with a
// person signed in to the dock and a page of an app that the dock carries: the space is answered to an app with
// leave; a change that lowers neither limit is taken at once; one that lowers a limit is put to the person by the
// dock and WAITS, and the dock's answer on that page's channel ends it. (When a change is asked and what each end
// comes to: signed-keep.test.ts. The dock's two answers: signed-reader.test.ts.)
import { CLIENT_PLUGIN_MESSAGE, CLIENT_PLUGIN_REQUEST } from "@psibase/common-lib/messaging";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

import type { Channel } from "./host";
import { KEEP_REFUSED } from "./signed-keep";
import { TAB_CEILING, TAB_QUOTA } from "./signed-rows";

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
const MIB = 1024 * 1024;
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
/** The dock carries a page of `app` on `channel`, that page is entered, and the app has leave to read (or not). */
const carry = async (app: string, channel: string, leave = true) => {
    dock(channel, { action: "open", view: app });
    dock(channel, { action: "session", id: 900 });
    await until(() => kinds(channel).some((p) => p.kind === "session" && p.user === "alice"));
    // (And the page is on its host: only then is it answered for.)
    for (let i = 0; i < 50; ++i) {
        dock(channel, { action: "signed", id: 901 + i, as: "nobody" });
        await turns();
        if (kinds(channel).some((p) => p.kind === "signed" && p.id === 901 + i && p.code === "another-account" && /not signed in as that account/.test(p.message))) break;
    }
    if (leave) await store.setReader(CHAIN, "alice", app, true);
    toDock.length = 0;
};
const answers = (channel: string, id: number) => kinds(channel).filter((p) => p.kind === "signed" && p.id === id);
const replies = (id: number) => toDock.filter((g) => g.message.id === id && g.message.action === "reply").map((g) => g.message);
const questions = (channel: string) => kinds(channel).filter((p) => p.kind === "dock-signed-keep");
/** This frame's own number, as its first question about the settings said it. */
let session: number | undefined;

describe("an app with leave, on a page the dock carries", () => {
    it("IS ANSWERED THE SPACE: the count, the settings that hold, the most the space may be set to here", async () => {
        const PAGE = "activity:1:main";
        await carry("activity", PAGE);
        dock(PAGE, { action: "signed", id: 1, as: "alice", space: true });
        await until(() => answers(PAGE, 1).length > 0);
        expect(answers(PAGE, 1)).toEqual([{ kind: "signed", id: 1, ok: true, space: { bytes: 0, rowBytes: 0, whole: 0, pruned: 0, remembered: 0, lines: 0, oldest: 0, keepDays: 0, quota: TAB_QUOTA, ceiling: TAB_CEILING } }]);
        // To the dock's window at the dock's origin, and nobody was asked anything.
        expect(toDock.every((g) => g.to === DOCK)).toBe(true);
        expect(kinds(PAGE).some((p) => p.kind === "dock-signed-keep" || p.kind === "dock-signed-ask")).toBe(false);
    });
    it("A CHANGE THAT LOWERS NEITHER LIMIT is taken at once: answered with the space as it then is, and the dock is asked nothing", async () => {
        const PAGE = "activity:1:main";
        dock(PAGE, { action: "signed", id: 2, as: "alice", keep: { keepDays: 0, quota: 512 * MIB } });
        await until(() => answers(PAGE, 2).length > 0);
        expect(answers(PAGE, 2)).toHaveLength(1);
        expect(answers(PAGE, 2)[0]).toMatchObject({ ok: true, space: { keepDays: 0, quota: 512 * MIB } });
        expect(questions(PAGE)).toEqual([]);
        expect((await store.space(CHAIN, "alice")).keep).toEqual({ keepDays: 0, quota: 512 * MIB });
    });
    it("A CHANGE THAT LOWERS A LIMIT IS PUT TO THE PERSON BY THE DOCK AND WAITS; the dock's yes on that page's channel writes it, and the request is answered", async () => {
        const PAGE = "activity:1:main";
        dock(PAGE, { action: "signed", id: 3, as: "alice", keep: { keepDays: 30, quota: 512 * MIB } });
        await until(() => questions(PAGE).length > 0);
        const asked = questions(PAGE)[0];
        expect(asked).toMatchObject({ kind: "dock-signed-keep", app: "activity", account: "alice", was: { keepDays: 0, quota: 512 * MIB }, asked: { keepDays: 30, quota: 512 * MIB }, removes: { toPruned: 0, toRemembered: 0, bytes: 0 } });
        expect(typeof asked.session === "number" && asked.session > 0 && typeof asked.ask === "number").toBe(true);
        session = asked.session;
        expect(toDock.every((g) => g.to === DOCK)).toBe(true);
        // The page is told its request waits, and nothing is written yet.
        expect(answers(PAGE, 3)).toEqual([{ kind: "signed", id: 3, asking: true }]);
        expect((await store.space(CHAIN, "alice")).keep).toEqual({ keepDays: 0, quota: 512 * MIB });
        // A second change of that app while the question is up is refused at once.
        dock(PAGE, { action: "signed", id: 4, as: "alice", keep: { keepDays: 7, quota: 512 * MIB } });
        await until(() => answers(PAGE, 4).length > 0);
        expect(answers(PAGE, 4)).toEqual([{ kind: "signed", id: 4, ok: false, code: "refused", message: KEEP_REFUSED.busy }]);
        expect(questions(PAGE)).toHaveLength(1);
        // Too soon is no answer, and neither is another question's number: it stays up.
        dock(PAGE, { action: "signed-keep-yes", id: 50, ask: asked.ask, shown_ms: 100 });
        dock(PAGE, { action: "signed-keep-yes", id: 51, ask: asked.ask + 100, shown_ms: 5000 });
        await until(() => replies(50).length > 0 && replies(51).length > 0);
        expect([replies(50)[0], replies(51)[0]]).toMatchObject([
            { ok: false, why: "too-soon" },
            { ok: false, why: "not-asked" },
        ]);
        expect(answers(PAGE, 3)).toHaveLength(1);
        // The person says yes.
        dock(PAGE, { action: "signed-keep-yes", id: 52, ask: asked.ask, shown_ms: 2400 });
        await until(() => answers(PAGE, 3).length > 1);
        expect(replies(52)[0]).toMatchObject({ type: CLIENT_PLUGIN_MESSAGE, channel: PAGE, action: "reply", ok: true });
        expect(answers(PAGE, 3)[1]).toMatchObject({ kind: "signed", id: 3, ok: true, space: { keepDays: 30, quota: 512 * MIB } });
        expect((await store.space(CHAIN, "alice")).keep).toEqual({ keepDays: 30, quota: 512 * MIB });
        // (The dock answered: it is not told that the question is over.)
        expect(kinds(PAGE).some((p) => p.kind === "dock-signed-keep-over")).toBe(false);
    });
    it("THE DOCK'S NO: refused, nothing is written, and for the next minute that app's change is refused without the person being asked", async () => {
        const PAGE = "activity:1:main";
        dock(PAGE, { action: "signed", id: 5, as: "alice", keep: { keepDays: 7, quota: 512 * MIB } });
        await until(() => questions(PAGE).length > 0);
        dock(PAGE, { action: "signed-keep-no", id: 60, ask: questions(PAGE)[0].ask });
        await until(() => answers(PAGE, 5).length > 1);
        expect(replies(60)[0]).toMatchObject({ ok: true });
        expect(answers(PAGE, 5)[1]).toEqual({ kind: "signed", id: 5, ok: false, code: "refused", message: KEEP_REFUSED.no });
        expect((await store.space(CHAIN, "alice")).keep).toEqual({ keepDays: 30, quota: 512 * MIB });
        toDock.length = 0;
        dock(PAGE, { action: "signed", id: 6, as: "alice", keep: { keepDays: 7, quota: 512 * MIB } });
        await until(() => answers(PAGE, 6).length > 0);
        expect(answers(PAGE, 6)).toEqual([{ kind: "signed", id: 6, ok: false, code: "refused", message: KEEP_REFUSED.quiet }]);
        expect(questions(PAGE)).toEqual([]);
    });
    it("THE PAGE'S CHANNEL CLOSES while the question is up: nothing is written, and an answer on the closed channel is not the dock's on a page it carries", async () => {
        const PAGE = "wallet:1:main";
        await carry("wallet", PAGE);
        dock(PAGE, { action: "signed", id: 1, as: "alice", keep: { keepDays: 1, quota: 512 * MIB } });
        await until(() => questions(PAGE).length > 0);
        const { ask } = questions(PAGE)[0];
        dock(PAGE, { action: "close" });
        await turns();
        expect(kinds(PAGE).some((p) => p.kind === "dock-signed-keep-over")).toBe(false);
        dock(PAGE, { action: "signed-keep-yes", id: 70, ask, shown_ms: 3000 });
        await until(() => replies(70).length > 0);
        expect(replies(70)[0]).toMatchObject({ ok: false, why: "not-the-dock" });
        expect((await store.space(CHAIN, "alice")).keep).toEqual({ keepDays: 30, quota: 512 * MIB });
        // The app's page comes up again on a new channel: its change is a question of its own, put on THAT channel
        // (one left up on the closed channel would have refused it as already open).
        const NEXT = "wallet:2:main";
        await carry("wallet", NEXT);
        dock(NEXT, { action: "signed", id: 1, as: "alice", keep: { keepDays: 1, quota: 512 * MIB } });
        await until(() => questions(NEXT).length > 0);
        expect(questions(NEXT)).toHaveLength(1);
        dock(NEXT, { action: "signed-keep-no", id: 71, ask: questions(NEXT)[0].ask });
        await until(() => replies(71).length > 0);
    });
});

describe("what is said of the storage", () => {
    it("is the browser's word at this frame: where it keeps the storage the space says so, and there is no most", async () => {
        const PAGE = "activity:1:main";
        Object.defineProperty(navigator, "storage", { configurable: true, value: { persisted: async () => true } });
        try {
            dock(PAGE, { action: "signed", id: 7, as: "alice", space: true });
            await until(() => answers(PAGE, 7).length > 0);
            expect(answers(PAGE, 7)).toMatchObject([{ ok: true, space: { kept: true, ceiling: 0, keepDays: 30, quota: 512 * MIB } }]);
        } finally {
            Object.defineProperty(navigator, "storage", { configurable: true, value: undefined });
        }
        dock(PAGE, { action: "signed", id: 8, as: "alice", space: true });
        await until(() => answers(PAGE, 8).length > 0);
        expect(answers(PAGE, 8)[0].space).toMatchObject({ ceiling: TAB_CEILING });
        expect("kept" in answers(PAGE, 8)[0].space).toBe(false);
    });
});

describe("a page that closes before its question could be put", () => {
    it("leaves no question up: the app's next page is asked on its own channel", async () => {
        const PAGE = "teams:1:main";
        await carry("teams", PAGE);
        // (The change and the close arrive one after the other, before the frame has read anything for the first.)
        dock(PAGE, { action: "signed", id: 1, as: "alice", keep: { keepDays: 1, quota: 512 * MIB } });
        dock(PAGE, { action: "close" });
        await turns();
        await turns();
        expect(questions(PAGE)).toEqual([]);
        const NEXT = "teams:2:main";
        await carry("teams", NEXT);
        dock(NEXT, { action: "signed", id: 1, as: "alice", keep: { keepDays: 1, quota: 512 * MIB } });
        await until(() => questions(NEXT).length > 0 || answers(NEXT, 1).some((p) => "ok" in p));
        expect(questions(NEXT)).toHaveLength(1);
        dock(NEXT, { action: "signed-keep-no", id: 75, ask: questions(NEXT)[0].ask });
        await until(() => replies(75).length > 0);
    });
});

describe("an app with no leave", () => {
    it("is put to the person for the leave as for a reading, and is told nothing of the space until they give it", async () => {
        const PAGE = "forum:1:main";
        await carry("forum", PAGE, false);
        dock(PAGE, { action: "signed", id: 1, as: "alice", space: true });
        await until(() => kinds(PAGE).some((p) => p.kind === "dock-signed-ask"));
        expect(answers(PAGE, 1)).toEqual([{ kind: "signed", id: 1, asking: true }]);
        // (Both kinds of question say this frame's one number.)
        expect(session).toBeGreaterThan(0);
        expect(kinds(PAGE).find((p) => p.kind === "dock-signed-ask").session).toBe(session);
        dock(PAGE, { action: "signed-deny", id: 80, app: "forum" });
        await until(() => answers(PAGE, 1).length > 1);
        expect(answers(PAGE, 1)[1]).toMatchObject({ ok: false, code: "no-leave" });
        // And a change of the settings from it changes nothing and asks nobody about them.
        dock(PAGE, { action: "signed", id: 2, as: "alice", keep: { keepDays: 1, quota: 1 } });
        await until(() => answers(PAGE, 2).length > 0);
        expect(answers(PAGE, 2)).toEqual([expect.objectContaining({ ok: false, code: "no-leave" })]);
        expect(questions(PAGE)).toEqual([]);
        expect((await store.space(CHAIN, "alice")).keep).toEqual({ keepDays: 30, quota: 512 * MIB });
    });
});

describe("an app the person gives leave on the question", () => {
    it("is answered what it asked for then: the space, and a change of the settings that lowers nothing", async () => {
        for (const [app, more, expected] of [
            ["notes", { space: true }, { keepDays: 30, quota: 512 * MIB }],
            ["diary", { keep: { keepDays: 30, quota: 520 * MIB } }, { keepDays: 30, quota: 520 * MIB }],
        ] as const) {
            const PAGE = `${app}:1:main`;
            await carry(app, PAGE, false);
            dock(PAGE, { action: "signed", id: 1, as: "alice", ...more });
            await until(() => kinds(PAGE).some((p) => p.kind === "dock-signed-ask"));
            expect(answers(PAGE, 1), app).toEqual([{ kind: "signed", id: 1, asking: true }]);
            dock(PAGE, { action: "signed-allow", id: 85, app, asked: { app, shown_ms: 2400 } });
            await until(() => answers(PAGE, 1).length > 1);
            expect(answers(PAGE, 1)[1], app).toMatchObject({ ok: true, space: expected });
            expect(questions(PAGE), app).toEqual([]);
        }
        expect((await store.space(CHAIN, "alice")).keep).toEqual({ keepDays: 30, quota: 520 * MIB });
    });
});

describe("a page the dock does not carry", () => {
    it("is answered the space with leave, and a change that lowers nothing; one that lowers a limit is refused: there is nobody to ask", async () => {
        const got: { message: any; to: string }[] = [];
        const page = { postMessage: (message: unknown, to: string) => void got.push({ message, to }) } as unknown as Window;
        const send = (more: object) => handle({ data: { type: CLIENT_PLUGIN_REQUEST, channel: "c", ...more }, origin: `https://ledger.${NETWORK}`, source: page } as unknown as MessageEvent);
        const said = (id: number) => got.filter((g) => g.message.payload?.kind === "signed" && g.message.payload.id === id).map((g) => g.message.payload);
        await store.setReader(CHAIN, "alice", "ledger", true);
        send({ action: "open" });
        send({ action: "session", id: 1 });
        await until(() => got.some((g) => g.message.payload?.kind === "session" && g.message.payload.user === "alice"));
        let last: any;
        for (let i = 0; i < 50 && last?.ok !== true; ++i) {
            send({ action: "signed", id: 10 + i, as: "alice", space: true });
            await turns();
            last = got.filter((g) => g.message.payload?.kind === "signed").at(-1)?.message.payload;
        }
        expect(last).toMatchObject({ ok: true, space: { keepDays: 30, quota: 520 * MIB } });
        send({ action: "signed", id: 200, as: "alice", keep: { keepDays: 30, quota: 600 * MIB } });
        await until(() => said(200).length > 0);
        expect(said(200)).toMatchObject([{ ok: true, space: { quota: 600 * MIB } }]);
        send({ action: "signed", id: 201, as: "alice", keep: { keepDays: 29, quota: 600 * MIB } });
        await until(() => said(201).length > 0);
        expect(said(201)).toEqual([{ kind: "signed", id: 201, ok: false, code: "refused", message: KEEP_REFUSED.nobody }]);
        expect(got.some((g) => g.message.payload?.kind === "dock-signed-keep") || toDock.some((g) => g.message.payload?.kind === "dock-signed-keep")).toBe(false);
        expect((await store.space(CHAIN, "alice")).keep).toEqual({ keepDays: 30, quota: 600 * MIB });
    });
});
