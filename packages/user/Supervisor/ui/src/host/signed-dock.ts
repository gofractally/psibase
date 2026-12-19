// THE DOCK GIVES AN APP LEAVE TO READ THE PERSON'S LOG, TAKES IT BACK, AND LISTS THE APPS THAT ASKED; AND IT ASKS
// WHAT WAS APPLIED AS THE PERSON, NOT SENT FROM THIS BROWSER, THAT THEY WERE NOT TOLD OF.
//
// The log of what this browser sent (./signed-rows.ts) is read by no app until the person gives one leave
// (./signed-reader.ts). The leave is a line [chain, account, app] in the log's own store. Nothing a page of an app
// or a plugin can send writes it. This is its writer and its reader: five actions the `/host.html` frame answers
// ONLY to the dock's top page, of who is signed in. They are in the shape of the dock's actions on the list of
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
//
// And two on the rows "elsewhere" (./signed-applied.ts: applied as the person, not sent from this browser). The
// frame posts each such transaction to the dock ONCE for a browser, when it is found (`dock-signed-elsewhere`), and
// only where the dock's top page is open then. So that one found while the dock was closed, or posted to a page
// that was loaded again before the person looked, is not lost:
//   signed-missed  { id }                                on `dock`
//                  → { id, ok: true, missed: [{ id, block, at, name }], more }: the rows "elsewhere" of who is
//                  signed in that the dock has not said the person was told of, newest first, `MOST_MISSED` at the
//                  most (`more`: there are others). `id`: the transaction's; `at` and `name`: the row's place.
//   signed-told    { id, ids }                           on `dock` → { id, ok: true }
//                  the person has been shown these transactions (their ids, 64 hex digits each, `MOST_TOLD` a call
//                  at the most; more, or anything else: `not-a-line`). An id with no such row changes nothing.
//                  The dock says it for what `signed-missed` listed and for what was posted to it alike.
//   refused                                              → { id, ok: false, why }, and nothing changed.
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

const ACTIONS: ReadonlySet<unknown> = new Set(["signed-leave", "signed-allow", "signed-deny", "signed-list", "signed-unwatch", "signed-missed", "signed-told"]);

/**
 * THE APP FOR THE RECORD: the one app made to show the person this log (packages/user/Activity). The frame says its
 * name in its ready message (`signedReader`, host-entry.ts), beside what it answers, so that the dock can open it at
 * a row without the dock's own code naming an app. It says nothing of leave (that app asks as any other does) nor of
 * whether the app is installed on this network.
 * AWAITING THE OWNER'S WORD (SIGNED-LOG.md, "For Home"): whether a trusted host names the reader at all, and whether as
 * a constant, a setting of the network's or one of the person's. Home does not rely on it until then.
 */
export const SIGNED_READER_APP = "activity";

/** The most rows one `signed-missed` lists. */
export const MOST_MISSED = 50;
/** The most ids one `signed-told` names. */
export const MOST_TOLD = 64;
const ID = /^[0-9a-f]{64}$/;

/** The dock's own channel: where its settings list the apps and turn a switch. */
export const DOCK_CHANNEL = "dock";

export type DockSignedRequest = {
    type: typeof CLIENT_PLUGIN_REQUEST;
    channel: string;
    action: "signed-leave" | "signed-allow" | "signed-deny" | "signed-list" | "signed-unwatch" | "signed-missed" | "signed-told";
    id: number;
    app?: unknown;
    asked?: unknown;
    live?: unknown;
    ids?: unknown;
};
/** A transaction applied as the person that this browser did not send: its id, the block the chain's event named, and its row's place. */
export type DockSignedMissed = { id: string; block: number; at: number; name: string };
export type DockSignedWhy = "not-the-dock" | "not-signed-in" | "not-this-app" | "not-a-line" | "too-soon" | "not-asked" | "unavailable";
export type DockSignedAnswer = { id: number; ok: true; allowed?: boolean; at?: number; apps?: Reader[]; missed?: DockSignedMissed[]; more?: boolean } | { id: number; ok: false; why: DockSignedWhy };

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
        if (m.action === "signed-missed" || m.action === "signed-told") {
            // What the person was not told of is the dock's own to ask and to say, on its own channel and no other.
            if (m.channel !== DOCK_CHANNEL) return no("not-the-dock");
            const ids = m.ids;
            if (m.action === "signed-told" && !(Array.isArray(ids) && ids.length <= MOST_TOLD && ids.every((id) => typeof id === "string" && ID.test(id)))) return no("not-a-line");
            try {
                const user = await deps.user(event.origin);
                if (!user) return no("not-signed-in");
                const [chain, store] = await Promise.all([deps.chain(), deps.store()]);
                if (m.action === "signed-told") {
                    await store.told(chain, user, ids as string[], Date.now());
                    return { id: m.id, ok: true };
                }
                const { rows, more } = await store.missed(chain, user, MOST_MISSED);
                return { id: m.id, ok: true, missed: rows.map((row) => ({ id: row.id, block: row.applied?.block ?? 0, at: row.at, name: row.name })), more };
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
