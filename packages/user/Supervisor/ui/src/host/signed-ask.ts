// THE QUESTION "MAY THIS APP READ WHAT YOU SENT?", PUT TO THE PERSON BY THE DOCK.
//
// An app reads the person's log only by their leave (./signed-reader.ts), and the leave is a line the dock writes
// (./signed-dock.ts). This file decides WHEN the person is asked, and holds a question while it is up:
//
//   - A page OF AN APP THE DOCK CARRIES asks for the log and the app has NO LINE (it never asked): the frame tells
//     the dock, on that page's channel, `{ kind: "dock-signed-ask", session, ask, app }`, and the page's request
//     WAITS. The dock draws its own question (the words are the dock's: this file sends none) and answers by
//     writing the line: `signed-allow` or `signed-deny` on that channel. "Not now" and a question closed with
//     nothing pressed are a `signed-deny`: the app then has a line that says no, and the dock's settings list it.
//   - THE APP HAS A LINE THAT SAYS NO: nothing is asked. The app is answered `no-leave` at once, however often it
//     reads. It is asked again ONLY where the page's request says it follows the person's press (`ask: true`), and
//     then no sooner than `ASK_AGAIN_MS` after the line was written. That a press was made is the page's word, which
//     nothing here can check: so the bound is what holds an app that says it every time to one question a minute
//     while its page is open in the dock, each of which the person can answer "Not now".
//   - A page at its own address, and any page the dock does not carry, is never asked for: there is nobody to draw
//     the question. It is answered `no-leave`.
//
// A QUESTION ENDS when the line is written (by the dock on this channel, by the dock's settings, by another window
// of the dock: all are seen as a change of the store), when it has been up `ASK_UP_MS`, or when its page's channel
// closes. The dock is then told `{ kind: "dock-signed-over", session, ask }` (not where the channel closed: the
// dock closed it), and every request that waited is answered: read, where leave was given; `no-leave` otherwise.
// ONE QUESTION AT A TIME FOR AN APP: a second request of the same app joins the one that is up.
//
// `session` is this frame's own number (the time it started, ms): a question of a frame that was replaced is not
// this one's. `ask` counts this frame's questions from 1.
import type { Reader } from "./signed-rows";

/** After a line that says no was written, how long before a page's `ask: true` is put to the person again (ms). */
export const ASK_AGAIN_MS = 60_000;
/** How long a question stays up with no answer (ms). After it the page is answered `no-leave` and no line is written. */
export const ASK_UP_MS = 5 * 60_000;

export type DockSignedAsk = { kind: "dock-signed-ask"; session: number; ask: number; app: string };
export type DockSignedOver = { kind: "dock-signed-over"; session: number; ask: number };

/** How a question ended. */
export type AskEnd = "allowed" | "refused" | "over";
/** The page a question is put for: its channel's key in this frame, and how the dock is told on that channel. */
export type AskPage = { key: string; send(payload: DockSignedAsk | DockSignedOver): void };

/**
 * Whether a reading that found no leave is put to the person. `line`: the app's line (undefined: it never asked);
 * `pressed`: the page's request said it follows the person's press; `now`: ms.
 */
export const asksPerson = (line: Reader | undefined, pressed: boolean, now: number): boolean => {
    if (!line) return true;
    if (line.allowed) return false;
    return pressed && now - line.at >= ASK_AGAIN_MS;
};

export type AskDeps = {
    /** This frame's number, said in every message. */
    session: number;
    now(): number;
    /** Runs `run` after `ms`; returns how to call that off. */
    later(run: () => void, ms: number): () => void;
};

type Question = { ask: number; page: AskPage; account: string; app: string; putAt: number; waiting: ((end: AskEnd) => void)[]; off(): void };

/** The questions that are up in one frame. */
export const signedAsks = (deps: AskDeps) => {
    let last = 0;
    const up = new Map<string, Question>();
    const idOf = (account: string, app: string) => `${account} ${app}`;
    const end = (q: Question, how: AskEnd, tell: boolean) => {
        if (up.get(idOf(q.account, q.app)) !== q) return;
        up.delete(idOf(q.account, q.app));
        q.off();
        if (tell) {
            try {
                q.page.send({ kind: "dock-signed-over", session: deps.session, ask: q.ask });
            } catch {
                /* the dock's window is gone: nobody to tell */
            }
        }
        for (const answer of q.waiting) answer(how);
    };
    return {
        /**
         * Puts the question for `app` to the person on `page`'s channel, or joins the one that is up for that
         * account and app. Resolves when it ends. `waits` is called once the request is waiting on a question.
         */
        ask: (page: AskPage, account: string, app: string, waits?: () => void): Promise<AskEnd> =>
            new Promise<AskEnd>((resolve) => {
                const id = idOf(account, app);
                let q = up.get(id);
                if (!q) {
                    const made: Question = { ask: ++last, page, account, app, putAt: deps.now(), waiting: [], off: () => undefined };
                    try {
                        page.send({ kind: "dock-signed-ask", session: deps.session, ask: made.ask, app });
                    } catch {
                        return resolve("over");
                    }
                    made.off = deps.later(() => end(made, "over", true), ASK_UP_MS);
                    up.set(id, (q = made));
                }
                q.waiting.push(resolve);
                waits?.();
            }),
        /**
         * A line was written somewhere. Each question whose app now has a line WRITTEN SINCE THE QUESTION WAS PUT (or
         * one that gives leave) is over, as the line says. `lineOf` reads a line; one that cannot be read ends nothing.
         */
        changed: async (lineOf: (account: string, app: string) => Promise<Reader | undefined>): Promise<void> => {
            for (const q of [...up.values()]) {
                const line = await lineOf(q.account, q.app).catch(() => undefined);
                if (line && (line.allowed || line.at >= q.putAt)) end(q, line.allowed ? "allowed" : "refused", true);
            }
        },
        /** The channel `key` closed: a question put on it is over, and the dock, which closed it, is not told. */
        closed: (key: string): void => {
            for (const q of [...up.values()]) if (q.page.key === key) end(q, "over", false);
        },
        /** The frame is going: every question is over. */
        stop: (): void => {
            for (const q of [...up.values()]) end(q, "over", true);
        },
        /** The questions that are up: for a test. */
        up: (): { ask: number; key: string; account: string; app: string }[] => [...up.values()].map((q) => ({ ask: q.ask, key: q.page.key, account: q.account, app: q.app })),
    };
};
