// HOW ANOTHER APP'S QUESTION ENDS, AND WHAT THE PAGE THAT ASKED IS TOLD OF IT.
//
// An app's page makes a call; another app's plugin needs the person's decision for it; the supervisor tells the dock
// (`dock-present`), and the dock puts that app's own page up in its one window over the app that asked (main.ts).
// The call is held meanwhile. A question that ends with the decision made is the owning plugin's to answer. ONE THAT
// ENDS WITH NOTHING DECIDED is the dock's to say, and it says HOW (the page library's `Undecided`), so that the page
// that asked can tell the person something calm in its own words and let them press again:
//
//   "closed"       the person closed the window (its ×, Escape, the dock's own Back in it), or the window went with
//                  the page under it, or THE PERSON LEFT THE PAGE THAT ASKED (the dock's own screen, another app):
//                  questions are one at a time, so a question nobody can see must not stay up and answer "busy" to
//                  whatever app the person went to (`seen`).
//   "busy"         another question was up: one at a time, and none is kept for later.
//   "blocked"      the person blocked this app's requests: the Block press itself ends the question that is up so,
//                  and so is every later request answered while the block stands.
//   "cannot-show"  it was never put up: the page that asked is not in front, or the app whose answer is needed has no
//                  page the dock may frame.
//
// A BLOCKED APP IS NOT SILENT: the first time since this page loaded that a blocked app IN FRONT asks, the dock's bar
// says so in one line of its own, with the press that lets the app ask again (arrive.ts `blockedWords`). ONCE FOR AN
// APP, never at every request. It goes at "Allow again", at a press elsewhere in the dock's own page, and when the
// app leaves the front. A PRESS INSIDE THE APP'S OWN PAGE IS NOT THE DOCK'S TO SEE: the app's next request stands
// for it, where it is not "again at once" (the dock's two seconds, measured from the app's last request: an app that
// asks twice at one press has not taken the line away in the moment it came).
//
// ONLY HOW goes on from here (to the supervisor, on the channel of the page that asked): which request and whose it
// was stay with the dock, and nothing a page or a plugin said is in the word.
//
// WHEN the dock offers to block an app is the rule of arrive.ts (`askRuling`, `ASK_AGAIN_MS`) and is not this file's
// to change: it only keeps the clock that rule reads, as the dock's page kept it before.
//
// A THING OF THIS PAGE'S LIFE: nothing here is kept, nothing is written but the account's own word on an app's
// requests (the person's press), and nothing runs on a clock. This file names no browser object: it is given what
// the dock knows and what to call, by the dock's page and by the mock alike.
import type { Undecided } from "@psibase/common-lib/messaging";

import { ASK_AGAIN_MS, askRuling, refusedForNotInstalled } from "./arrive";
import { asksAllowing, asksBlocking, mayAsk } from "./desk";

/** A request for the person's decision: `app`'s plugin, its own id for it, and the app and channel of the page whose call waits (carry.ts `Asked`). */
export type Question = { app: string; request: string; askerApp: string; channel: string };

/**
 * WHAT THE DOCK'S BAR SAYS OF AN APP'S REQUESTS, for the app in front:
 *   "offer"    it asked again at once: the dock offers to block it (arrive.ts `blockWords`).
 *   "refused"  a question was not put up because the app whose answer is needed is not one of the account's
 *              (arrive.ts `refusedWords`).
 *   "blocked"  the account blocked its requests and it asked: said once, with "Allow again" (arrive.ts
 *              `blockedWords`).
 */
export type AskBar = { kind: "offer"; askerApp: string } | { kind: "refused"; app: string; askerApp: string } | { kind: "blocked"; askerApp: string };

export type QuestionDeps<Q extends Question> = {
    /** The question whose window is up; undefined: none. */
    up(): Q | undefined;
    /** The app in front; undefined: the dock's own screen. */
    front(): string | undefined;
    /** Whether the app's page is loaded in the dock. */
    loaded(app: string): boolean;
    /** Whether the dock may frame a page of the app for this account (arrive.ts `mayFrame`). */
    mayShow(app: string): boolean;
    /** The account's word on each app's requests, as it is now (desk.ts `mayAsk`). */
    asks(): Record<string, boolean> | undefined;
    /** The account's word is written: the person pressed. */
    putAsks(asks: Record<string, boolean>): void;
    /** The dock's own clock, in milliseconds. */
    now(): number;
    /** The owning app's page is put up in the dock's window for `asked`: from here on `up()` is it. */
    show(asked: Q): void;
    /** The window comes down, with everything that was laid over the page under it: from here on `up()` is nothing. `how`: as it is said (undefined: decided, or nobody is told). */
    takeDown(how: Undecided | undefined): void;
    /** The supervisor is told, on the channel of the page that asked, that `asked` ended with nothing decided, and how. */
    undecided(asked: Q, how: Undecided): void;
    /** What the dock shows is drawn as it is now. */
    draw(): void;
};

export type QuestionEnds<Q extends Question> = {
    /** The supervisor says `asked` needs the person's decision: its page goes up, or it is answered at once with how it could not. */
    arrives(asked: Q): void;
    /** The person closed the window, or it went with the page under it: nothing was decided. */
    closed(): void;
    /** The window comes down and nobody is told how: the owning plugin said it is decided, or there is nobody to tell (the account changed). */
    over(): void;
    /** The person's press on Block: the account's word is written, and the question of that app that is up ends as blocked. */
    block(): void;
    /** The person's press on "Not now": the offer goes, and the question stays. */
    notNow(): void;
    /** The person's press on "Allow again": the app is asked for as any is, from its next request. */
    allow(app: string): void;
    /** The person's press on OK under the word that an app is not installed. */
    refusedOk(): void;
    /** A press in the dock's own page that is not in its bar: the line over a blocked app has been seen, and goes. */
    pressedElsewhere(): void;
    /** `front` comes to the front (undefined: the dock's own screen): what the bar said of another app is over. */
    goes(front: string | undefined): void;
    /**
     * WHAT IS IN FRONT, said whenever the dock draws (`front`; undefined: the dock's own screen). A QUESTION IS UP
     * ONLY WHILE THE APP WHOSE PAGE ASKED IS IN FRONT: when it is not, the question ends as closed. The window and
     * what it laid over the stage go with it, the held call is answered, and a new press asks again.
     */
    seen(front: string | undefined): void;
    /** The account's list of apps was read: nothing is said of an app that left it, or about one that is on it now. */
    listRead(): void;
    /** The account changed: what the bar said of the last one's apps is over. */
    forget(): void;
    /**
     * ESCAPE, where the dock's own page has the keys. The bar's offer first (`offerShown`: the bar is showing it):
     * it goes as at "Not now", and the question stays. With no offer: the window is closed, nothing decided.
     * False: neither was there, and the key is somebody else's.
     */
    escape(offerShown: boolean): boolean;
    /** What the bar says of the app in front's requests; undefined: nothing. */
    bar(): AskBar | undefined;
};

/** The dock's word for a request that was not put up (arrive.ts `askRuling`). */
export const notShownHow = (does: "blocked" | "busy" | "no"): Undecided => (does === "blocked" ? "blocked" : does === "busy" ? "busy" : "cannot-show");

export const questionEnds = <Q extends Question>(deps: QuestionDeps<Q>): QuestionEnds<Q> => {
    /** When each app's page last had a question put up, ended, or refused because one was up: this page's memory only. */
    const askedAt = new Map<string, number>();
    let offer: { askerApp: string } | undefined;
    let refused: { app: string; askerApp: string } | undefined;
    /** The line over a blocked app that asked, and when that app last asked; and the apps it was said of since this page loaded: once each. */
    let blocked: { askerApp: string; last: number } | undefined;
    const toldBlocked = new Set<string>();

    const ends = (how: Undecided | undefined) => {
        const was = deps.up();
        if (!was) return;
        // (When the app's last question ended, by the dock's own clock: `askRuling`.)
        askedAt.set(was.askerApp, deps.now());
        deps.takeDown(how);
        if (how) deps.undecided(was, how);
        deps.draw();
    };
    const bar = (): AskBar | undefined => {
        const front = deps.front();
        if (offer) return offer.askerApp === front ? { kind: "offer", askerApp: offer.askerApp } : undefined;
        if (refused && refused.askerApp === front) return { kind: "refused", ...refused };
        return blocked && blocked.askerApp === front ? { kind: "blocked", askerApp: blocked.askerApp } : undefined;
    };
    const notNow = () => {
        offer = undefined;
        deps.draw();
    };

    return {
        arrives(asked) {
            // THE SAME REQUEST, SAID AGAIN while its page is up, is that page's: nothing is refused and nothing new is
            // shown. An app that asks for many things at once (Forum: a profile for every account on the page) has
            // each of its calls held for the ONE decision, and the owning app's plugin says `present` for each.
            // Answering the second with `undecided` told the supervisor that NOTHING was decided for that request: it
            // forgot the page it had shown, every waiting call was refused, and the page then stayed up after the
            // person answered, with nobody waiting for it (seen with Forum and Profiles, 2026-12-10).
            const up = deps.up();
            if (up && up.app === asked.app && up.request === asked.request && up.channel === asked.channel) return;
            // ONE AT A TIME, ONLY FOR THE APP IN FRONT, ONLY A PAGE OF AN APP THE ACCOUNT HAS INSTALLED, AND AN APP THE
            // ACCOUNT BLOCKED IS SHOWN NOTHING (arrive.ts `askRuling`). The app in question is the one WHOSE PAGE ASKS
            // (`askerApp`, the dock's own frame), not the one whose page would answer. Its word is read from the
            // settings as they are NOW, at every request: "Allow again" holds from the next request, with nothing
            // loaded again.
            const at = deps.now();
            const now = { asking: !!up, active: deps.front(), loaded: deps.loaded, mayShow: deps.mayShow, mayAsk: (app: string) => mayAsk({ asks: deps.asks() }, app), last: askedAt.get(asked.askerApp), at };
            const ruling = askRuling(asked, now);
            if (ruling.does === "blocked") {
                // (An offer to block it that was still up is over: the account's word, written elsewhere meanwhile, says it is blocked.)
                if (offer?.askerApp === asked.askerApp) offer = undefined;
                if (blocked?.askerApp === asked.askerApp) {
                    // (Its next request after two seconds of quiet stands for the person's press in the app's own
                    // page, which the dock does not see: the line has been seen. A request at once is the same press.)
                    if (at - blocked.last < ASK_AGAIN_MS) blocked.last = at;
                    else {
                        blocked = undefined;
                        deps.draw();
                    }
                } else if (asked.askerApp === deps.front() && !toldBlocked.has(asked.askerApp)) {
                    // A BLOCKED APP IS NOT SILENT: said once since this page loaded, over the app while it is in front.
                    toldBlocked.add(asked.askerApp);
                    blocked = { askerApp: asked.askerApp, last: at };
                    deps.draw();
                }
                return deps.undecided(asked, notShownHow(ruling.does));
            }
            if (ruling.does !== "no") askedAt.set(asked.askerApp, at);
            // IT ASKED AGAIN AT ONCE: the dock's own small bar offers to block it. The request itself is treated as
            // any other is.
            if (ruling.offer) offer = { askerApp: asked.askerApp };
            if (ruling.does === "show") return deps.show(asked);
            // THE PERSON IS TOLD where the one reason is that the app is not installed: the asking app's call fails,
            // and without a word they would not know why.
            if (refusedForNotInstalled(asked, now)) refused = { app: asked.app, askerApp: asked.askerApp };
            if (refused || ruling.offer) deps.draw();
            deps.undecided(asked, notShownHow(ruling.does));
        },
        closed: () => ends("closed"),
        over: () => ends(undefined),
        block() {
            const app = offer?.askerApp;
            if (!app) return;
            offer = undefined;
            deps.putAsks(asksBlocking(deps.asks(), app));
            // (What that app has up now comes down, and its page is told why.)
            if (deps.up()?.askerApp === app) return ends("blocked");
            deps.draw();
        },
        notNow,
        allow(app) {
            deps.putAsks(asksAllowing(deps.asks(), app));
            if (blocked?.askerApp === app) blocked = undefined;
            deps.draw();
        },
        refusedOk() {
            refused = undefined;
            deps.draw();
        },
        pressedElsewhere() {
            if (!blocked) return;
            blocked = undefined;
            deps.draw();
        },
        goes(front) {
            if (refused && front !== refused.askerApp) refused = undefined;
            if (offer && front !== offer.askerApp) offer = undefined;
            if (blocked && front !== blocked.askerApp) blocked = undefined;
            // (The dock's own screen: what each app asked before it is no longer "again at once".)
            if (front === undefined) askedAt.clear();
        },
        seen(front) {
            const up = deps.up();
            if (!up || up.askerApp === front) return;
            ends("closed");
            // (The dock's own screen, as at `goes`: what the app asked before it is no longer "again at once".)
            if (front === undefined) askedAt.clear();
        },
        listRead() {
            // (The app a question was not put up for is installed now, or the app that asked is gone: nothing to say.)
            if (refused && (deps.mayShow(refused.app) || !deps.mayShow(refused.askerApp))) refused = undefined;
            if (offer && !deps.mayShow(offer.askerApp)) offer = undefined;
            if (blocked && !deps.mayShow(blocked.askerApp)) blocked = undefined;
        },
        forget() {
            refused = undefined;
            offer = undefined;
            // (Another account has its own word on each app, and its own turn to be told of it.)
            blocked = undefined;
            toldBlocked.clear();
        },
        escape(offerShown) {
            if (offerShown && bar()?.kind === "offer") return notNow(), true;
            if (!deps.up()) return false;
            ends("closed");
            return true;
        },
        bar,
    };
};
