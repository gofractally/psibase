// @vitest-environment node
// A plugin's question to the person (`host::ask`) in a browser (ask.ts; ../../../DOCK-APPS.md, section 12): the
// dock is asked to open a modal on the asking app's own dialog page, that page (and no other) is handed the
// question when it says it is ready, and its answer (and no other page's) decides. What the plugin is answered,
// what the dock is told, and what every other page is NOT told.
import { describe, expect, it } from "vitest";

import { CLIENT_PLUGIN_MESSAGE, CLIENT_PLUGIN_REQUEST, isClientPluginRequest } from "@psibase/common-lib/messaging";

import {
    ASKS_A_MINUTE,
    ASK_DATA_MOST,
    ASK_READY_MS,
    ASK_TEXT_MOST,
    ASK_WAIT_MS,
    type AskPage,
    type AskPayload,
    type AskQuestion,
    type Asked,
    DECLINED,
    type DockPort,
    NO_SURFACE,
    type PageAskerDeps,
    isDockAskSaid,
    pageAsker,
} from "./ask";
import type { HostCall } from "./broker";
import { type Channel, ClientHost, type HostDeps, type Payload } from "./host";
import { type FromHost, type Port, type ToHost, memoryPorts, remoteHost, serveHost } from "./remote";

const MINE = "https://supervisor.net.example";
const DOCK = "https://home.net.example";
/** Today's sentence, word for word: plugins and pages match on it. */
const TODAY = "declined: this client cannot ask that question yet";

const settle = async () => {
    for (let i = 0; i < 20; ++i) await Promise.resolve();
};

/** A clock the test moves: timers run when their time has come, in order. */
const clock = () => {
    let now = 1_000_000;
    let n = 0;
    const timers = new Map<number, { at: number; run(): void }>();
    return {
        now: () => now,
        setTimeout: (run: () => void, ms: number) => (timers.set(++n, { at: now + ms, run }), n),
        clearTimeout: (handle: unknown) => void timers.delete(handle as number),
        pass(ms: number) {
            const until = now + ms;
            for (;;) {
                const due = [...timers].filter(([, t]) => t.at <= until).sort((a, b) => a[1].at - b[1].at)[0];
                if (!due) break;
                timers.delete(due[0]);
                now = due[1].at;
                due[1].run();
            }
            now = until;
        },
    };
};

type TestPage = AskPage & { got: AskPayload[] };

/** A frame of the supervisor under the dock's top page, the dock's port, and pages the dock carries. */
const made = (over: Partial<PageAskerDeps> = {}) => {
    const time = clock();
    const top = { name: "top" };
    const toDock: unknown[] = [];
    const dock: DockPort = { origin: DOCK, window: top, post: (message) => void toDock.push(message) };
    const asker = pageAsker({ mine: MINE, frame: { parent: top, top }, dock: () => dock, ...time, ...over });
    const page = (app: string, docked = true): TestPage => {
        const got: AskPayload[] = [];
        return { app, docked, send: (payload) => void got.push(payload), got };
    };
    /** Asks, and holds what came of it (`out` undefined: the plugin still waits). */
    const ask = (question: AskQuestion, from: AskPage) => {
        const held: { out: Asked | undefined } = { out: undefined };
        void asker.ask(question, from).then((outcome) => (held.out = outcome));
        return held;
    };
    const dockSays = (body: object, from: { origin?: string; source?: unknown; channel?: string } = {}) =>
        asker.dockSaid({
            origin: from.origin ?? DOCK,
            source: "source" in from ? from.source : top,
            data: { type: CLIENT_PLUGIN_REQUEST, channel: from.channel ?? "dock/chat", ...body },
        });
    const opened = (id: number, from?: Parameters<typeof dockSays>[1]) => dockSays({ action: "ask-opened", id, ok: true }, from);
    return { time, top, toDock, dock, asker, page, ask, dockSays, opened };
};

const Q: AskQuestion = { asker: "files", text: "Replace notes.txt?" };
const openMessage = (id: number, asker = "files", page = "chat") => ({
    type: CLIENT_PLUGIN_MESSAGE,
    channel: `dock/${page}`,
    action: "ask-open",
    id,
    asker,
    page,
    payload: { kind: "ask-open", id, asker, page },
});
const doneMessage = (id: number, page = "chat") => ({ type: CLIENT_PLUGIN_MESSAGE, channel: `dock/${page}`, action: "ask-done", id, payload: { kind: "ask-done", id } });

describe("a plugin's question: the messages", () => {
    it("the dock's two words are their own messages with a numbered id, and none of the page library's requests; a page's two are the page library's", () => {
        for (const action of ["ask-opened", "ask-dismissed"]) {
            const m = { type: CLIENT_PLUGIN_REQUEST, channel: "dock/chat", action, id: 1, ok: true };
            expect(isDockAskSaid(m)).toBe(true);
            expect(isClientPluginRequest(m)).toBe(false);
        }
        expect(isDockAskSaid({ type: CLIENT_PLUGIN_REQUEST, channel: "dock/chat", action: "ask-opened", ok: true })).toBe(false);
        expect(isDockAskSaid({ type: CLIENT_PLUGIN_MESSAGE, channel: "dock/chat", action: "ask-opened", id: 1, ok: true })).toBe(false);
        expect(isDockAskSaid({ type: CLIENT_PLUGIN_REQUEST, channel: "dock/chat", action: "ask-answer", id: 1, answer: "yes" })).toBe(false);
        expect(isDockAskSaid(null)).toBe(false);
        expect(isClientPluginRequest({ type: CLIENT_PLUGIN_REQUEST, channel: "c", action: "ask-ready" })).toBe(true);
        expect(isClientPluginRequest({ type: CLIENT_PLUGIN_REQUEST, channel: "c", action: "ask-answer", id: 3, answer: "yes" })).toBe(true);
        expect(isClientPluginRequest({ type: CLIENT_PLUGIN_REQUEST, channel: "c", action: "ask-answer", answer: "yes" })).toBe(false);
    });
});

describe("a plugin's question under the dock", () => {
    it("the dock is asked to open the asker's dialog; the dialog page that says it is ready is handed the question; its yes is the plugin's yes; the dock is told it is done", async () => {
        const t = made();
        const chat = t.page("chat");
        const dialog = t.page("files");
        const held = t.ask({ ...Q, data: Uint8Array.of(1, 2, 3) }, chat);
        expect(t.toDock).toEqual([openMessage(1)]);
        t.opened(1);
        t.asker.ready(dialog);
        expect(dialog.got).toEqual([{ kind: "ask", id: 1, from: "chat", text: "Replace notes.txt?", data: Uint8Array.of(1, 2, 3) }]);
        await settle();
        expect(held.out).toBeUndefined();
        t.asker.answered(dialog, 1, "yes");
        await settle();
        expect(held.out).toEqual({ yes: true });
        expect(t.toDock).toEqual([openMessage(1), doneMessage(1)]);
        // The page that started it was sent nothing of the question.
        expect(chat.got).toEqual([]);
    });

    it("no is declined, in the kind plugins match on, and the dock is told it is done", async () => {
        const t = made();
        const dialog = t.page("files");
        const held = t.ask(Q, t.page("chat"));
        t.opened(1);
        t.asker.ready(dialog);
        t.asker.answered(dialog, 1, "no");
        await settle();
        expect(held.out).toEqual({ yes: false, declined: "declined: you answered no" });
        expect(t.toDock).toEqual([openMessage(1), doneMessage(1)]);
    });

    it("the page's own app's plugin is not asked about: yes at once, nothing to the dock, nothing to any page, and it neither counts as a question nor waits for one that is open", async () => {
        const t = made();
        const files = t.page("files");
        const dialog = t.page("files");
        t.asker.ready(dialog);
        for (let i = 0; i < ASKS_A_MINUTE + 2; ++i) {
            const held = t.ask(Q, files);
            await settle();
            expect(held.out).toEqual({ yes: true });
        }
        expect(t.toDock).toEqual([]);
        expect(files.got).toEqual([]);
        expect(dialog.got).toEqual([]);
        // While another app's question is open, too; and the count above did not use up files's minute.
        const across = t.ask(Q, t.page("chat"));
        expect(t.toDock).toEqual([openMessage(1)]);
        const own = t.ask({ asker: "chat", text: "Leave the room?" }, t.page("chat"));
        await settle();
        expect(own.out).toEqual({ yes: true });
        expect(across.out).toBeUndefined();
        expect(t.toDock).toEqual([openMessage(1)]);
    });

    it("anything but yes or no from the dialog is declined, not taken for a yes", async () => {
        for (const answer of ["maybe", "YES", true, 1, undefined, null, { answer: "yes" }]) {
            const t = made();
            const dialog = t.page("files");
            const held = t.ask(Q, t.page("chat"));
            t.opened(1);
            t.asker.ready(dialog);
            t.asker.answered(dialog, 1, answer);
            await settle();
            expect(held.out, String(answer)).toEqual({ yes: false, declined: DECLINED.unreadable });
            expect(t.toDock.at(-1), String(answer)).toEqual(doneMessage(1));
        }
    });

    it("the text and the data are passed as they are, up to their bounds; over either, declined and nothing is sent to anybody", async () => {
        const t = made();
        const chat = t.page("chat");
        const dialog = t.page("files");
        const head = "line one\n\u202eline two\u0007\t";
        const odd = head + "x".repeat(ASK_TEXT_MOST - head.length);
        expect(odd.length).toBe(ASK_TEXT_MOST);
        const data = new Uint8Array(ASK_DATA_MOST).fill(7);
        t.ask({ asker: "files", text: odd, data }, chat);
        t.opened(1);
        t.asker.ready(dialog);
        expect(dialog.got[0].text).toBe(odd);
        expect(dialog.got[0].data).toEqual(data);
        t.asker.answered(dialog, 1, "no");
        await settle();
        const sentBefore = t.toDock.length;
        const long = t.ask({ asker: "files", text: "x".repeat(ASK_TEXT_MOST + 1) }, chat);
        const heavy = t.ask({ asker: "files", text: "ok", data: new Uint8Array(ASK_DATA_MOST + 1) }, chat);
        await settle();
        expect(long.out).toEqual({ yes: false, declined: "declined: the question is too long" });
        expect(heavy.out).toEqual({ yes: false, declined: "declined: the question's data is too large" });
        expect(t.toDock).toHaveLength(sentBefore);
        // And neither counted as a question that is open: the next one goes out.
        t.ask(Q, chat);
        expect(t.toDock.at(-1)).toEqual(openMessage(2));
    });
});

describe("a plugin's question: who is handed it and whose answer counts", () => {
    it("a page of ANOTHER app that says it is ready gets nothing, and its answer with the right id is ignored", async () => {
        const t = made();
        const chat = t.page("chat");
        const other = t.page("tokens");
        const dialog = t.page("files");
        const held = t.ask(Q, chat);
        t.opened(1);
        t.asker.ready(chat);
        t.asker.ready(other);
        expect(chat.got).toEqual([]);
        expect(other.got).toEqual([]);
        t.asker.answered(chat, 1, "yes");
        t.asker.answered(other, 1, "yes");
        await settle();
        expect(held.out).toBeUndefined();
        expect(t.toDock).toEqual([openMessage(1)]);
        // The asker's own dialog still decides.
        t.asker.ready(dialog);
        t.asker.answered(dialog, 1, "no");
        await settle();
        expect(held.out).toEqual({ yes: false, declined: DECLINED.no });
    });

    it("a page of the asker's app that was never sent the id cannot answer it: not its ordinary page, not a page that is not carried by the dock", async () => {
        const t = made();
        const ordinary = t.page("files");
        const elsewhere = t.page("files", false);
        const dialog = t.page("files");
        const held = t.ask(Q, t.page("chat"));
        t.opened(1);
        // (A page of the asker's app at its own address, or the terminal page's channel for it, is not the dialog.)
        t.asker.ready(elsewhere);
        expect(elsewhere.got).toEqual([]);
        t.asker.ready(dialog);
        t.asker.answered(ordinary, 1, "yes");
        t.asker.answered(elsewhere, 1, "yes");
        await settle();
        expect(held.out).toBeUndefined();
        expect(ordinary.got).toEqual([]);
        t.asker.answered(dialog, 1, "yes");
        await settle();
        expect(held.out).toEqual({ yes: true });
    });

    it("a ready from the asker's app when no question of its plugin is open gets nothing, then or later", async () => {
        const t = made();
        const chat = t.page("chat");
        const early = t.page("files");
        t.asker.ready(early);
        expect(early.got).toEqual([]);
        // A question of ANOTHER app's plugin is open: the files page is still not its dialog.
        const held = t.ask({ asker: "tokens", text: "Send 5?" }, chat);
        t.asker.ready(early);
        t.opened(1);
        t.asker.ready(early);
        expect(early.got).toEqual([]);
        t.asker.answered(early, 1, "yes");
        await settle();
        expect(held.out).toBeUndefined();
        // And a ready said before any question was open is not remembered for a later one.
        const dialog = t.page("tokens");
        t.asker.ready(dialog);
        t.asker.answered(dialog, 1, "no");
        await settle();
        const next = t.ask(Q, chat);
        t.opened(2);
        expect(early.got).toEqual([]);
        t.asker.answered(early, 2, "yes");
        await settle();
        expect(next.out).toBeUndefined();
    });

    it("the question is not handed over before the dock said the modal is open: a ready that came first is answered then", async () => {
        const t = made();
        const dialog = t.page("files");
        const held = t.ask(Q, t.page("chat"));
        t.asker.ready(dialog);
        expect(dialog.got).toEqual([]);
        // (Not sent the id yet: no answer from it counts.)
        t.asker.answered(dialog, 1, "yes");
        await settle();
        expect(held.out).toBeUndefined();
        t.opened(1);
        expect(dialog.got).toEqual([{ kind: "ask", id: 1, from: "chat", text: "Replace notes.txt?" }]);
        // The dialog waited for: no "no permission dialog" after it was there.
        t.time.pass(ASK_READY_MS + 1);
        await settle();
        expect(held.out).toBeUndefined();
        t.asker.answered(dialog, 1, "yes");
        await settle();
        expect(held.out).toEqual({ yes: true });
    });

    it("an id answers once: a second answer changes nothing, and an old id does not answer the next question", async () => {
        const t = made();
        const chat = t.page("chat");
        const dialog = t.page("files");
        const first = t.ask(Q, chat);
        t.opened(1);
        t.asker.ready(dialog);
        t.asker.answered(dialog, 1, "no");
        t.asker.answered(dialog, 1, "yes");
        await settle();
        expect(first.out).toEqual({ yes: false, declined: DECLINED.no });
        expect(t.toDock).toEqual([openMessage(1), doneMessage(1)]);
        const second = t.ask(Q, chat);
        t.opened(2);
        // The same page is not the second question's dialog until it says so, and the first id is not the second's.
        t.asker.answered(dialog, 2, "yes");
        t.asker.ready(dialog);
        t.asker.answered(dialog, 1, "yes");
        t.asker.answered(dialog, 7, "yes");
        await settle();
        expect(second.out).toBeUndefined();
        t.asker.answered(dialog, 2, "yes");
        await settle();
        expect(second.out).toEqual({ yes: true });
        expect(t.toDock).toEqual([openMessage(1), doneMessage(1), openMessage(2), doneMessage(2)]);
    });
});

describe("a plugin's question: the dock's words", () => {
    it("are taken only from the dock's top page, on the channel the question went out on, for the id that is open", async () => {
        const t = made();
        const dialog = t.page("files");
        const held = t.ask(Q, t.page("chat"));
        t.asker.ready(dialog);
        const not = [
            () => t.opened(1, { origin: "https://chat.net.example" }),
            () => t.opened(1, { origin: "https://home.other.example" }),
            () => t.opened(1, { origin: "http://home.net.example" }),
            () => t.opened(1, { source: { name: "a frame under the dock" } }),
            () => t.opened(1, { source: null }),
            () => t.opened(1, { channel: "chat:3:main" }),
            () => t.opened(1, { channel: "dock/files" }),
            () => t.opened(1, { channel: "dock" }),
            () => t.opened(2),
            () => t.dockSays({ action: "ask-dismissed", id: 1 }, { origin: "https://files.net.example" }),
            () => t.dockSays({ action: "ask-dismissed", id: 1 }, { source: { name: "the dialog's own window" } }),
            () => t.dockSays({ action: "ask-dismissed", id: 1 }, { channel: "dock/files" }),
            () => t.dockSays({ action: "ask-dismissed", id: 2 }),
        ];
        for (const say of not) say();
        await settle();
        expect(dialog.got).toEqual([]);
        expect(held.out).toBeUndefined();
        expect(t.toDock).toEqual([openMessage(1)]);
        t.opened(1);
        expect(dialog.got).toHaveLength(1);
    });

    it("are not taken where this frame's parent is not the top window (a frame of the dock's origin nested under another page): declined as with no dock", async () => {
        const top = { name: "some other page" };
        const parent = { name: "a frame of the dock's origin" };
        const posted: unknown[] = [];
        const t = made({ frame: { parent, top }, dock: () => ({ origin: DOCK, window: parent, post: (m) => void posted.push(m) }) });
        const held = t.ask(Q, t.page("chat"));
        await settle();
        expect(held.out).toEqual({ yes: false, declined: TODAY });
        expect(posted).toEqual([]);
    });

    it("the dock refuses to open: declined with its reason in words, the question goes to nobody, and no done is sent for what was never opened", async () => {
        const words: Record<string, string> = {
            "not-installed": "declined: the app that asks is not installed",
            "no-press": "declined: the question was not answered",
            busy: "declined: another question is being shown",
            dismissed: "declined: the question was dismissed",
        };
        for (const [why, sentence] of Object.entries(words)) {
            const t = made();
            const dialog = t.page("files");
            const held = t.ask(Q, t.page("chat"));
            t.asker.ready(dialog);
            t.dockSays({ action: "ask-opened", id: 1, ok: false, why });
            await settle();
            expect(held.out, why).toEqual({ yes: false, declined: sentence });
            expect(dialog.got, why).toEqual([]);
            expect(t.toDock, why).toEqual([openMessage(1)]);
            // A refused question is over: a later "opened" for it hands nothing over.
            t.opened(1);
            expect(dialog.got, why).toEqual([]);
        }
    });

    it("a word of the dock's that cannot be read ends the question as declined, hands it to nobody, and the dock is told it is done", async () => {
        for (const body of [{ ok: "true" }, { ok: 1 }, {}, { ok: false }, { ok: false, why: "toString" }, { ok: false, why: "because" }]) {
            const t = made();
            const dialog = t.page("files");
            const held = t.ask(Q, t.page("chat"));
            t.asker.ready(dialog);
            t.dockSays({ action: "ask-opened", id: 1, ...body });
            await settle();
            expect(held.out, JSON.stringify(body)).toEqual({ yes: false, declined: DECLINED.unreadable });
            expect(dialog.got, JSON.stringify(body)).toEqual([]);
            expect(t.toDock, JSON.stringify(body)).toEqual([openMessage(1), doneMessage(1)]);
        }
    });

    it("the person closes the modal (ask-dismissed): declined, the dock is told it is done, and the dialog's later yes is ignored", async () => {
        const t = made();
        const dialog = t.page("files");
        const held = t.ask(Q, t.page("chat"));
        t.opened(1);
        t.asker.ready(dialog);
        t.dockSays({ action: "ask-dismissed", id: 1 });
        await settle();
        expect(held.out).toEqual({ yes: false, declined: "declined: the question was dismissed" });
        expect(t.toDock).toEqual([openMessage(1), doneMessage(1)]);
        t.asker.answered(dialog, 1, "yes");
        await settle();
        expect(held.out).toEqual({ yes: false, declined: DECLINED.dismissed });
        expect(t.toDock).toHaveLength(2);
    });

    it("the dock says opened once: said again, the question is not handed over anew and a refusal after it does not undo it", async () => {
        const t = made();
        const dialog = t.page("files");
        const held = t.ask(Q, t.page("chat"));
        t.opened(1);
        t.asker.ready(dialog);
        t.opened(1);
        t.dockSays({ action: "ask-opened", id: 1, ok: false, why: "busy" });
        await settle();
        expect(dialog.got).toHaveLength(1);
        expect(held.out).toBeUndefined();
        t.asker.answered(dialog, 1, "yes");
        await settle();
        expect(held.out).toEqual({ yes: true });
    });
});

describe("a plugin's question: its time", () => {
    it("the app has no dialog page: nothing says it is ready within 15 s of the modal opening: declined in those words, and the dock is told it is done", async () => {
        const t = made();
        const held = t.ask(Q, t.page("chat"));
        t.time.pass(60_000);
        t.opened(1);
        t.time.pass(ASK_READY_MS - 1);
        await settle();
        expect(held.out).toBeUndefined();
        t.time.pass(1);
        await settle();
        expect(held.out).toEqual({ yes: false, declined: "declined: this app has no permission dialog" });
        expect(t.toDock).toEqual([openMessage(1), doneMessage(1)]);
        // A dialog that turns up afterwards is handed nothing.
        const late = t.page("files");
        t.asker.ready(late);
        expect(late.got).toEqual([]);
    });

    it("no answer within 120 s of the plugin's asking: declined, the dock is told it is done, a late yes is ignored and does not answer the next question", async () => {
        const t = made();
        const chat = t.page("chat");
        const dialog = t.page("files");
        const held = t.ask(Q, chat);
        t.time.pass(10_000);
        t.opened(1);
        t.asker.ready(dialog);
        t.time.pass(ASK_WAIT_MS - 10_000 - 1);
        await settle();
        expect(held.out).toBeUndefined();
        t.time.pass(1);
        await settle();
        expect(held.out).toEqual({ yes: false, declined: "declined: the question was not answered in time" });
        expect(t.toDock).toEqual([openMessage(1), doneMessage(1)]);
        t.asker.answered(dialog, 1, "yes");
        await settle();
        expect(held.out).toEqual({ yes: false, declined: DECLINED.noAnswer });
        const next = t.ask(Q, chat);
        t.opened(2);
        t.asker.answered(dialog, 1, "yes");
        t.asker.answered(dialog, 2, "yes");
        await settle();
        expect(next.out).toBeUndefined();
    });

    it("the dock never says whether it opened: declined at 120 s, and the dock is told it is done all the same, in case its modal is up", async () => {
        const t = made();
        const dialog = t.page("files");
        const held = t.ask(Q, t.page("chat"));
        t.asker.ready(dialog);
        t.time.pass(ASK_WAIT_MS);
        await settle();
        expect(held.out).toEqual({ yes: false, declined: "declined: the question could not be shown in time" });
        expect(t.toDock).toEqual([openMessage(1), doneMessage(1)]);
        t.opened(1);
        expect(dialog.got).toEqual([]);
    });

    it("a dialog page that cannot be sent to does not leave the dock's modal up: the question ends at its time and the dock is told", async () => {
        const t = made();
        const broken: AskPage = {
            app: "files",
            docked: true,
            send: () => {
                throw new Error("the window is gone");
            },
        };
        const held = t.ask(Q, t.page("chat"));
        t.opened(1);
        t.asker.ready(broken);
        t.time.pass(ASK_WAIT_MS);
        await settle();
        expect(held.out).toEqual({ yes: false, declined: DECLINED.noAnswer });
        expect(t.toDock).toEqual([openMessage(1), doneMessage(1)]);
    });
});

describe("a plugin's question: one at a time, and not too many", () => {
    it("a second question while one is open for this dock is declined at once, whoever asks, and nothing is sent for it", async () => {
        const t = made();
        const chat = t.page("chat");
        const dialog = t.page("files");
        const first = t.ask(Q, chat);
        const whileOpening = t.ask({ asker: "tokens", text: "Send 5?" }, t.page("shop"));
        await settle();
        expect(whileOpening.out).toEqual({ yes: false, declined: "declined: another question is being asked" });
        t.opened(1);
        t.asker.ready(dialog);
        const whileAsked = t.ask(Q, chat);
        await settle();
        expect(whileAsked.out).toEqual({ yes: false, declined: DECLINED.busy });
        expect(t.toDock).toEqual([openMessage(1)]);
        expect(dialog.got).toHaveLength(1);
        expect(first.out).toBeUndefined();
        // Once the first is answered the next goes out.
        t.asker.answered(dialog, 1, "no");
        t.ask({ asker: "tokens", text: "Send 5?" }, chat);
        expect(t.toDock.at(-1)).toEqual(openMessage(2, "tokens"));
    });

    it("the seventh question in a minute from one asker is declined with nothing sent; another asker is not held by that count; the oldest leaving the minute lets one more through", async () => {
        const t = made();
        const chat = t.page("chat");
        const dialog = t.page("files");
        const round = async (question: AskQuestion, id: number) => {
            const held = t.ask(question, chat);
            t.opened(id);
            t.asker.ready(dialog);
            t.asker.answered(dialog, id, "no");
            await settle();
            return held.out;
        };
        for (let i = 1; i <= ASKS_A_MINUTE; ++i) {
            expect(await round(Q, i), `question ${i}`).toEqual({ yes: false, declined: DECLINED.no });
            t.time.pass(5_000);
        }
        // 30 s after the first: the seventh.
        const before = t.toDock.length;
        expect(await round(Q, 7)).toEqual({ yes: false, declined: "declined: too many questions were asked in the last minute" });
        expect(t.toDock).toHaveLength(before);
        // Another app's plugin has its own count.
        const other = t.ask({ asker: "tokens", text: "Send 5?" }, chat);
        expect(t.toDock.at(-1)).toEqual(openMessage(7, "tokens"));
        t.dockSays({ action: "ask-opened", id: 7, ok: false, why: "no-press" });
        await settle();
        expect(other.out).toEqual({ yes: false, declined: DECLINED.noPress });
        // 59.999 s after the first: still six in the last minute. At 60 s the first has left it.
        t.time.pass(29_999);
        expect(await round(Q, 8)).toEqual({ yes: false, declined: DECLINED.tooMany });
        t.time.pass(1);
        const again = t.ask(Q, chat);
        expect(t.toDock.at(-1)).toEqual(openMessage(8));
        expect(again.out).toBeUndefined();
    });
});

describe("a plugin's question where there is no dock", () => {
    it("another app's plugin's question is declined in the sentence it always was, with nothing sent to anybody; the page's own app's plugin is answered yes there too", async () => {
        const posted: unknown[] = [];
        // (An app's own page: this frame's parent is that page, which is the top window; no channel was opened as the dock's.)
        const t = made({ dock: () => undefined });
        const own = t.page("files", false);
        const chat = t.page("chat", false);
        const sameApp = t.ask(Q, own);
        const across = t.ask(Q, chat);
        await settle();
        expect(sameApp.out).toEqual({ yes: true });
        expect(across.out).toEqual({ yes: false, declined: TODAY });
        expect(own.got).toEqual([]);
        expect(chat.got).toEqual([]);
        // A page not carried by the dock (the terminal page's channel) under a dock that is there: the same.
        const d = made({ dock: () => ({ origin: DOCK, window: d.top, post: (m) => void posted.push(m) }) });
        const terminal = d.ask(Q, d.page("chat", false));
        await settle();
        expect(terminal.out).toEqual({ yes: false, declined: TODAY });
        expect(posted).toEqual([]);
        expect(NO_SURFACE).toBe(TODAY);
    });

    it("what opened a channel as the dock is held to the dock's origin and to this frame's parent: any other is no dock", async () => {
        for (const dock of [
            (t: { top: object }) => ({ origin: "https://chat.net.example", window: t.top }),
            (t: { top: object }) => ({ origin: "https://home.other.example", window: t.top }),
            () => ({ origin: DOCK, window: { name: "not this frame's parent" } }),
        ]) {
            const posted: unknown[] = [];
            const t = made({ dock: () => ({ ...dock(t), post: (m) => void posted.push(m) }) });
            const held = t.ask(Q, t.page("chat"));
            await settle();
            expect(held.out).toEqual({ yes: false, declined: TODAY });
            expect(posted).toEqual([]);
        }
    });
});

// ------------------------------------------------------------------------------------------------------------
// THE WHOLE WAY: a plugin's host call as the broker hands it out (a stand-in for the broker's record: no wasm
// runs in this harness) → the host's own dispatch (host.ts `hostCall`) → the host's end and the frame's end of
// the messages between them (remote.ts) → the frame's asker (ask.ts) → the dock's port and a dialog page.

const whole = async () => {
    const time = clock();
    const top = { name: "top" };
    const toDock: unknown[] = [];
    const answers: { id: number; method: string; json: string }[] = [];
    let host!: ClientHost;
    const connect = serveHost(
        async (hello, services) => {
            host = new ClientHost({
                user: hello.user,
                chain: hello.chain,
                session: 7,
                ask: services.ask,
                // (No plugin is started here: the broker cannot be had, and each page is told so.)
                broker: () => Promise.reject(new Error("no broker in this test")),
                loadPlugin: () => Promise.reject(new Error("no plugin in this test")),
                subscribed: { get: async () => false, set: async () => undefined },
                now: time.now,
                setTimeout: () => undefined,
                clearTimeout: () => undefined,
                log: () => undefined,
            } as unknown as HostDeps);
            return host;
        },
        () => undefined,
    );
    const ports = memoryPorts();
    connect(ports.host as Port<ToHost, FromHost>);
    /** The frame's pages: the channel a page was attached by → the page as a question sees it. */
    const pages = new Map<Channel, AskPage & { got: Payload[] }>();
    const asker = pageAsker({ mine: MINE, frame: { parent: top, top }, dock: () => ({ origin: DOCK, window: top, post: (m) => void toDock.push(m) }), ...time });
    const frame = remoteHost(
        ports.frame,
        { t: "hello", user: "alice", token: "t", chain: "c0ffee", siblingTemplate: "", lock: "" },
        async () => ({ id: "tx" }),
        async () => "t",
        () => undefined,
        undefined,
        (question, channel) => asker.ask(question, pages.get(channel)!),
    );
    const page = (app: string, docked = true) => {
        const got: Payload[] = [];
        const channel: Channel = { app, ...(docked ? { shell: "home" } : {}), send: (payload) => void got.push(payload) };
        const seen = { app, docked, send: channel.send, got };
        pages.set(channel, seen);
        frame.attach(channel);
        return seen;
    };
    const inner = () =>
        host as unknown as {
            channels: Set<Channel>;
            open: Map<number, { channel: Channel; id: number }>;
            hostCall(call: HostCall): void;
            answer(id: number, method: string, json: string): void;
        };
    const turns = () => new Promise((r) => setTimeout(r, 5));
    /** The page of `app` has the call `root` open in the host. */
    const calls = async (app: string, root: number) => {
        await turns();
        const channel = [...inner().channels].find((c) => c.app === app)!;
        inner().open.set(root, { channel, id: 1 });
        // (What the host would answer the broker is recorded: no broker runs.)
        inner().answer = (id, method, json) => void answers.push({ id, method, json });
    };
    let last = 100;
    /** The plugin of `stamps.app` calls `host::ask`, as the broker hands it to the host. */
    const pluginAsks = (stamps: { app: string; origin: string; root: number }, args: unknown, extra: Partial<HostCall> = {}) => {
        const id = ++last;
        inner().hostCall({ id, from: stamps.app, notification: false, confirm: false, method: "ask", json: JSON.stringify(args), ...stamps, ...extra });
        return id;
    };
    const answerTo = async (id: number) => {
        await turns();
        return answers.filter((a) => a.id === id);
    };
    const dockSays = (body: object) => asker.dockSaid({ origin: DOCK, source: top, data: { type: CLIENT_PLUGIN_REQUEST, channel: "dock/chat", ...body } });
    return { time, toDock, asker, page, calls, pluginAsks, answerTo, dockSays, turns };
};

const QUESTION = { title: "Replace notes.txt?", text: "It is 3 KB.", choices: ["Replace", "No"] };

describe("host::ask, from the plugin's call to the dialog page and back", () => {
    it("yes: the plugin is answered what the terminal answers for the first choice (the index 0); the asker and the page are the broker's stamps whatever the arguments name", async () => {
        const w = await whole();
        const chat = w.page("chat");
        const tokens = w.page("tokens");
        const dialog = w.page("files");
        await w.calls("chat", 7);
        // The plugin of `files` asks on a chain chat's page started, and names another asker and page wherever it can.
        const id = w.pluginAsks(
            { app: "files", origin: "chat", root: 7 },
            { question: { ...QUESTION, asker: "tokens", page: "tokens", from: "tokens", app: "tokens" }, asker: "tokens", page: "tokens", from: "tokens", app: "tokens", origin: "tokens" },
        );
        await w.turns();
        expect(w.toDock).toEqual([openMessage(1, "files", "chat")]);
        w.dockSays({ action: "ask-opened", id: 1, ok: true });
        // A page of the app the arguments named is not the dialog.
        w.asker.ready(tokens);
        w.asker.ready(dialog);
        const asked = (p: { got: Payload[] }) => p.got.filter((m) => m.kind === "ask");
        expect(asked(dialog)).toEqual([{ kind: "ask", id: 1, from: "chat", text: "Replace notes.txt?\nIt is 3 KB." }]);
        expect(asked(tokens)).toEqual([]);
        expect(asked(chat)).toEqual([]);
        expect(await w.answerTo(id)).toEqual([]);
        w.asker.answered(dialog, 1, "yes");
        expect(await w.answerTo(id)).toEqual([{ id, method: "ok", json: "0" }]);
        expect(w.toDock).toEqual([openMessage(1, "files", "chat"), doneMessage(1)]);
    });

    it("no, a closed modal and a missing dialog are each a failure of the kind `declined` to the plugin, answered once", async () => {
        const w = await whole();
        w.page("chat");
        const dialog = w.page("files");
        await w.calls("chat", 7);
        const from = { app: "files", origin: "chat", root: 7 };
        const no = w.pluginAsks(from, { question: QUESTION });
        await w.turns();
        w.dockSays({ action: "ask-opened", id: 1, ok: true });
        w.asker.ready(dialog);
        w.asker.answered(dialog, 1, "no");
        w.asker.answered(dialog, 1, "yes");
        expect(await w.answerTo(no)).toEqual([{ id: no, method: "error", json: JSON.stringify("declined: you answered no") }]);
        const closed = w.pluginAsks(from, { question: QUESTION });
        await w.turns();
        w.dockSays({ action: "ask-opened", id: 2, ok: true });
        w.dockSays({ action: "ask-dismissed", id: 2 });
        expect(await w.answerTo(closed)).toEqual([{ id: closed, method: "error", json: JSON.stringify("declined: the question was dismissed") }]);
        const none = w.pluginAsks(from, { question: QUESTION });
        await w.turns();
        w.dockSays({ action: "ask-opened", id: 3, ok: true });
        w.time.pass(ASK_READY_MS);
        expect(await w.answerTo(none)).toEqual([{ id: none, method: "error", json: JSON.stringify("declined: this app has no permission dialog") }]);
        expect(w.toDock.slice(-1)).toEqual([doneMessage(3)]);
    });

    it("the page's own app's plugin asks (A's page, A's plugin): yes at once, under the dock and at the app's own address, and nothing is sent to the dock or to any page", async () => {
        const w = await whole();
        const chat = w.page("chat");
        const files = w.page("files", false);
        await w.calls("chat", 7);
        await w.calls("files", 8);
        const docked = w.pluginAsks({ app: "chat", origin: "chat", root: 7 }, { question: QUESTION });
        const own = w.pluginAsks({ app: "files", origin: "files", root: 8 }, { question: QUESTION });
        // (Not held to a question's bounds either: nothing of it is shown or sent.)
        const long = w.pluginAsks({ app: "chat", origin: "chat", root: 7 }, { question: { ...QUESTION, text: "x".repeat(ASK_TEXT_MOST + 1) } });
        for (const id of [docked, own, long]) expect(await w.answerTo(id)).toEqual([{ id, method: "ok", json: "0" }]);
        expect(w.toDock).toEqual([]);
        expect(chat.got.filter((m) => m.kind === "ask")).toEqual([]);
        expect(files.got.filter((m) => m.kind === "ask")).toEqual([]);
    });

    it("is declined as it always was, with nothing sent, where no page's call is at the root, where that call is closed, where the page is not under the dock, and where the stamps disagree with the page", async () => {
        const w = await whole();
        w.page("chat");
        w.page("files", false);
        await w.calls("chat", 7);
        await w.calls("files", 8);
        const refused = JSON.stringify(TODAY);
        for (const stamps of [
            // The plugin acts of its own accord (an event, a timer): no page is in front for it, its own app's or not.
            { app: "files", origin: "files", root: 0 },
            // No such call is open.
            { app: "files", origin: "chat", root: 9 },
            // The call at the root is chat's page's, and the chain is said to start elsewhere.
            { app: "files", origin: "tokens", root: 7 },
            // The call at the root is CHAT's page's, and the chain is said to start at the asker's own app: not a yes.
            { app: "files", origin: "files", root: 7 },
            // Another app's plugin, on a chain a page at its own address started: no dock above it.
            { app: "chat", origin: "files", root: 8 },
        ]) {
            const id = w.pluginAsks(stamps, { question: QUESTION });
            expect(await w.answerTo(id), JSON.stringify(stamps)).toEqual([{ id, method: "error", json: refused }]);
        }
        expect(w.toDock).toEqual([]);
    });

    it("a question too long or with too much data is declined by the host before anything is sent; one sent as a notification is not asked at all", async () => {
        const w = await whole();
        w.page("chat");
        await w.calls("chat", 7);
        const from = { app: "files", origin: "chat", root: 7 };
        const long = w.pluginAsks(from, { question: { title: "x".repeat(ASK_TEXT_MOST), text: "y", choices: ["a", "b"] } });
        expect(await w.answerTo(long)).toEqual([{ id: long, method: "error", json: JSON.stringify("declined: the question is too long") }]);
        const heavy = w.pluginAsks(from, { question: { ...QUESTION, data: "ab".repeat(ASK_DATA_MOST + 1) } });
        expect(await w.answerTo(heavy)).toEqual([{ id: heavy, method: "error", json: JSON.stringify("declined: the question's data is too large") }]);
        const unasked = w.pluginAsks(from, { question: QUESTION }, { notification: true });
        expect(await w.answerTo(unasked)).toEqual([]);
        expect(w.toDock).toEqual([]);
        // Data within the bound reaches the dialog as bytes.
        const dialog = w.page("files");
        await w.turns();
        w.pluginAsks(from, { question: { ...QUESTION, data: "0a0b" } });
        await w.turns();
        w.dockSays({ action: "ask-opened", id: 1, ok: true });
        w.asker.ready(dialog);
        expect(dialog.got.filter((m) => m.kind === "ask")).toEqual([{ kind: "ask", id: 1, from: "chat", text: "Replace notes.txt?\nIt is 3 KB.", data: Uint8Array.of(10, 11) }]);
    });
});
