// HOME · THE ANSWER TO HOME'S QUESTION ABOUT THE RECORD, KEPT ACROSS A LOAD OF HOME'S PAGE (no element is touched
// here).
//
// The person presses "Allow" (or "Not now", or closes the question). Home hands that answer to the supervisor's frame
// in the press's own task and keeps nothing of it; THE FRAME WRITES THE APP'S LINE ONLY AFTER SEVERAL STEPS OF ITS OWN
// THAT EACH WAIT (who is signed in, its store, the write: Supervisor host/signed-dock.ts `answer`). A LOAD OF HOME'S
// PAGE IN BETWEEN (the tab sent to another address, a reload) takes the frame with it before the line is written.
// The app then has no line, its page asks again the next time it is open, and the person would be asked what they
// have just answered.
//
// So THE ANSWER IS KEPT HERE THE MOMENT IT IS PRESSED, BEFORE ANYTHING IS SENT, in the tab's own session storage
// (a load of the page leaves it, and no other tab reads it), for the account and the app it was given for:
//   - THE FRAME'S WORD ON THAT ANSWER ENDS IT, whatever the word is: the line is written, or the sheet says that it
//     was not. So does no word in the door's time. What is kept never outlives what the person was told.
//   - WHERE THE FRAME ASKS ABOUT THAT APP AGAIN, for that account, within `SIGNED_KEPT_MS` of the press, THE KEPT
//     ANSWER IS GIVEN AT ONCE, with how long the question had been in view when it was pressed, AND NO SHEET IS DRAWN:
//     the person has answered. Where the frame does not take it, the question is put after all.
//   - An answer older than that, another account's, another app's, or one that cannot be read, is nothing; what does
//     not count is taken out of the tab when it is come upon.
//
// `SIGNED_KEPT_MS` IS SHORTER THAN THE MINUTE THE SUPERVISOR WAITS BEFORE IT ASKS AGAIN AFTER A NO (Supervisor
// SIGNED-LOG.md): a question that follows a line the frame did write is never answered from here.
//
// This stands between the hooks and the questions the sheet draws (signed.tsx `mountSigned`), under the dock's turns:
// a question answered from here was never the sheet's, and takes no turn.
// Nothing here runs on a clock: the time of day is read when an answer is kept and when a question comes.
import type { SignedAnswer, SignedAsked, SignedHooks, SignedSaid } from "./hooks";
import { whichOf } from "./sheet-turns";

/** How long after the press a kept answer is still given. */
export const SIGNED_KEPT_MS = 30_000;
/** Where an account's kept answers are, in the tab's session storage. */
export const signedKeptKey = (account: string) => `psibase-home-signed-kept:${account}`;
/** What this needs of a storage (the tab's `sessionStorage`). */
export type KeptStore = Pick<Storage, "getItem" | "setItem" | "removeItem">;
/** An answer as it is kept: the app it is about, what was pressed, how long the question had been in view, and the time of day it was pressed at. */
type Kept = { app: string; answer: SignedAnswer; shown_ms: number; at: number };
type Hooks = Pick<SignedHooks, "signedAsks" | "signedAnswer">;

const isKept = (one: unknown): one is Kept => {
    const kept = one as Partial<Kept> | null;
    return !!kept && typeof kept === "object" && typeof kept.app === "string" && (kept.answer === "allow" || kept.answer === "deny") && typeof kept.shown_ms === "number" && Number.isFinite(kept.shown_ms) && kept.shown_ms >= 0 && typeof kept.at === "number" && Number.isFinite(kept.at);
};

/**
 * The hooks of the question, with the answers of `account` kept in `store` between them and whoever asks. `clock`: the
 * time of day in ms (read, never waited on). No `store` (a tab that gives none): the hooks as they are.
 */
export const keptAnswers = (hooks: Hooks, at: { account: string; store: KeptStore | undefined; clock: () => number }): Hooks => {
    const { store, clock } = at;
    if (!store) return hooks;
    const key = signedKeptKey(at.account);
    /** (A tab whose storage cannot be written keeps nothing: the answer goes to the frame all the same.) */
    const write = (kept: Kept[]) => {
        try {
            if (kept.length) store.setItem(key, JSON.stringify(kept));
            else store.removeItem(key);
        } catch {
            // Nothing is kept.
        }
    };
    /** What is kept and still counts. What is too old, is kept at a time that has not come, or cannot be read, is taken out of the tab. */
    const read = (): Kept[] => {
        let text: string | null;
        try {
            text = store.getItem(key);
        } catch {
            return [];
        }
        if (text === null) return [];
        let list: unknown;
        try {
            list = JSON.parse(text);
        } catch {
            list = undefined;
        }
        const now = clock();
        const all = Array.isArray(list) && list.every(isKept) ? (list as Kept[]) : undefined;
        const kept = (all ?? []).filter((one) => one.at <= now && now - one.at <= SIGNED_KEPT_MS);
        if (kept.length !== all?.length) write(kept);
        return kept;
    };
    const drop = (kept: Kept) => {
        const all = read();
        const left = all.filter((one) => !(one.app === kept.app && one.at === kept.at && one.answer === kept.answer));
        if (left.length !== all.length) write(left);
    };
    /** The app each question that is up is about: an answer names its question, and is kept for that question's app. */
    const apps = new Map<string, string>();
    /** A kept answer goes to the frame for a question; the frame's word on it, or none, ends what is kept. */
    const send = (of: Pick<SignedAsked, "session" | "ask">, kept: Kept): Promise<SignedSaid> =>
        hooks.signedAnswer(of, kept.answer, kept.shown_ms).then(
            (said) => {
                drop(kept);
                return said;
            },
            (why: unknown) => {
                drop(kept);
                throw why;
            },
        );
    return {
        signedAnswer(of, answer, shown_ms) {
            const app = apps.get(whichOf(of));
            if (app === undefined) return hooks.signedAnswer(of, answer, shown_ms);
            const kept: Kept = { app, answer, shown_ms, at: clock() };
            // KEPT BEFORE ANYTHING IS SENT, in the press's own task: one answer an app.
            write([...read().filter((one) => one.app !== app), kept]);
            return send(of, kept);
        },
        signedAsks(onEvent) {
            /** The questions given a kept answer whose word has not come: put after all where the frame does not take it. */
            const given = new Set<SignedAsked>();
            return hooks.signedAsks((event) => {
                if (event.kind === "dock-signed-over") {
                    apps.delete(whichOf(event));
                    for (const one of [...given]) if (one.session === event.session && one.ask === event.ask) given.delete(one);
                    return onEvent(event);
                }
                apps.set(whichOf(event), event.app);
                const kept = read().find((one) => one.app === event.app);
                if (!kept) return onEvent(event);
                // THE PERSON HAS ANSWERED THIS: the frame is given their answer, and nobody is asked.
                given.add(event);
                void send(event, kept)
                    .then(
                        (said) => said.ok,
                        () => false,
                    )
                    .then((taken) => {
                        // (Ended by the frame meanwhile: there is no question left to put.)
                        if (!given.delete(event) || taken) return;
                        onEvent(event);
                    });
            });
        },
    };
};
