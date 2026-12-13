// THE DOCK RINGS FOR AN APP (the owner, 2026-12-13: "home should be able to ring for the chat app... if the user
// grants chat permission to ring"). A dock feature any app can be granted, not a special case of one.
//
// WHAT IT IS. An app's page that is NOT SHOWN (its frame was loaded behind for what the dock held for it, or it is
// open behind another app) has something the person must answer now: somebody is calling. It asks the dock, and the
// dock rings: A BAR OF THE DOCK'S OWN over whatever is in front, and its own sound. The person answers there.
//
// THE GRANT is the person's, app by app, in the dock's Settings ("May ring you", off for every app; desk.ts
// `mayRing`). Without it the app is told "not-allowed" and nothing is shown. A ring is a way to put words in front
// of the person, so:
//   - ONLY THE APP'S OWN FRAME, made by the dock for an app the account has installed, is heard (`allowed`; the app
//     is the frame's, never the message's);
//   - THE BAR HOLDS ONLY WHAT THE DOCK KNOWS: the app (its account first), that it says `from` is calling, and
//     whether with video. `from` must be a well-made account name; `kind` is one of two words; NO OTHER TEXT of the
//     app's, or of whoever called, is taken or shown. (The dock cannot know who is calling: the call is sealed to
//     the app. The app says the account it VERIFIED, and the bar says that the app says so.)
//   - ONE RING AT A TIME in the dock ("busy"), at most `RING_MS` each whatever the app asks, and at most `RING_MAX`
//     in `RING_WINDOW_MS` for an app, of which at most `RING_MAX_FROM` for one account it says is calling
//     ("too-often"): one caller cannot use up what the app is given;
//   - NOT FROM A PAGE THAT IS SHOWN: what the person is looking at rings for itself, and puts no bar of the dock's
//     over itself;
//   - THE BAR TAKES NO PRESS FOR A MOMENT AFTER IT COMES UP (`pressHold`): the app chose when it came up, and a press
//     the person was already making for what was in front must not land on Accept;
//   - the bar carries the one press that takes the grant away.
//
// THE ANSWER the app gets, once: "accept" (the dock brought it to the front first), "decline", "timeout", "stopped"
// (the app itself said the ring is over: the caller gave up, another device answered), "not-allowed", "too-often",
// "busy". This file decides; main.ts draws the bar and plays the sound.
import { isAccount } from "./peer";

/** How long the dock rings for one asking: a call's own time. */
export const RING_MS = 45_000;
/** The most rings an app is given in `RING_WINDOW_MS`. */
export const RING_MAX = 6;
/** The most of those for ONE account the app says is calling. */
export const RING_MAX_FROM = 3;
export const RING_WINDOW_MS = 10 * 60_000;

export type RingKind = "voice" | "video";
export type RingAnswer = "accept" | "decline" | "timeout" | "stopped" | "not-allowed" | "too-often" | "busy";
/** What the bar says: nothing but these. */
export interface Ringing {
    app: string;
    from: string;
    kind: RingKind;
}

/** A ring's id is the app's own word for it, used only to stop it: short, plain characters. */
const RING_ID = /^[A-Za-z0-9_-]{1,64}$/;

export const ringRouter = <Page>(deps: {
    /** Whether `app`'s own frame may ring now: somebody is signed in, the app is in the account's dock, and it has the grant. */
    allowed(app: string): boolean;
    /** Whether the page is shown to the person now. A page that is rings for itself. (Not given: no page is.) */
    shown?(page: Page): boolean;
    /** To a page's window, at its app's origin. */
    tell(page: Page, message: object): void;
    /** The app is brought to the front (the person accepted). */
    front(app: string): void;
    /** What `ringing()` says changed. */
    changed(): void;
    now?: () => number;
    later?: (run: () => void, ms: number) => () => void;
}) => {
    const now = deps.now ?? (() => Date.now());
    const later =
        deps.later ??
        ((run: () => void, ms: number) => {
            const timer = setTimeout(run, ms);
            return () => clearTimeout(timer);
        });
    let current: (Ringing & { page: Page; asked: number; ring: string; stop: () => void }) | undefined;
    const rang = new Map<string, { at: number; from: string }[]>();
    const answer = (page: Page, asked: number, value: RingAnswer | boolean) => deps.tell(page, { dock: 1, type: "ring-reply", id: asked, value });
    /** The ring is over with `value`: the app is told once, and the bar goes. */
    const end = (value: RingAnswer | undefined) => {
        const was = current;
        if (!was) return;
        current = undefined;
        was.stop();
        if (value) answer(was.page, was.asked, value);
        deps.changed();
    };
    return {
        /** What the dock's bar shows now. */
        ringing: (): Ringing | undefined => (current ? { app: current.app, from: current.from, kind: current.kind } : undefined),
        /** The person pressed Accept: the app comes to the front, then it is told. */
        accept() {
            const app = current?.app;
            if (!app) return;
            deps.front(app);
            end("accept");
        },
        decline: () => end("decline"),
        /** The grant was taken away (in Settings, or by the bar's own press): a ring of that app stops. */
        revoked(app: string) {
            if (current?.app === app) end("not-allowed");
        },
        /** The page is gone (its frame was discarded): nobody is left to tell. */
        gone(page: Page) {
            if (current?.page === page) end(undefined);
        },
        /** Another account, or nobody: nothing of the one before rings on. */
        reset() {
            end(undefined);
            rang.clear();
        },
        /**
         * A message from `app`'s own frame `page`. True: it was a ring's, and is dealt with. `asked`: the page is an
         * APPROVAL PAGE (on top of another app for one decision): it rings for nothing and is told no.
         */
        from(page: Page, app: string, data: unknown, asked = false): boolean {
            const m = data as { dock?: unknown; type?: unknown; op?: unknown; id?: unknown; ring?: unknown; from?: unknown; kind?: unknown } | null;
            if (!m || m.dock !== 1 || m.type !== "ring") return false;
            if (m.op === "stop") {
                if (!asked && current && current.page === page && current.ring === m.ring) end("stopped");
                return true;
            }
            if (typeof m.id !== "number") return true;
            const may = !asked && isAccount(app) && deps.allowed(app);
            if (m.op === "allowed") return answer(page, m.id, may), true;
            if (m.op !== "start") return true;
            if (!may) return answer(page, m.id, "not-allowed"), true;
            // (What is not well made is not a ring: nothing of it could be shown.)
            if (typeof m.ring !== "string" || !RING_ID.test(m.ring) || !isAccount(m.from) || (m.kind !== "voice" && m.kind !== "video")) return answer(page, m.id, "not-allowed"), true;
            if (deps.shown?.(page)) return answer(page, m.id, "not-allowed"), true;
            if (current) return answer(page, m.id, "busy"), true;
            const at = now();
            const from = m.from;
            const before = (rang.get(app) ?? []).filter((one) => at - one.at < RING_WINDOW_MS);
            rang.set(app, before);
            if (before.length >= RING_MAX || before.filter((one) => one.from === from).length >= RING_MAX_FROM) return answer(page, m.id, "too-often"), true;
            before.push({ at, from });
            current = { page, asked: m.id, ring: m.ring, app, from: m.from, kind: m.kind, stop: later(() => end("timeout"), RING_MS) };
            deps.changed();
            return true;
        },
    };
};

/** The tab's title while the dock rings: the app first, as in the bar. It is the app's word that somebody is calling, never the dock's. */
export const ringTitle = (ringing: Pick<Ringing, "app" | "from">): string => `@${ringing.app}: @${ringing.from} is calling`;

/** What the bar says after the app and its name: who the app says is calling, and what Accept does for a call with video. */
export const ringSaid = (kind: RingKind): string => (kind === "video" ? " is calling, with video. Accept answers without your camera; you can turn it on in the app." : " is calling.");

/** What the bar says after "Stop @app ringing", after the app's account: what was done, what was not, and where both are. */
export const RING_OFF_SAID =
    " may no longer ring you, and the call was not answered. It may still reach you while it is closed. Both are in Settings, under “May ring you” and “May reach you when closed”.";

/**
 * NO PRESS FOR A MOMENT AFTER SOMETHING AN APP TIMED CAME UP. An app chooses when its ring's bar appears, and when
 * the dock's Settings open at its asking: a press the person was already making for what was in front must not land
 * on Accept, or on the switch that gives the app a grant. `start()` when it comes up; `holds()` until `ms` passed.
 */
export const pressHold = (ms: number, now: () => number = () => Date.now()) => {
    let until = 0;
    return {
        start: () => void (until = now() + ms),
        holds: () => now() < until,
        end: () => void (until = 0),
    };
};
