// THE DOCK READS AND CHANGES THE USER'S LIST OF OUTSIDE HOSTS
// (gofractally/psibase#2456; ../../../OUTSIDE-HOSTS.md, "The dock's four
// actions"). The list (outside-store.ts) says which app, through which app's
// plugin, may contact which host outside the network. Until now nothing a
// message could reach wrote it. This is its second writer and its reader:
// four actions the `/host.html` frame answers ONLY on a channel named
// `dock/<app>` and ONLY to the dock's top page, for THAT app's lines of who
// is signed in.
//
//   outside-list    { id }                                   → { id, ok: true, lines: [{ app, via, host, at, refused? }] }
//   outside-add     { id, app, via, host,
//                     asked: { app, via, host, shown_ms } }  → { id, ok: true }   (said again: the same, nothing changes)
//   outside-refuse  { id, app, via, host,
//                     asked: { app, via, host, shown_ms } }  → { id, ok: true }   (said again: the same, nothing changes)
//   outside-remove  { id, app, via, host }                   → { id, ok: true }   (not there: the same)
//   refused                                                  → { id, ok: false, why }
//
// A LINE IS ALLOWED OR REFUSED (outside-store.ts). `outside-add` writes it
// allowed, `outside-refuse` writes it refused (the person pressed "Don't
// allow", or left a row of the dock's sheet unticked), each taking the other
// away; `outside-remove` takes the line away whichever it is; `outside-list`
// says each line, a refused one with `refused: true`. A REFUSED LINE ALLOWS
// NOTHING and this frame decides nothing by it: a plugin's request to that
// host is `not-allowed`, as for a host with no line. It is kept so that the
// dock, which reads it here, does not put its question again.
//
// THE PRESS IS THE DOCK'S WORD. A line is added because the person pressed
// "Allow" on a question the dock drew in its own page. The supervisor CANNOT
// see that press: a browser gives a press to the page it was made in, the
// pages above it and same-origin frames below, never down to a frame of
// another origin, which is what this frame is under the dock's page. So that
// there was a question, that it named this line, and that it was pressed, is
// taken on the dock's word (`asked`). WHY THAT ADDS NO NEW TRUST: the dock's
// page is not an app author's code; it is the network's own client at an
// account no app can take (origin.ts, "WHY THE DOCK IS ADMITTED"). It already
// starts every app the person sees, speaks for each of them to this frame
// (shell.ts) and draws every consent sheet over them: a dock that lied about
// a press could already show the person anything and have any app's own
// actions signed. If the supervisor is ever to hold the press itself, the
// button has to be drawn in a frame of the supervisor's own origin, and that
// frame sends the add; the actions stay as they are.
//
// WHAT THE SUPERVISOR CHECKS ITSELF, all it can see:
//   - WHO SENT IT (`not-the-dock`): the browser's word for the origin (the
//     dock's, in this frame's own scheme and port) AND for the window (this
//     frame's parent, and that parent is the TOP window). An app's page has
//     another origin, whatever it names its channel; a frame of the dock's
//     origin nested under some other page is not the top; an app's page shown
//     BY the dock talks to its own frame of this host, whose parent is that
//     page. And the channel is `dock/<app>`, the name the dock gives its own
//     channels and gives no page's (Home ui/src/carry.ts carries a page's
//     channel as `<app>:<n>:<its name>`).
//   - WHO IS SIGNED IN (`not-signed-in`): read by this frame from its own
//     records at each message, never from the message. Nobody: refused.
//   - WHICH APP (`not-this-app`): a line's `app` is the channel's app, so the
//     dock writes for the app it is speaking of and no other in one message;
//     and an ADD is taken only while the dock carries a page of that app to
//     this frame (`showsApp`: the app is one the person can be looking at;
//     for the dock's own app the page is the dock's top page itself). A
//     REFUSAL is taken under the same condition: it is the other answer to
//     the same question.
//     A list and a remove need no page: the dock's settings read and shrink
//     the list of an app that is not open, and neither allows anything.
//   - THE LINE (`not-a-line`): `app` and `via` are account names as the store
//     takes them; `host` is a host the store takes (outside.ts `hostFault`: a
//     name, or a name and a port), kept exactly as written: `a.example` and
//     `a.example:8443` are two lines, and neither is the other's; in an add
//     and in a refusal `asked` is the same triple with a number `shown_ms`.
//   - THE QUESTION WAS UP (`too-soon`): `shown_ms` at least 1200.
//   - THE BOUND (`full`): at most 16 ALLOWED hosts for one (app, via). Of
//     REFUSED hosts one (app, via) keeps the 16 last written: a seventeenth
//     takes the oldest away (a refusal that could not be written would have
//     the person asked again).
// No development exception: no http host, no other origin, no map of ports.
//
// WHAT THIS DOES NOT CHANGE: what a plugin may fetch and how the list is
// enforced (host.ts rules 1 to 3; `/outside.html` reads the list itself,
// outside.ts `outsideIfAllowed`). A plugin and an app's page still have no
// way to the list.
import { CLIENT_PLUGIN_MESSAGE, CLIENT_PLUGIN_REQUEST } from "@psibase/common-lib/messaging";

import { DOCK_APP, serviceFromOrigin } from "./origin";
import { hostFault } from "./outside";
import { type Line, type OutsideStore, isApp } from "./outside-store";

/** The least time the dock's question was on the screen when "Allow" was pressed (ms). */
export const SHOWN_AT_LEAST_MS = 1200;
/** The most ALLOWED hosts one (app, via) has; and the most REFUSED ones it keeps (the last written). */
export const MOST_HOSTS = 16;

const ACTIONS: ReadonlySet<unknown> = new Set(["outside-list", "outside-add", "outside-refuse", "outside-remove"]);

export type DockOutsideRequest = {
    type: typeof CLIENT_PLUGIN_REQUEST;
    channel: string;
    action: "outside-list" | "outside-add" | "outside-refuse" | "outside-remove";
    id: number;
    app?: unknown;
    via?: unknown;
    host?: unknown;
    asked?: unknown;
};

/** Why not. The last is not one of the dock's six: the list could not be read or written (storage refused). */
export type DockOutsideWhy = "not-the-dock" | "not-signed-in" | "not-this-app" | "not-a-line" | "too-soon" | "full" | "unavailable";
export type DockOutsideAnswer = { id: number; ok: true; lines?: Line[] } | { id: number; ok: false; why: DockOutsideWhy };

/** One of the four, with an id to answer by. (None of them is a request of the page library's: `isClientPluginRequest` is false for each.) */
export const isDockOutsideRequest = (data: unknown): data is DockOutsideRequest => {
    const m = data as { type?: unknown; channel?: unknown; action?: unknown; id?: unknown } | null;
    return !!m && m.type === CLIENT_PLUGIN_REQUEST && typeof m.channel === "string" && typeof m.id === "number" && ACTIONS.has(m.action);
};

/**
 * The answer as it is posted: the envelope the dock's `call` is answered in (`payload`, kind `reply`), and the same
 * members beside it with `action: "reply"`, as the proposal wrote them.
 */
export const dockOutsideMessage = (channel: string, answer: DockOutsideAnswer) => ({
    type: CLIENT_PLUGIN_MESSAGE,
    channel,
    action: "reply" as const,
    ...answer,
    payload: { kind: "reply" as const, ...answer },
});

export type DockOutsideDeps = {
    /** This frame's own origin. */
    mine: string;
    /** This frame's parent and the top window, as the browser has them. */
    frame: { parent: unknown; top: unknown };
    /** Who the dock is entered as, read now from this origin's records ("": nobody). */
    user(): Promise<string>;
    chain(): Promise<string>;
    store: OutsideStore;
    /** Whether the dock carries a page of `app` to this frame now (`showsApp`). */
    shows(app: string): boolean;
};

/**
 * Whether a page of `app` is open under the dock at `dockOrigin`, as far as this frame can see: an open channel
 * that this frame made as the dock's (the origin that opened it was the dock's), the view of `app`, and not the
 * dock's own channel to the app's plugin (`dock/<app>`, which the dock opens with no page of the app).
 */
export const showsApp = (
    channels: Iterable<{ origin: string; name: string; app: string; shell: string | undefined; closed: boolean }>,
    app: string,
    dockOrigin: string,
): boolean => {
    for (const c of channels) if (!c.closed && c.origin === dockOrigin && c.shell === DOCK_APP && c.app === app && c.name !== "dock" && !c.name.startsWith("dock/")) return true;
    return false;
};

/** The app of a channel named `dock/<app>`; undefined for any other name. */
const channelApp = (channel: string): string | undefined => {
    const app = channel.startsWith("dock/") ? channel.slice(5) : undefined;
    return isApp(app) ? app : undefined;
};

/** A line of the form the dock may write: two account names and an exact host, with its port where it has one (`hostFault` says what a port is). */
const lineOf = (m: { app?: unknown; via?: unknown; host?: unknown }): { app: string; via: string; host: string } | undefined =>
    isApp(m.app) && isApp(m.via) && typeof m.host === "string" && !hostFault(m.host) ? { app: m.app, via: m.via, host: m.host } : undefined;

/** Adds and refusals are taken one at a time: two sent together do not both find room for the sixteenth. */
let adding: Promise<unknown> = Promise.resolve();

/**
 * Answers one of the four actions. THE PRESS IS THE DOCK'S WORD (the head of this file says why the supervisor
 * cannot see it and why taking it adds no trust); everything else is checked here, in this order: who sent it,
 * who is signed in, which app, the line, the question, the bound.
 */
export const dockOutside = async (event: { origin: string; source: unknown; data: DockOutsideRequest }, deps: DockOutsideDeps): Promise<DockOutsideAnswer> => {
    const m = event.data;
    const no = (why: DockOutsideWhy): DockOutsideAnswer => ({ id: m.id, ok: false, why });
    // THE DOCK'S TOP PAGE: the origin is the dock's AND the window is this frame's parent AND that parent is the
    // top window. And the channel is the dock's own for an app.
    const app = channelApp(m.channel);
    const top = !!event.source && event.source === deps.frame.parent && deps.frame.parent === deps.frame.top;
    if (!top || serviceFromOrigin(event.origin, deps.mine) !== DOCK_APP || !app) return no("not-the-dock");
    try {
        const user = await deps.user();
        if (!user) return no("not-signed-in");
        const chain = await deps.chain();
        if (m.action === "outside-list") return { id: m.id, ok: true, lines: (await deps.store.list(chain, user)).filter((l) => l.app === app) };
        // A LINE IS FOR THE CHANNEL'S APP: the dock does not write another app's line on this channel.
        if (typeof m.app === "string" && m.app !== app) return no("not-this-app");
        const line = lineOf(m);
        if (!line) return no("not-a-line");
        if (m.action === "outside-remove") {
            await deps.store.set(chain, user, line.app, line.via, line.host, false);
            return { id: m.id, ok: true };
        }
        // An add or a refusal: only for an app the person can be looking at (the dock's own app: its top page is that page).
        if (app !== DOCK_APP && !deps.shows(app)) return no("not-this-app");
        const asked = m.asked as { app?: unknown; via?: unknown; host?: unknown; shown_ms?: unknown } | null | undefined;
        if (!asked || typeof asked !== "object" || asked.app !== line.app || asked.via !== line.via || asked.host !== line.host) return no("not-a-line");
        if (typeof asked.shown_ms !== "number" || Number.isNaN(asked.shown_ms)) return no("not-a-line");
        if (asked.shown_ms < SHOWN_AT_LEAST_MS) return no("too-soon");
        const add = async (): Promise<DockOutsideAnswer> => {
            const there = (await deps.store.list(chain, user)).filter((l) => l.app === line.app && l.via === line.via);
            if (m.action === "outside-refuse") {
                // THE PERSON SAID NO: the line is written refused (an allowance of it goes). The last 16 are kept.
                const refused = there.filter((l) => l.refused && l.host !== line.host);
                if (refused.length >= MOST_HOSTS) {
                    const oldest = refused.reduce((a, b) => (b.at < a.at || (b.at === a.at && b.host < a.host) ? b : a));
                    await deps.store.set(chain, user, oldest.app, oldest.via, oldest.host, false);
                }
                await deps.store.refuse(chain, user, line.app, line.via, line.host);
                return { id: m.id, ok: true };
            }
            // (A refused line is no allowance and has no place among the sixteen: only what is allowed is counted.)
            const allowed = there.filter((l) => !l.refused);
            if (allowed.some((l) => l.host === line.host)) return { id: m.id, ok: true };
            if (allowed.length >= MOST_HOSTS) return no("full");
            await deps.store.set(chain, user, line.app, line.via, line.host, true);
            return { id: m.id, ok: true };
        };
        const said = adding.then(add, add);
        adding = said.catch(() => undefined);
        return await said;
    } catch {
        return no("unavailable");
    }
};
