// A PLUGIN'S QUESTION TO THE PERSON (`psibase_client_plugin::host::ask`), in
// a browser. The plugin of app B asks, on a chain of calls that a PAGE of
// app A started.
//
// A == B: NOBODY IS ASKED, and the answer is yes at once. An app is not
// asked about itself while the person is in it: its own page started this,
// and whatever that page wants confirmed it confirms itself before it calls
// its plugin. (A yes here authorizes nothing: what a transaction needs is
// consent.ts, unchanged.) "A" is the app of the PAGE whose call is at the
// root of the chain, as this host knows it from the window that made the
// call (host.ts `pageThatAsked`), never the plugin that called last and
// never anything a plugin says.
//
// A != B: the person is asked BY B'S OWN PAGE, in a modal the dock draws.
// This host shows no text of its own, ever.
//
//   1. supervisor → dock, on `dock/<A>`:    { action: "ask-open", id, asker: B, page: A }
//   2. dock → supervisor, same channel:    { action: "ask-opened", id, ok: true }
//                                       or { action: "ask-opened", id, ok: false, why }
//      The dock has drawn a modal whose body is a NEW frame of B at
//      `/ask.html` (the dock's half; ../../../DOCK-APPS.md, section 12).
//   3. that page → supervisor, on its own page channel:   { action: "ask-ready" }
//   4. supervisor → that page, same channel:  payload { kind: "ask", id, from: A, text, data? }
//   5. that page → supervisor:             { action: "ask-answer", id, answer: "yes" | "no" }
//   6. supervisor → dock, on `dock/<A>`:   { action: "ask-done", id }
//      (the dock may end it itself:        { action: "ask-dismissed", id }: that is a no)
//
// WHAT IS CHECKED HERE, all this frame can see:
//   - WHO ASKS (`asker`) and WHOSE PAGE started it (`page`) are given by the
//     host from the broker's stamps (host.ts, the host call `ask`), never read
//     from a plugin's arguments or a page's message.
//   - ONLY UNDER THE DOCK: the page that started it is one the dock carries,
//     and the dock is this frame's parent and the top window, at the dock's
//     origin (the proof outside-dock.ts uses). Anywhere else the question is
//     declined in the sentence it always was (`NO_SURFACE`).
//   - THE DOCK'S WORDS (`ask-opened`, `ask-dismissed`) are taken only from that
//     window at that origin, on the channel the `ask-open` went out on, for the
//     id that is open.
//   - THE QUESTION GOES ONLY to a page of B that the dock carries and that said
//     `ask-ready`, and only after the dock said the modal is open. No other
//     page is ever sent it: not A's, not B's ordinary pages.
//   - THE ANSWER is taken only from a page this frame sent that id to, once.
//   - ONE question at a time for a dock (this frame); a second is declined.
//   - At most `ASKS_A_MINUTE` questions a minute from one asker.
//   - `ASK_WAIT_MS` in all; `ASK_READY_MS` for B's dialog page to say it is
//     there once the modal is open.
//   - The text and the data are B's plugin's for B's page: bounded
//     (`ASK_TEXT_MOST`, `ASK_DATA_MOST`), passed as they are, not read.
//   - `ask-done` is sent whenever an `ask-open` went out, unless the dock
//     itself refused it (`ok: false`): the dock is never left with a modal it
//     was not told to take down.
//
// WHAT IS TAKEN ON THE DOCK'S WORD: that the modal is open and is B's page at
// `/ask.html` (this frame cannot see a carried page's address: which app a
// carried channel is the view of is the dock's word already, shell.ts), and
// that the person closed it. A dock that lied could already show anything.
import { failure } from "./failure";
import { DOCK_APP, serviceFromOrigin } from "./origin";
import { isApp } from "./outside-store";

// (The envelope's two names, as common-lib's messaging has them; said here so that the worker, which
// imports this file for its sentences, loads nothing of the page library. ask.test.ts holds them equal.)
const REQUEST = "CLIENT_PLUGIN_REQUEST";
const MESSAGE = "CLIENT_PLUGIN_MESSAGE";

/** The most text a question carries (UTF-16 code units: what `length` counts). */
export const ASK_TEXT_MOST = 1024;
/** The most bytes of data a question carries. */
export const ASK_DATA_MOST = 16 * 1024;
/** A question is over after this long, whatever happened. */
export const ASK_WAIT_MS = 120_000;
/** How long the asker's dialog page has to say it is there, once the dock said the modal is open. */
export const ASK_READY_MS = 15_000;
/** The most questions one asker has sent on in any minute. */
export const ASKS_A_MINUTE = 6;

const declined = (text: string) => failure("declined", text);
/** Where there is nowhere to ask: the sentence this host always answered. */
export const NO_SURFACE = declined("this client cannot ask that question yet");
/** Every other way a question ends without a yes. Each begins `declined: ` (psibase_client_plugin::kind::DECLINED). */
export const DECLINED = {
    tooLong: declined("the question is too long"),
    dataTooLarge: declined("the question's data is too large"),
    busy: declined("another question is being asked"),
    tooMany: declined("too many questions were asked in the last minute"),
    no: declined("you answered no"),
    unreadable: declined("the answer could not be read"),
    noAnswer: declined("the question was not answered in time"),
    noDialog: declined("this app has no permission dialog"),
    dismissed: declined("the question was dismissed"),
    notInstalled: declined("the app that asks is not installed"),
    noPress: declined("the question was not answered"),
    dockBusy: declined("another question is being shown"),
    dockSilent: declined("the question could not be shown in time"),
} as const;
/** The dock's reasons for not opening the modal, and the sentence for each. */
const WHY: ReadonlyMap<unknown, string> = new Map([
    ["not-installed", DECLINED.notInstalled],
    ["no-press", DECLINED.noPress],
    ["busy", DECLINED.dockBusy],
    ["dismissed", DECLINED.dismissed],
]);

/** What became of a question: yes, or the whole failure a plugin is answered with. */
export type Asked = { yes: true } | { yes: false; declined: string };
/** A question as the host hands it over: `asker` is the broker's stamp. */
export type AskQuestion = { asker: string; text: string; data?: Uint8Array };
/** What the asker's dialog page is sent. `from`: the app whose page started it. */
export type AskPayload = { kind: "ask"; id: number; from: string; text: string; data?: Uint8Array };
/** A page of this frame, as far as a question goes. `docked`: an app's page the dock carries (not the terminal page, not the dock's own channels). */
export type AskPage = { app: string; docked: boolean; send(payload: AskPayload): void };

export type DockAskMessage = { type: typeof MESSAGE; channel: string } & (
    | { action: "ask-open"; id: number; asker: string; page: string; payload: { kind: "ask-open"; id: number; asker: string; page: string } }
    | { action: "ask-done"; id: number; payload: { kind: "ask-done"; id: number } }
);
/** The dock's top page, as this frame reaches it. */
export type DockPort = { origin: string; window: unknown; post(message: DockAskMessage): void };
/** What the dock says of a question. */
export type DockAskSaid = { type: typeof REQUEST; channel: string; id: number } & ({ action: "ask-opened"; ok?: unknown; why?: unknown } | { action: "ask-dismissed" });

export const isDockAskSaid = (data: unknown): data is DockAskSaid => {
    const m = data as { type?: unknown; channel?: unknown; action?: unknown; id?: unknown } | null;
    return !!m && m.type === REQUEST && typeof m.channel === "string" && typeof m.id === "number" && (m.action === "ask-opened" || m.action === "ask-dismissed");
};

/**
 * A plugin's question as the broker hands it (`{ title, text, choices }`, and `data` where a plugin's library
 * has it), made what the asker's page is sent: the title and the text, each on a line of its own; the data as
 * bytes. The choices are not passed: a page answers yes or no, and yes is the first choice. Or why not.
 */
export const readQuestion = (question: unknown): { text: string; data?: Uint8Array } | { declined: string } => {
    const q = (question ?? {}) as { title?: unknown; text?: unknown; data?: unknown };
    const text = [q.title, q.text].filter((part): part is string => typeof part === "string" && part !== "").join("\n");
    if (text.length > ASK_TEXT_MOST) return { declined: DECLINED.tooLong };
    // (The broker's bytes: hex text or a list of numbers, as everywhere in host.ts.)
    if (typeof q.data === "string") {
        if (q.data.length > 2 * ASK_DATA_MOST) return { declined: DECLINED.dataTooLarge };
        if (q.data.length % 2 || /[^0-9a-fA-F]/.test(q.data)) return { declined: DECLINED.unreadable };
        const data = new Uint8Array(q.data.length / 2);
        for (let i = 0; i < data.length; ++i) data[i] = parseInt(q.data.substr(2 * i, 2), 16);
        return data.length ? { text, data } : { text };
    }
    if (Array.isArray(q.data)) {
        if (q.data.length > ASK_DATA_MOST) return { declined: DECLINED.dataTooLarge };
        return q.data.length ? { text, data: Uint8Array.from(q.data as number[]) } : { text };
    }
    return { text };
};

export type PageAskerDeps = {
    /** This frame's own origin. */
    mine: string;
    /** This frame's parent and the top window, as the browser has them. */
    frame: { parent: unknown; top: unknown };
    /** The dock's page as this frame knows it (the window and origin that opened a channel as the dock); undefined: none did. */
    dock(): DockPort | undefined;
    now(): number;
    setTimeout(run: () => void, ms: number): unknown;
    clearTimeout(handle: unknown): void;
};

type Open = {
    id: number;
    asker: string;
    channel: string;
    dock: DockPort;
    /** `opening`: the dock has not said the modal is open. `open`: it has. */
    stage: "opening" | "open";
    payload: AskPayload;
    /** Pages of the asker that said `ask-ready` before the dock said the modal is open. */
    early: Set<AskPage>;
    /** The pages this question was sent to: an answer is taken from one of these. */
    sentTo: Set<AskPage>;
    timer: unknown;
    readyTimer: unknown;
    resolve(outcome: Asked): void;
};

/** One frame's questions: one dock's. */
export const pageAsker = (deps: PageAskerDeps) => {
    let last = 0;
    let open: Open | undefined;
    /** When each asker's questions went to the dock, within the last minute. */
    const sent = new Map<string, number[]>();

    /** THE DOCK'S TOP PAGE: its window is this frame's parent AND the top window, and its origin is the dock's. */
    const fromDock = (window: unknown, origin: string) =>
        !!window && window === deps.frame.parent && deps.frame.parent === deps.frame.top && serviceFromOrigin(origin, deps.mine) === DOCK_APP;

    const finish = (o: Open, outcome: Asked, tell = true) => {
        if (open !== o) return;
        open = undefined;
        deps.clearTimeout(o.timer);
        deps.clearTimeout(o.readyTimer);
        if (tell)
            try {
                o.dock.post({ type: MESSAGE, channel: o.channel, action: "ask-done", id: o.id, payload: { kind: "ask-done", id: o.id } });
            } catch {
                /* the dock's window is gone: there is nobody to tell */
            }
        o.resolve(outcome);
    };

    const give = (o: Open, page: AskPage) => {
        if (o.sentTo.has(page)) return;
        o.sentTo.add(page);
        deps.clearTimeout(o.readyTimer);
        try {
            page.send(o.payload);
        } catch {
            /* the page is gone: nobody answers, and the question's time ends it */
        }
    };

    return {
        /**
         * Asks, for the page `page` (the one whose call led to the plugin's question). Resolves, always: yes, or
         * the failure the plugin is answered with.
         */
        ask(question: AskQuestion, page: AskPage): Promise<Asked> {
            const no = (text: string): Promise<Asked> => Promise.resolve({ yes: false, declined: text });
            // THE PAGE'S OWN APP'S PLUGIN: nobody is asked, with or without a dock, and nothing is sent anywhere.
            if (isApp(question.asker) && question.asker === page.app) return Promise.resolve({ yes: true });
            const dock = page.docked ? deps.dock() : undefined;
            if (!dock || !fromDock(dock.window, dock.origin) || !isApp(question.asker) || !isApp(page.app)) return no(NO_SURFACE);
            if (typeof question.text !== "string" || question.text.length > ASK_TEXT_MOST) return no(DECLINED.tooLong);
            if (question.data !== undefined && (!(question.data instanceof Uint8Array) || question.data.length > ASK_DATA_MOST)) return no(DECLINED.dataTooLarge);
            if (open) return no(DECLINED.busy);
            const now = deps.now();
            const lately = (sent.get(question.asker) ?? []).filter((at) => now - at < 60_000);
            sent.set(question.asker, lately);
            if (lately.length >= ASKS_A_MINUTE) return no(DECLINED.tooMany);
            lately.push(now);
            return new Promise<Asked>((resolve) => {
                const id = ++last;
                const o: Open = {
                    id,
                    asker: question.asker,
                    channel: `dock/${page.app}`,
                    dock,
                    stage: "opening",
                    payload: { kind: "ask", id, from: page.app, text: question.text, ...(question.data?.length ? { data: question.data } : {}) },
                    early: new Set(),
                    sentTo: new Set(),
                    timer: undefined,
                    readyTimer: undefined,
                    resolve,
                };
                open = o;
                o.timer = deps.setTimeout(() => finish(o, { yes: false, declined: o.stage === "opening" ? DECLINED.dockSilent : DECLINED.noAnswer }), ASK_WAIT_MS);
                try {
                    dock.post({ type: MESSAGE, channel: o.channel, action: "ask-open", id, asker: o.asker, page: page.app, payload: { kind: "ask-open", id, asker: o.asker, page: page.app } });
                } catch {
                    // Nothing went out: there is nothing for the dock to take down.
                    finish(o, { yes: false, declined: NO_SURFACE }, false);
                }
            });
        },

        /** A message of the dock's about a question (`isDockAskSaid`), as the browser delivered it. */
        dockSaid(event: { origin: string; source: unknown; data: unknown }) {
            const m = event.data;
            const o = open;
            if (!isDockAskSaid(m) || !o || m.id !== o.id || m.channel !== o.channel || !fromDock(event.source, event.origin)) return;
            // THE PERSON CLOSED THE MODAL (or the dock took it down): a no.
            if (m.action === "ask-dismissed") return finish(o, { yes: false, declined: DECLINED.dismissed });
            // (Said once: what the dock says of an open modal after that is `ask-dismissed`.)
            if (o.stage !== "opening") return;
            if (m.ok === true) {
                o.stage = "open";
                o.readyTimer = deps.setTimeout(() => finish(o, { yes: false, declined: DECLINED.noDialog }), ASK_READY_MS);
                for (const page of o.early) give(o, page);
                o.early.clear();
                return;
            }
            const why = m.ok === false ? WHY.get(m.why) : undefined;
            // The dock refused: it has nothing up, and is told nothing more. What cannot be read is ended, and said.
            if (why) finish(o, { yes: false, declined: why }, false);
            else finish(o, { yes: false, declined: DECLINED.unreadable });
        },

        /** A page said `ask-ready`: if it is a page of the app whose plugin's question is open, it is that question's dialog. */
        ready(page: AskPage) {
            const o = open;
            if (!o || !page.docked || page.app !== o.asker) return;
            if (o.stage === "opening") o.early.add(page);
            else give(o, page);
        },

        /** A page's `ask-answer`: taken only from a page this question was sent to. */
        answered(page: AskPage, id: unknown, answer: unknown) {
            const o = open;
            if (!o || id !== o.id || !o.sentTo.has(page)) return;
            finish(o, answer === "yes" ? { yes: true } : { yes: false, declined: answer === "no" ? DECLINED.no : DECLINED.unreadable });
        },
    };
};

export type PageAsker = ReturnType<typeof pageAsker>;
