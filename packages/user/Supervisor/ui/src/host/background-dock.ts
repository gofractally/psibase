// THE DOCK AND THE PERSON'S SWITCHES "BACKGROUND TRANSACTIONS"
// (../../../BACKGROUND-SEND.md, "For Home"). The switches
// (background-store.ts) say which app may have its own transactions sent with
// no press at that moment. The dock's top page is where the person answers the
// app's one question, where the switches are shown and turned, and where the
// person is told of each transaction an app sent so: four actions the
// `/host.html` frame answers ONLY to the dock's top page, and one message it
// posts ONLY to it (`dock-background-acted`: `hearsActed`, at the end).
//
//   background-answer   { id, ask, answer, shown_ms }   on the channel of the page that asked
//                       → { id, ok: true }: handed to that page's host. `ask` is the number of the
//                       `dock-background-ask` it answers; `answer` is "allow", "not-now" or "undecided".
//   background-list     { id, live? }                   on the dock's own channel `dock`
//                       → { id, ok: true, apps: [{ app, on, reason, at }] }: the apps that asked, of who is
//                       signed in, by name. With `live: true` THE SAME MESSAGE, WITH THE SAME ID, COMES AGAIN
//                       after every change of the switches, until `background-unwatch` or another live list.
//   background-unwatch  { id }                          on `dock` → { id, ok: true }: that live list is over.
//   background-set      { id, app, on }                 on `dock` → { id, ok: true }: the switch of an app
//                       that asked is turned.
//   refused             → { id, ok: false, why }, and nothing changed.
//
// THE PRESS IS THE DOCK'S WORD, as for the list of outside hosts and for the
// same reason (outside-dock.ts says it in full): this frame cannot see a press
// made in the page above it, and the dock is the network's own client, which
// already starts every app and draws every sheet. `shown_ms` is how long the
// dock's question was up when "Allow" was pressed.
//
// WHAT THE SUPERVISOR CHECKS ITSELF:
//   - WHO SENT IT (`not-the-dock`): the browser's word for the origin (the
//     dock's, in this frame's own scheme and port) AND for the window (this
//     frame's parent, and that parent is the TOP window); and, for a list, a
//     set and an unwatch, that the channel is the dock's own, `dock`.
//   - WHO IS SIGNED IN (`not-signed-in`): read by this frame at each message
//     and at each change that is told, never from a message.
//   - AN ANSWER (`not-an-answer`): `ask` is a number, `answer` one of the
//     three, `shown_ms` a number; (`too-soon`) an "allow" after less than
//     `SHOWN_AT_LEAST_MS`; (`not-a-page`) the channel is not a page of an app
//     that the dock carries to this frame. Which question it answers, and
//     whether it is still up, is the host's to know: an answer to one that is
//     over changes nothing.
//   - A SWITCH (`not-an-app`): `app` is an account's name and `on` is true or
//     false; (`not-asked`) the app has no row: the dock turns the switch of
//     an app that asked and of no other.
//   - (`unavailable`) the browser refused the storage the switches are in.
//
// WHAT THIS DOES NOT CHANGE: no plugin and no page of an app reaches the
// switches; a transaction is sent in the background only by the rule (host.ts
// `inBackground`, consent.ts BACKGROUND), which reads the switch itself.
import { CLIENT_PLUGIN_MESSAGE, CLIENT_PLUGIN_REQUEST } from "@psibase/common-lib/messaging";

import type { Background, BackgroundStore } from "./background-store";
import { DOCK_APP, serviceFromOrigin } from "./origin";
import { SHOWN_AT_LEAST_MS } from "./outside-dock";
import { isApp } from "./outside-store";

/** The dock's own channel: where it reads and turns the switches. */
export const DOCK_CHANNEL = "dock";

const ACTIONS: ReadonlySet<unknown> = new Set(["background-answer", "background-list", "background-unwatch", "background-set"]);
/** What the person did with the question: allowed it, said "Not now", or closed it with nothing pressed. */
export const ANSWERS = ["allow", "not-now", "undecided"] as const;
export type BackgroundAnswer = (typeof ANSWERS)[number];

export type DockBackgroundRequest = {
    type: typeof CLIENT_PLUGIN_REQUEST;
    channel: string;
    action: "background-answer" | "background-list" | "background-unwatch" | "background-set";
    id: number;
    ask?: unknown;
    answer?: unknown;
    shown_ms?: unknown;
    live?: unknown;
    app?: unknown;
    on?: unknown;
};

export type DockBackgroundWhy = "not-the-dock" | "not-signed-in" | "not-an-answer" | "too-soon" | "not-a-page" | "not-an-app" | "not-asked" | "unavailable";
export type DockBackgroundAnswer = { id: number; ok: true; apps?: Background[] } | { id: number; ok: false; why: DockBackgroundWhy };

/** One of the four, with an id to answer by. (None of them is a request of the page library's, nor one of the dock's on the outside hosts.) */
export const isDockBackgroundRequest = (data: unknown): data is DockBackgroundRequest => {
    const m = data as { type?: unknown; channel?: unknown; action?: unknown; id?: unknown } | null;
    return !!m && m.type === CLIENT_PLUGIN_REQUEST && typeof m.channel === "string" && typeof m.id === "number" && ACTIONS.has(m.action);
};

/** The answer as it is posted: the envelope the dock's `call` is answered in, as for the outside hosts (outside-dock.ts `dockOutsideMessage`). */
export const dockBackgroundMessage = (channel: string, answer: DockBackgroundAnswer) => ({
    type: CLIENT_PLUGIN_MESSAGE,
    channel,
    action: "reply" as const,
    ...answer,
    payload: { kind: "reply" as const, ...answer },
});

export type DockBackgroundDeps = {
    /** This frame's own origin. */
    mine: string;
    /** This frame's parent and the top window, as the browser has them. */
    frame: { parent: unknown; top: unknown };
    /** Who the dock, at `origin`, is entered as, read now from this origin's records ("": nobody). */
    user(origin: string): Promise<string>;
    chain(): Promise<string>;
    store: BackgroundStore;
    /**
     * Hands the dock's answer to the host of the page behind the channel named `channel`, which the window `source`
     * at `origin` opened. False: this frame has no such channel that is a page of an app the dock carries
     * (`Channel.page` under the dock's mark).
     */
    answered(origin: string, source: unknown, channel: string, ask: number, answer: BackgroundAnswer): boolean;
};

/** THE DOCK'S TOP PAGE, by the browser's word: the origin is the dock's (in this frame's own scheme and port) AND the window is this frame's parent AND that parent is the top window. */
export const isDockTop = (deps: Pick<DockBackgroundDeps, "mine" | "frame">, origin: string, source: unknown): boolean =>
    !!source && source === deps.frame.parent && deps.frame.parent === deps.frame.top && serviceFromOrigin(origin, deps.mine) === DOCK_APP;

/**
 * The dock's four actions for one frame. `answer` answers a message, in this order: who sent it, then what it is.
 * A LIVE LIST is one at a time: `tell` is given every later list, each read after the one before it was told (the
 * last one told is of the switches as they are).
 */
export const dockBackgrounds = (deps: DockBackgroundDeps) => {
    let live: { id: number; stop(): void } | undefined;
    const list = async (id: number, origin: string): Promise<DockBackgroundAnswer> => {
        try {
            const user = await deps.user(origin);
            if (!user) return { id, ok: false, why: "not-signed-in" };
            return { id, ok: true, apps: await deps.store.list(await deps.chain(), user) };
        } catch {
            return { id, ok: false, why: "unavailable" };
        }
    };
    const unwatch = (id?: number) => {
        if (!live || (id !== undefined && live.id !== id)) return;
        live.stop();
        live = undefined;
    };
    const answer = async (event: { origin: string; source: unknown; data: DockBackgroundRequest }, tell: (later: DockBackgroundAnswer) => void): Promise<DockBackgroundAnswer> => {
        const m = event.data;
        const no = (why: DockBackgroundWhy): DockBackgroundAnswer => ({ id: m.id, ok: false, why });
        if (!isDockTop(deps, event.origin, event.source)) return no("not-the-dock");
        if (m.action === "background-answer") {
            if (typeof m.ask !== "number" || !Number.isSafeInteger(m.ask) || !(ANSWERS as readonly unknown[]).includes(m.answer)) return no("not-an-answer");
            if (typeof m.shown_ms !== "number" || Number.isNaN(m.shown_ms)) return no("not-an-answer");
            // THE QUESTION WAS UP, where the answer allows something.
            if (m.answer === "allow" && m.shown_ms < SHOWN_AT_LEAST_MS) return no("too-soon");
            return deps.answered(event.origin, event.source, m.channel, m.ask, m.answer as BackgroundAnswer) ? { id: m.id, ok: true } : no("not-a-page");
        }
        // The switches are read and turned on the dock's own channel and no other.
        if (m.channel !== DOCK_CHANNEL) return no("not-the-dock");
        if (m.action === "background-unwatch") {
            unwatch(m.id);
            return { id: m.id, ok: true };
        }
        if (m.action === "background-list") {
            const first = await list(m.id, event.origin);
            if (m.live === true && first.ok) {
                unwatch();
                // (Each change is read after the one before it was told: the last list told is the switches as they are.)
                let turn: Promise<void> = Promise.resolve();
                const stop = deps.store.watch(() => {
                    turn = turn.then(async () => {
                        if (live?.id === m.id) tell(await list(m.id, event.origin));
                    });
                });
                live = { id: m.id, stop };
            }
            return first;
        }
        try {
            const user = await deps.user(event.origin);
            if (!user) return no("not-signed-in");
            if (!isApp(m.app) || typeof m.on !== "boolean") return no("not-an-app");
            const chain = await deps.chain();
            // THE DOCK TURNS THE SWITCH OF AN APP THAT ASKED: its settings list those, and no other app has one.
            if (!(await deps.store.get(chain, user, m.app))) return no("not-asked");
            await deps.store.set(chain, user, m.app, m.on);
            return { id: m.id, ok: true };
        } catch {
            return no("unavailable");
        }
    };
    return { answer, /** The live list, if there is one, is over (the frame is going). */ stop: () => unwatch() };
};

/**
 * WHO MAY HEAR THAT AN APP SENT A TRANSACTION IN THE BACKGROUND (`dock-background-acted`; host.ts `acted`): the window
 * `to.window` at `to.origin`, which opened the channel the host said it on, is told only if
 *   - it is THE DOCK'S TOP PAGE (`isDockTop`: the test the four actions above are taken by). Not an app's page,
 *     in a frame of the dock or at its own address; not a page of the dock that is not this frame's parent at the top;
 *   - THE DOCK IS ENTERED, NOW, AS THE ACCOUNT IT WAS SENT AS (`as`: whom the host that says it runs as), read here
 *     from this origin's records and never from a message. A dock switched to another account since is not told
 *     what the account before did.
 * What cannot be read is not told.
 */
export const hearsActed = async (deps: Pick<DockBackgroundDeps, "mine" | "frame" | "user">, to: { origin: string; window: unknown }, as: string | undefined): Promise<boolean> => {
    if (!as || !isDockTop(deps, to.origin, to.window)) return false;
    try {
        return (await deps.user(to.origin)) === as;
    } catch {
        return false;
    }
};
