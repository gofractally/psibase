// HOME · ACTING IN THE BACKGROUND, WHAT HOME KEEPS OF IT WHILE IT IS ON THE SCREEN (no element is touched here).
//
// The owner's rule: a person can let an app act for them while they are not pressing anything; it is off for every
// app until they say so, and an app can ask. WHICH APPS MAY IS THE SUPERVISOR'S RECORD, not Home's (Supervisor
// BACKGROUND-SEND.md). Home has two things to do with it, both through the hooks (hooks.ts `BackgroundHooks`) and
// through nothing else:
//
//   THE QUESTION (`backgroundQuestions`; drawn by background.tsx). An app asks, with its reason in its own words;
//   Home shows who asks and the reason, and tells the supervisor what the person pressed: "Allow", "Not now", or
//   that they closed it with nothing pressed. ONE QUESTION AT A TIME: the first app that asked is up, the others wait
//   in the order they came. A question that is over before it is answered (the supervisor says so) goes, wherever
//   it stands. A PRESS ON "ALLOW" OR "NOT NOW" IS NOT TAKEN FOR A MOMENT after a question comes up
//   (`BACKGROUND_HOLD_MS`: the app chose when it came up, and a press the person was already making for the app's
//   page must not land on it); closing it is taken at once, for it keeps nothing.
//
//   THE SWITCHES (`backgroundSwitches`; drawn by background-settings.ts). The apps that asked, each with its switch,
//   as the supervisor lists them now and again whenever that changes. A press asks the supervisor to turn the
//   switch; what is shown is always its list.
//
// NOTHING HERE RUNS ON A CLOCK: the moment a question came up is read when it comes and again at a press. No app is
// named.
import type { BackgroundAnswer, BackgroundAsked, BackgroundHooks, BackgroundOver, BackgroundRow, BackgroundSaid } from "./hooks";

/** Home's name for it, in the question's title bar and over the switches: the one a phone's settings use. */
export const BACKGROUND_NAME = "Background activity";
/** The two answers, as their buttons say them. */
export const BACKGROUND_WORDS = { allow: "Allow", "not-now": "Not now", close: "Close" } as const;
/** How long a question is up before "Allow" or "Not now" is taken (the supervisor refuses an "Allow" that comes sooner). */
export const BACKGROUND_HOLD_MS = 1200;

/** What the question's view shows: the question that is up (none: no sheet), and whether an answer to it is on its way. */
export type Asking = { up: BackgroundAsked | undefined; sending: boolean };

const same = (a: Pick<BackgroundAsked, "session" | "ask">, b: Pick<BackgroundAsked, "session" | "ask">) => a.session === b.session && a.ask === b.ask;

/**
 * The questions, for one person signed in. `now`: a clock in ms (read, never waited on). `start` opens the hooks'
 * events; the function it returns closes them.
 */
export const backgroundQuestions = (hooks: Pick<BackgroundHooks, "backgroundAsks" | "backgroundAnswer">, now: () => number) => {
    /** In the order they came: the first is up. */
    let line: BackgroundAsked[] = [];
    /** When the one that is up came up. */
    let since = 0;
    let sending = false;
    let view: Asking = { up: undefined, sending: false };
    const subs = new Set<() => void>();
    /** The line changed: where another question is up now, its moment starts. */
    const drawn = () => {
        if (line[0] !== view.up) {
            since = now();
            sending = false;
        }
        if (line[0] === view.up && sending === view.sending) return;
        view = { up: line[0], sending };
        for (const draw of [...subs]) draw();
    };
    const gone = (of: Pick<BackgroundAsked, "session" | "ask">) => {
        line = line.filter((one) => !same(one, of));
        drawn();
    };
    const heard = (event: BackgroundAsked | BackgroundOver) => {
        if (event.kind === "dock-background-over") return gone(event);
        line = [...line, event];
        drawn();
    };
    return {
        start: () => hooks.backgroundAsks(heard),
        subscribe: (draw: () => void) => {
            subs.add(draw);
            return () => void subs.delete(draw);
        },
        snapshot: () => view,
        /**
         * THE PERSON'S PRESS on the question that is up. False: not taken (none is up, an answer is on its way, or
         * "Allow" or "Not now" came before the question had been up for `BACKGROUND_HOLD_MS`).
         *   closed with nothing pressed: the sheet goes at once, and the supervisor is told nothing was decided;
         *   "Allow", "Not now": the supervisor is told, and the sheet goes when it has taken the answer. Refused as
         *   too soon: the question stays, to be pressed again. Refused for anything else: nothing can be answered
         *   here any more, and the question goes (nothing was kept).
         */
        answer(answer: BackgroundAnswer): boolean {
            const up = line[0];
            if (!up || sending) return false;
            const shown = Math.round(now() - since);
            if (answer === "undecided") {
                gone(up);
                void hooks.backgroundAnswer(up, answer, shown);
                return true;
            }
            if (shown < BACKGROUND_HOLD_MS) return false;
            sending = true;
            drawn();
            const said = (word: BackgroundSaid) => {
                // (Over meanwhile: it is not in the line, and another may be up.)
                if (line[0] !== up) return;
                if (!word.ok && word.why === "too-soon") {
                    sending = false;
                    return drawn();
                }
                gone(up);
            };
            hooks.backgroundAnswer(up, answer, shown).then(said, () => said({ ok: false, why: "unavailable" }));
            return true;
        },
    };
};
export type BackgroundQuestions = ReturnType<typeof backgroundQuestions>;

/**
 * The switches, for one person signed in: the supervisor's list as it is now (none: nobody asked, or it has not said,
 * or it could not be read). `changed` is called whenever the list is another. `stop` lets go of the list.
 */
export const backgroundSwitches = (hooks: Pick<BackgroundHooks, "backgroundList" | "backgroundSet">, changed: () => void) => {
    let rows: BackgroundRow[] = [];
    const stop = hooks.backgroundList((now) => {
        rows = now.data ?? [];
        changed();
    });
    return {
        rows: (): readonly BackgroundRow[] => rows,
        /** The person pressed the switch of `app`: the supervisor is asked to turn it. What is shown changes when its list does. */
        press(app: string): Promise<BackgroundSaid> | undefined {
            const row = rows.find((one) => one.app === app);
            return row ? hooks.backgroundSet(app, !row.on) : undefined;
        },
        stop,
    };
};
export type BackgroundSwitches = ReturnType<typeof backgroundSwitches>;
