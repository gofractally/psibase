// THE DOCK GIVES AN APP LEAVE TO READ THE PERSON'S LOG, AND TAKES IT BACK.
//
// The log of what this browser sent (./signed-rows.ts) is read by no app until the person gives one leave
// (./signed-reader.ts). The leave is a line [chain, account, app] in the log's own store. Nothing a page of an app
// or a plugin can send writes it. This is its writer and its reader: three actions the `/host.html` frame answers
// ONLY on a channel named `dock/<app>` and ONLY to the dock's top page, for THAT app, of who is signed in. They are
// the same three, checked the same way, as the dock's on the list of outside hosts (./outside-dock.ts, whose head
// says why the dock's word is taken for a press and why that adds no trust the dock does not already have).
//
//   signed-leave  { id }                                → { id, ok: true, allowed, at? }   (`at`: when it was given)
//   signed-allow  { id, app, asked: { app, shown_ms } } → { id, ok: true }   (said again: the same, nothing changes)
//   signed-deny   { id, app }                           → { id, ok: true }   (not there: the same)
//   refused                                             → { id, ok: false, why }
//
// WHAT THE SUPERVISOR CHECKS ITSELF:
//   - WHO SENT IT (`not-the-dock`): the origin is the dock's AND the window is this frame's parent AND that parent
//     is the top window; and the channel is `dock/<app>`.
//   - WHO IS SIGNED IN (`not-signed-in`): read by this frame from its own records, never from the message.
//   - WHICH APP (`not-this-app`): the line's `app` is the channel's app; and leave is GIVEN only while the dock
//     carries a page of that app to this frame (the app is one the person can be looking at). Asking and taking
//     back need no page: the dock's settings read and remove the leave of an app that is not open.
//   - THE LINE (`not-a-line`): `app` is an account name; in an allow, `asked` names the same app with a number.
//   - THE QUESTION WAS UP (`too-soon`): `shown_ms` at least 1200.
import { CLIENT_PLUGIN_MESSAGE, CLIENT_PLUGIN_REQUEST } from "@psibase/common-lib/messaging";

import { DOCK_APP, serviceFromOrigin } from "./origin";
import type { SignedStore } from "./signed-rows";

/** The least time the dock's question was on the screen when it was answered yes (ms): as for an outside host. */
export const SHOWN_AT_LEAST_MS = 1200;

const ACTIONS: ReadonlySet<unknown> = new Set(["signed-leave", "signed-allow", "signed-deny"]);

export type DockSignedRequest = {
    type: typeof CLIENT_PLUGIN_REQUEST;
    channel: string;
    action: "signed-leave" | "signed-allow" | "signed-deny";
    id: number;
    app?: unknown;
    asked?: unknown;
};
export type DockSignedWhy = "not-the-dock" | "not-signed-in" | "not-this-app" | "not-a-line" | "too-soon" | "unavailable";
export type DockSignedAnswer = { id: number; ok: true; allowed?: boolean; at?: number } | { id: number; ok: false; why: DockSignedWhy };

/** One of the three, with an id to answer by. (None is a request of the page library's.) */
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
    /** Who the dock is entered as, read now from this origin's records ("": nobody). */
    user(): Promise<string>;
    chain(): Promise<string>;
    store(): Promise<SignedStore>;
    /** Whether the dock carries a page of `app` to this frame now (outside-dock.ts `showsApp`). */
    shows(app: string): boolean;
};

const APP = /^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$/;
const isApp = (name: unknown): name is string => typeof name === "string" && name.length <= 18 && APP.test(name);
/** The app of a channel named `dock/<app>`; undefined for any other name. */
const channelApp = (channel: string): string | undefined => {
    const app = channel.startsWith("dock/") ? channel.slice(5) : undefined;
    return isApp(app) ? app : undefined;
};

/** Answers one of the three actions, checked in this order: who sent it, who is signed in, which app, the line, the question. */
export const dockSigned = async (event: { origin: string; source: unknown; data: DockSignedRequest }, deps: DockSignedDeps): Promise<DockSignedAnswer> => {
    const m = event.data;
    const no = (why: DockSignedWhy): DockSignedAnswer => ({ id: m.id, ok: false, why });
    const app = channelApp(m.channel);
    const top = !!event.source && event.source === deps.frame.parent && deps.frame.parent === deps.frame.top;
    if (!top || serviceFromOrigin(event.origin, deps.mine) !== DOCK_APP || !app) return no("not-the-dock");
    try {
        const user = await deps.user();
        if (!user) return no("not-signed-in");
        const [chain, store] = await Promise.all([deps.chain(), deps.store()]);
        if (m.action === "signed-leave") {
            const leave = (await store.readers(chain, user)).find((r) => r.app === app);
            return leave ? { id: m.id, ok: true, allowed: true, at: leave.at } : { id: m.id, ok: true, allowed: false };
        }
        // A LINE IS FOR THE CHANNEL'S APP: the dock does not write another app's leave on this channel.
        if (typeof m.app === "string" && m.app !== app) return no("not-this-app");
        if (!isApp(m.app)) return no("not-a-line");
        if (m.action === "signed-deny") {
            await store.setReader(chain, user, app, false);
            return { id: m.id, ok: true };
        }
        // Leave is given only for an app the person can be looking at (the dock's own app: its top page is that page).
        if (app !== DOCK_APP && !deps.shows(app)) return no("not-this-app");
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
