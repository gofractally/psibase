// THE DOCK GIVES AN APP LEAVE TO READ THE PERSON'S LOG, TAKES IT BACK, AND LISTS THE APPS THAT ASKED.
//
// The log of what this browser sent (./signed-rows.ts) is read by no app until the person gives one leave
// (./signed-reader.ts). The leave is a line [chain, account, app] in the log's own store. Nothing a page of an app
// or a plugin can send writes it. This is its writer and its reader: five actions the `/host.html` frame answers
// ONLY to the dock's top page, of who is signed in (and two more, below, by which the dock answers a question about
// the log's settings). They are in the shape of the dock's actions on the list of
// outside hosts (./outside-dock.ts, whose head says why the dock's word is taken for a press and why that adds no
// trust the dock does not already have) and on the background switches (BACKGROUND-SEND.md, "For Home").
//
//   signed-leave   { id }                                on `dock/<app>`
//                  → { id, ok: true, allowed, at? }      the app's line (`at`: when it was written; none: never asked)
//   signed-allow   { id, app, asked: { app, shown_ms } } → { id, ok: true }   (said again: the same, nothing changes)
//   signed-deny    { id, app }                           → { id, ok: true }
//                  each on ONE OF THREE channels:
//                    - THE CHANNEL OF A PAGE of that app which the dock carries: where the dock answers the
//                      question the frame put there (`dock-signed-ask`, ./signed-ask.ts). "Not now" and a question
//                      closed with nothing pressed are a `signed-deny`: the app then has a line, and is listed;
//                    - `dock/<app>`, the dock's own channel for that app: leave is given there only while the dock
//                      carries a page of the app;
//                    - `dock`, the dock's own: THE SWITCH IN ITS SETTINGS, with no page open, and only for an app
//                      that HAS a line (`not-asked` for one that has none: the settings turn the switch of an app
//                      that asked, and of no other). `shown_ms` is then how long the row was in view.
//   signed-list    { id, live? }                         on `dock`
//                  → { id, ok: true, apps: [{ app, allowed, at }] }: every app with a line, of who is signed in, by
//                  name. With `live: true` THE SAME MESSAGE, WITH THE SAME ID, COMES AGAIN after every change of a
//                  line, until `signed-unwatch` or another live list.
//   signed-unwatch { id }                                on `dock` → { id, ok: true }: that live list is over.
//   signed-keep-yes { id, ask, shown_ms }                → { id, ok: true }
//   signed-keep-no  { id, ask }                          → { id, ok: true }
//                  THE DOCK'S ANSWER TO "THIS LOWERS A LIMIT OF YOUR RECORDS" (`dock-signed-keep`, ./signed-keep.ts),
//                  only on THE CHANNEL OF THE PAGE the question was put for; `ask` is the question's number.
//                  `not-asked`: no such question is up on that channel for who is signed in. A sheet closed with
//                  nothing pressed is a `signed-keep-no`.
//   refused                                              → { id, ok: false, why }, and nothing changed.
//   level          { level }                             on `dock`, WITH NO ID: nobody is answered. How the dock's
//                  window runs, which the log goes by for "everything is kept" (`dockLevel`, below).
//
// WHAT THE SUPERVISOR CHECKS ITSELF:
//   - WHO SENT IT (`not-the-dock`): the origin is the dock's (in this frame's scheme and port) AND the window is
//     this frame's parent AND that parent is the top window; and the channel is one the action is taken on.
//   - WHO IS SIGNED IN (`not-signed-in`): read by this frame from its own records at each message and at each
//     change it tells, never from the message.
//   - WHICH APP (`not-this-app`): on a page's channel and on `dock/<app>` the line's `app` is that channel's app;
//     and on `dock/<app>` leave is GIVEN only while the dock carries a page of that app to this frame.
//   - THE LINE (`not-a-line`): `app` is an account name; in an allow, `asked` names the same app with a number.
//   - THE QUESTION WAS UP (`too-soon`): `shown_ms` at least 1200.
//   - (`not-asked`) on `dock`: the app has no line.
//   - (`unavailable`) the browser refused the storage.
import { CLIENT_PLUGIN_MESSAGE, CLIENT_PLUGIN_REQUEST } from "@psibase/common-lib/messaging";

import { appNamePattern } from "../../../../../shared-ui/lib/account-form.ts";

import { DOCK_APP, serviceFromOrigin } from "./origin";
import type { Reader, SignedStore } from "./signed-rows";

/** The least time the dock's question was on the screen when it was answered yes (ms): as for an outside host. */
export const SHOWN_AT_LEAST_MS = 1200;

const ACTIONS: ReadonlySet<unknown> = new Set(["signed-leave", "signed-allow", "signed-deny", "signed-list", "signed-unwatch", "signed-keep-yes", "signed-keep-no"]);

/** The dock's own channel: where its settings list the apps and turn a switch. */
export const DOCK_CHANNEL = "dock";

export type DockSignedRequest = {
    type: typeof CLIENT_PLUGIN_REQUEST;
    channel: string;
    action: "signed-leave" | "signed-allow" | "signed-deny" | "signed-list" | "signed-unwatch" | "signed-keep-yes" | "signed-keep-no";
    id: number;
    app?: unknown;
    asked?: unknown;
    live?: unknown;
    ask?: unknown;
    shown_ms?: unknown;
};
export type DockSignedWhy = "not-the-dock" | "not-signed-in" | "not-this-app" | "not-a-line" | "too-soon" | "not-asked" | "unavailable";
export type DockSignedAnswer = { id: number; ok: true; allowed?: boolean; at?: number; apps?: Reader[] } | { id: number; ok: false; why: DockSignedWhy };

/** One of the seven, with an id to answer by. (None is a request of the page library's.) */
export const isDockSignedRequest = (data: unknown): data is DockSignedRequest => {
    const m = data as { type?: unknown; channel?: unknown; action?: unknown; id?: unknown } | null;
    return !!m && m.type === CLIENT_PLUGIN_REQUEST && typeof m.channel === "string" && typeof m.id === "number" && ACTIONS.has(m.action);
};

/** The answer as it is posted: the envelope the dock's `call` is answered in, as the outside list's is. */
export const dockSignedMessage = (channel: string, answer: DockSignedAnswer) => ({
    type: CLIENT_PLUGIN_MESSAGE,
    channel,
    action: "reply" as const,
    ...answer,
    payload: { kind: "reply" as const, ...answer },
});

export type DockSignedDeps = {
    /** This frame's own origin. */
    mine: string;
    /** This frame's parent and the top window, as the browser has them. */
    frame: { parent: unknown; top: unknown };
    /** Who the dock, at `origin`, is entered as, read now from this origin's records ("": nobody). */
    user(origin: string): Promise<string>;
    chain(): Promise<string>;
    store(): Promise<SignedStore>;
    /** Whether the dock at `origin` carries a page of `app` to this frame now (outside-dock.ts `showsApp`). */
    shows(app: string, origin: string): boolean;
    /**
     * The app of the page behind the channel named `channel`, which the window `source` at `origin` opened, where
     * that is a page of an app the dock carries to this frame; undefined for any other channel.
     */
    pageApp(origin: string, source: unknown, channel: string): string | undefined;
    /**
     * The dock's answer to the question numbered `ask` that was put on `channel` (of the window at `origin`) for
     * `account` (./signed-keep.ts `keepAsks`). False: no such question is up.
     */
    keepAnswer(origin: string, channel: string, ask: number, account: string, yes: boolean): boolean;
};

const APP = appNamePattern;
const isApp = (name: unknown): name is string => typeof name === "string" && APP.test(name);
/** The app of a channel named `dock/<app>`; undefined for any other name. */
const channelApp = (channel: string): string | undefined => {
    const app = channel.startsWith("dock/") ? channel.slice(5) : undefined;
    return isApp(app) ? app : undefined;
};

/** THE DOCK'S TOP PAGE, by the browser's word: the origin is the dock's AND the window is this frame's parent AND that parent is the top window. */
export const isDockTop = (deps: Pick<DockSignedDeps, "mine" | "frame">, origin: string, source: unknown): boolean =>
    !!source && source === deps.frame.parent && deps.frame.parent === deps.frame.top && serviceFromOrigin(origin, deps.mine) === DOCK_APP;

/**
 * THE DOCK SAYS HOW ITS WINDOW RUNS: `{ type, channel: "dock", action: "level", level }`, WITH NO ID AND NO ANSWER.
 * `level` is "web" (a tab of a browser), "installed" (the installed app), "light" or "full" (a node of the
 * person's own). The dock says it when this frame is up and at every change of it. It is what "everything is kept"
 * goes by, beside the browser's own word (./signed-rows.ts `keptHere`), and it is held in this window's memory
 * only (`tellLevel`): a level is a window's, so it is written nowhere another window would read it.
 */
export type DockLevel = { type: typeof CLIENT_PLUGIN_REQUEST; channel: typeof DOCK_CHANNEL; action: "level"; level?: unknown };
/** That message, by its shape. Who said it is checked where it is taken (`dockLevel`), and which word it is where it is kept (`tellLevel`). */
export const isDockLevel = (data: unknown): data is DockLevel => {
    const m = data as { type?: unknown; channel?: unknown; action?: unknown } | null;
    return !!m && m.type === CLIENT_PLUGIN_REQUEST && m.channel === DOCK_CHANNEL && m.action === "level";
};
/**
 * The word is taken ONLY FROM THE DOCK'S TOP PAGE (`isDockTop`, as the seven below are): a page of an app, or a
 * window that is not this frame's parent, can neither make this window keep everything nor take that back. `tell`
 * is handed the word as it came; from anybody else nothing is told, and nobody is answered.
 */
export const dockLevel = (deps: Pick<DockSignedDeps, "mine" | "frame">, event: { data: DockLevel; origin: string; source: unknown }, tell: (level: unknown) => void): void => {
    if (isDockTop(deps, event.origin, event.source)) tell(event.data.level);
};

/**
 * The dock's seven actions for one frame. `answer` answers a message, checked in this order: who sent it, on which
 * channel, who is signed in, which app, the line, the question. A LIVE LIST is one at a time: `tell` is given every
 * later list, each read after the one before it was told (the last one told is the lines as they are).
 */
export const dockSigneds = (deps: DockSignedDeps) => {
    let live: { id: number; stop(): void } | undefined;
    const list = async (id: number, origin: string): Promise<DockSignedAnswer> => {
        try {
            const user = await deps.user(origin);
            if (!user) return { id, ok: false, why: "not-signed-in" };
            const [chain, store] = await Promise.all([deps.chain(), deps.store()]);
            return { id, ok: true, apps: await store.readers(chain, user) };
        } catch {
            return { id, ok: false, why: "unavailable" };
        }
    };
    const unwatch = (id?: number) => {
        if (!live || (id !== undefined && live.id !== id)) return;
        live.stop();
        live = undefined;
    };
    const answer = async (event: { origin: string; source: unknown; data: DockSignedRequest }, tell: (later: DockSignedAnswer) => void): Promise<DockSignedAnswer> => {
        const m = event.data;
        const no = (why: DockSignedWhy): DockSignedAnswer => ({ id: m.id, ok: false, why });
        if (!isDockTop(deps, event.origin, event.source)) return no("not-the-dock");
        if (m.action === "signed-list" || m.action === "signed-unwatch") {
            // The apps are listed on the dock's own channel and no other.
            if (m.channel !== DOCK_CHANNEL) return no("not-the-dock");
            if (m.action === "signed-unwatch") {
                unwatch(m.id);
                return { id: m.id, ok: true };
            }
            const first = await list(m.id, event.origin);
            if (m.live === true && first.ok) {
                unwatch();
                try {
                    // (Each change is read after the one before it was told: the last list told is the lines as they are.)
                    let turn: Promise<void> = Promise.resolve();
                    const stop = (await deps.store()).watch(() => {
                        turn = turn.then(async () => {
                            if (live?.id === m.id) tell(await list(m.id, event.origin));
                        });
                    });
                    live = { id: m.id, stop };
                } catch {
                    return no("unavailable");
                }
            }
            return first;
        }
        if (m.action === "signed-keep-yes" || m.action === "signed-keep-no") {
            // On the channel of a page the dock carries, and no other: that is where the question was put.
            if (!deps.pageApp(event.origin, event.source, m.channel)) return no("not-the-dock");
            try {
                const user = await deps.user(event.origin);
                if (!user) return no("not-signed-in");
                if (typeof m.ask !== "number") return no("not-a-line");
                if (m.action === "signed-keep-yes") {
                    if (typeof m.shown_ms !== "number" || Number.isNaN(m.shown_ms)) return no("not-a-line");
                    if (m.shown_ms < SHOWN_AT_LEAST_MS) return no("too-soon");
                }
                return deps.keepAnswer(event.origin, m.channel, m.ask, user, m.action === "signed-keep-yes") ? { id: m.id, ok: true } : no("not-asked");
            } catch {
                return no("unavailable");
            }
        }
        // WHICH CHANNEL, AND SO WHICH APP: the dock's own for the app, a page of the app that the dock carries, or
        // (a switch in the settings) the dock's own, where the app is the line's.
        const settings = m.channel === DOCK_CHANNEL && m.action !== "signed-leave";
        const own = channelApp(m.channel);
        const paged = own ? undefined : deps.pageApp(event.origin, event.source, m.channel);
        const app = settings ? (isApp(m.app) ? m.app : undefined) : (own ?? paged);
        if (!settings && !app) return no("not-the-dock");
        if (m.action === "signed-leave" && !own) return no("not-the-dock");
        try {
            const user = await deps.user(event.origin);
            if (!user) return no("not-signed-in");
            const [chain, store] = await Promise.all([deps.chain(), deps.store()]);
            if (m.action === "signed-leave") {
                const line = await store.reader(chain, user, app!);
                return line ? { id: m.id, ok: true, allowed: line.allowed, at: line.at } : { id: m.id, ok: true, allowed: false };
            }
            // A LINE IS FOR THE CHANNEL'S APP: the dock does not write another app's leave on an app's channel.
            if (!settings && typeof m.app === "string" && m.app !== app) return no("not-this-app");
            if (!isApp(m.app) || !app) return no("not-a-line");
            // THE SETTINGS TURN THE SWITCH OF AN APP THAT ASKED, and of no other.
            if (settings && !(await store.reader(chain, user, app))) return no("not-asked");
            if (m.action === "signed-deny") {
                await store.setReader(chain, user, app, false);
                return { id: m.id, ok: true };
            }
            // On the dock's own channel for an app, leave is given only for an app the person can be looking at (the
            // dock's own app: its top page is that page). A page's channel IS such a page; the settings' switch is of
            // an app that was asked for before.
            if (own && app !== DOCK_APP && !deps.shows(app, event.origin)) return no("not-this-app");
            const asked = m.asked as { app?: unknown; shown_ms?: unknown } | null | undefined;
            if (!asked || typeof asked !== "object" || asked.app !== app) return no("not-a-line");
            if (typeof asked.shown_ms !== "number" || Number.isNaN(asked.shown_ms)) return no("not-a-line");
            if (asked.shown_ms < SHOWN_AT_LEAST_MS) return no("too-soon");
            await store.setReader(chain, user, app, true);
            return { id: m.id, ok: true };
        } catch {
            return no("unavailable");
        }
    };
    return { answer, /** The live list, if there is one, is over (the frame is going). */ stop: () => unwatch() };
};
