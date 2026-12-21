// HOME · ACTING IN THE BACKGROUND, WHAT HOME KEEPS OF IT WHILE IT IS ON THE SCREEN (no element is touched here).
//
// The owner's rule: a person can let an app act for them while they are not pressing anything; it is off for every
// app until they say so, and an app can ask. WHICH APPS MAY IS THE SUPERVISOR'S RECORD, not Home's (Supervisor
// BACKGROUND-SEND.md). Home has three things to do with it, all through the hooks (hooks.ts `BackgroundHooks`) and
// through nothing else:
//
//   THE QUESTION (`backgroundQuestions`; drawn by background.tsx). An app asks, with its reason in its own words;
//   Home shows who asks and the reason, and tells the supervisor what the person pressed: "Allow", "Not now", or
//   that they closed it with nothing pressed. ONE QUESTION AT A TIME: the first app that asked is up, the others wait
//   in the order they came; an app that asks again while its question is up or waits has that same question. A
//   question that is over before it is answered (the supervisor says so) goes, wherever it stands. A PRESS ON
//   "ALLOW" OR "NOT NOW" IS NOT TAKEN FOR A MOMENT after a question comes into view (`BACKGROUND_HOLD_MS`: the app
//   chose when it came up, and a press the person was already making for the app's page must not land on it);
//   closing it is taken at once, for it keeps nothing. THE MOMENT IS COUNTED WHILE THE SHEET IS IN VIEW, and from
//   when it came into view (`seen`): a sheet the person could not see was not up for them, and the time the
//   supervisor is told is that time. An answer the supervisor refuses is said in the sheet, in Home's own words,
//   until the person closes it.
//
//   THE SWITCHES (`backgroundSwitches`; drawn by background-settings.ts). The apps that asked, each with its switch,
//   as the supervisor lists them now and again whenever that changes. A press asks the supervisor to turn the
//   switch; what is shown is always its list. A list that could not be read, and a switch that was not turned, are
//   said in Home's own words.
//
//   THE NOTICE (`backgroundNotices`; drawn by background.tsx). Each transaction an app submits in the background
//   is told to the person: one line for an app, however many it submitted since the line came up, until the person
//   closes it.
//
// WHAT IS APPROVED IS SAID IN HOME'S OWN FIXED WORDS (the owner's rule: Home has no way to check what an app's text
// would be approving). EVERY SENTENCE OF HOME'S IS HERE, `BACKGROUND_NAME` and `BACKGROUND_WORDS`: a word is changed
// in this one place. What an app wrote (its purposes when it asks, its words for what it did) is only ever shown set
// apart as the app's own, never among these. THE SUPERVISOR'S OWN WORDS FOR A REFUSAL ARE NEVER SHOWN: each has a
// sentence of Home's (`BACKGROUND_WORDS.why`).
//
// NOTHING HERE RUNS ON A CLOCK: the moment a question came into view is read when it comes and again at a press. No
// app is named.
import { ASK_HOLD_MS } from "./ask-hold";
import type { BackgroundActed, BackgroundAnswer, BackgroundAsked, BackgroundHooks, BackgroundOver, BackgroundRow, BackgroundSaid, BackgroundWhy } from "./hooks";
import { SECTIONS } from "./settings-core";

/** Home's name for the setting: under the app's name in the question's title bar, and over the switches. */
export const BACKGROUND_NAME = "Background transactions";
/**
 * WHY NOTHING CHANGED, in Home's own plain words: one sentence for each word the supervisor (or Home) refuses in.
 * The word itself is never shown.
 */
const WHY: Record<BackgroundWhy, string> = {
    "not-the-dock": "This works only where Home is open in a tab or window of its own.",
    "not-signed-in": "You are not signed in on this device. Sign in, then try again.",
    "not-an-answer": "Your answer could not be passed on. Reload this page, then try again.",
    "too-soon": "That press came too soon after the question appeared. Press again.",
    "not-a-page": "The page that asked is no longer open.",
    "not-an-app": "That is not an app this can be set for.",
    "not-asked": "This app has not asked to submit transactions in the background.",
    unavailable: "This browser is not letting Home keep settings on this device. A private window, or blocked site data, can cause this.",
    "no-answer": "No answer came. Try again.",
    refused: "No reason was given.",
};
/** Home's own words: the question, what allowing means, the line over the switches, the notice, the buttons, and what is said where nothing changed. */
export const BACKGROUND_WORDS = {
    allow: "Allow",
    "not-now": "Not now",
    close: "Close",
    /** The question, before the app's own words. `app`: the app as Home names it. */
    asks: (app: string) => `${app} would like to submit transactions in the background for the following purposes:`,
    /** What allowing means, after the app's own words: three sentences. `way`: where the switches are (`backgroundWay`). */
    fuel: "These may use your fuel.",
    told: "You will be notified each time it acts.",
    change: (way: string) => `You can change this at any time in ${way}.`,
    /** Home's settings, as the way to the switches names them. */
    settings: "Settings",
    /** Under the group's name, over the switches. */
    group: "These apps may submit transactions in the background. This may use your fuel.",
    /** The notice: what an app did, `count` times since its line came up. */
    acted: (app: string, count: number) => (count === 1 ? `${app} submitted a transaction in the background` : `${app} submitted ${count} transactions in the background`),
    /** The fuel they used. `share`: of the person's fuel when full (`fuelShare`). */
    used: (share: string) => `${share} of your fuel`,
    /** Not applied by the network: `count` of the `of` the line stands for. */
    refused: (count: number, of: number) => (of === 1 ? "was refused" : count === 1 ? "1 was refused" : `${count} were refused`),
    /** What the notices are called to a screen reader. */
    notices: "Notifications",
    /** The supervisor refused the person's answer, or their press on a switch: said first, then why (`why`). `app`: the app as Home names it. */
    notKept: (app: string) => `Nothing was changed for ${app}.`,
    /** The list of the apps that asked could not be read: said first, then why where Home knows. */
    notRead: "The apps that asked could not be listed.",
    /** The press that reads the list again. */
    again: "Try again",
    why: WHY,
} as const;
/** The way to the switches in Home, as its sentence says it: Home's settings, then the section the switches are in. */
export const BACKGROUND_SECTION = "apps";
export const backgroundWay = () => `${BACKGROUND_WORDS.settings} › ${SECTIONS.find((section) => section.id === BACKGROUND_SECTION)?.name ?? ""}`;
/**
 * How long a question is in view before "Allow" or "Not now" is taken: Home's one hold (ask-hold.ts `ASK_HOLD_MS`).
 * THE SUPERVISOR REFUSES AN "ALLOW" THAT COMES SOONER THAN 1200 ms (`too-soon`): this is never less, so that no press
 * Home takes is refused for that (held by a test).
 */
export const BACKGROUND_HOLD_MS = ASK_HOLD_MS;
const isWhy = (word: string): word is BackgroundWhy => Object.prototype.hasOwnProperty.call(WHY, word);

/**
 * What the question's view shows: the question that is up (none: no sheet); whether an answer to it is on its way;
 * `refused`: the supervisor refused the answer, and why (nothing more can be answered: the sheet says so until it is
 * closed); and `moment`, the number of the hold its two presses are under (another number: the hold started anew,
 * and is drawn anew).
 */
export type Asking = { up: BackgroundAsked | undefined; sending: boolean; moment: number; refused?: BackgroundWhy };

const same = (a: Pick<BackgroundAsked, "session" | "ask">, b: Pick<BackgroundAsked, "session" | "ask">) => a.session === b.session && a.ask === b.ask;
/**
 * One app's question in the line: what the sheet shows of it (`shown`: the first of its asks that came; nothing
 * that comes later changes what the person is looking at), every ask of that app that waits for this answer, and why
 * the answer was refused, where it was.
 */
type Entry = { shown: BackgroundAsked; asks: BackgroundAsked[]; refused?: BackgroundWhy };

/**
 * The questions, for one person signed in. `now`: a clock in ms (read, never waited on). `start` opens the hooks'
 * events; the function it returns closes them.
 */
export const backgroundQuestions = (hooks: Pick<BackgroundHooks, "backgroundAsks" | "backgroundAnswer">, now: () => number) => {
    /** In the order their apps first asked: the first is up. */
    let line: Entry[] = [];
    /** Whether the sheet is in view (the page's word, `seen`), and when the question that is up came into view. */
    let inView = true;
    let since = 0;
    let moment = 0;
    let sending = false;
    let view: Asking = { up: undefined, sending: false, moment: 0 };
    const subs = new Set<() => void>();
    /** The hold of the question that is up starts now. */
    const hold = () => {
        since = now();
        moment++;
    };
    /** The line changed: where another question is up now, its moment starts. */
    const drawn = () => {
        const first = line[0];
        if (first?.shown !== view.up) {
            sending = false;
            if (first) hold();
        }
        // (A refusal comes only with an answer that was on its way and is no longer: it never changes alone.)
        if (first?.shown === view.up && sending === view.sending && moment === view.moment) return;
        view = { up: first?.shown, sending, moment, ...(first?.refused ? { refused: first.refused } : {}) };
        for (const draw of [...subs]) draw();
    };
    const heard = (event: BackgroundAsked | BackgroundOver) => {
        if (event.kind === "dock-background-over") {
            // (An app's question goes when none of its asks is left. One whose answer was refused has none left to be over: it stays until it is closed.)
            for (const entry of line) entry.asks = entry.asks.filter((ask) => !same(ask, event));
            line = line.filter((entry) => entry.asks.length > 0 || entry.refused !== undefined);
            return drawn();
        }
        // AN APP THAT ASKS AGAIN WHILE ITS QUESTION IS UP OR WAITS HAS THAT SAME QUESTION: no second sheet, nothing the
        // person is looking at changes, and its ask is answered with the others. (Not one whose answer is on its way
        // or was refused: that one is done with, and what the app asks now is a question of its own, in its turn.)
        const had = line.find((entry) => entry.shown.app === event.app && entry.refused === undefined && !(sending && entry === line[0]));
        if (had) return void (had.asks.some((ask) => same(ask, event)) || had.asks.push(event));
        line = [...line, { shown: event, asks: [event] }];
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
         * THE PAGE'S WORD ON WHETHER THE SHEET IS IN VIEW (the document is the one the person is looking at, and
         * nothing else of Home's stands over the stage). Out of view, "Allow" and "Not now" are not taken. Back in
         * view, the hold of the question that is up starts anew: the time it was in view is counted from then.
         */
        seen(visible: boolean) {
            if (visible === inView) return;
            inView = visible;
            if (!visible || !line[0]) return;
            hold();
            drawn();
        },
        /**
         * THE PAGE'S WORD THAT THE ANSWERS MOVED (answer-hold.ts `answerMoves`; issue 2945): "Allow" and "Not now" stand
         * elsewhere than they stood (the sheet came to rest, its size changed, the window was turned). The hold of the
         * question that is up starts anew, as when it comes back into view: a press that was aimed at where an answer
         * stood a moment ago is not taken, the answers are drawn held anew, and the time the supervisor is told is
         * counted from the move. THE ONE FIGURE, `BACKGROUND_HOLD_MS`. (Out of view nothing is taken whatever is said here,
         * and the hold starts when the sheet is back in view.) Closing the sheet with nothing decided is taken as ever.
         */
        moved() {
            if (!line[0]) return;
            hold();
            drawn();
        },
        /**
         * THE PERSON'S PRESS on the question that is up. False: not taken (none is up, an answer is on its way, or
         * "Allow" or "Not now" came before the question had been in view for `BACKGROUND_HOLD_MS`, or its answer was
         * refused before).
         *   closed with nothing pressed: the sheet goes at once, and the supervisor is told nothing was decided;
         *   "Allow", "Not now": the supervisor is told, with how long the question had been in view, and the sheet
         *   goes when it has taken the answer. Refused as too soon: the question stays, to be pressed again. Refused
         *   for anything else: nothing can be answered here any more; the sheet says why, in Home's words, until it
         *   is closed (nothing was kept, and nothing more is sent for it).
         */
        answer(answer: BackgroundAnswer): boolean {
            const entry = line[0];
            if (!entry || sending) return false;
            const shown = inView ? Math.round(now() - since) : 0;
            if (answer === "undecided") {
                line = line.filter((one) => one !== entry);
                drawn();
                for (const ask of entry.asks) void hooks.backgroundAnswer(ask, answer, shown).catch(() => undefined);
                return true;
            }
            // (Out of view the time in view is none: neither is taken.)
            if (entry.refused !== undefined || shown < BACKGROUND_HOLD_MS) return false;
            sending = true;
            drawn();
            const asked = entry.asks;
            const said = (words: BackgroundSaid[]) => {
                // (Over meanwhile: it is not in the line, and another may be up.)
                if (line[0] !== entry) return;
                const why = words.flatMap((word) => (word.ok || word.why === "too-soon" ? [] : [word.why]))[0];
                // (Refused as too soon, and not over meanwhile: those are pressed again. An ask whose answer was taken is done with.)
                const again = asked.filter((ask, i) => !words[i].ok && entry.asks.includes(ask));
                sending = false;
                if (why !== undefined) {
                    entry.refused = why;
                    entry.asks = [];
                } else if (again.length) entry.asks = again;
                else line = line.filter((one) => one !== entry);
                drawn();
            };
            void Promise.all(asked.map((ask) => hooks.backgroundAnswer(ask, answer, shown).catch((): BackgroundSaid => ({ ok: false, why: "no-answer" })))).then(said);
            return true;
        },
    };
};
export type BackgroundQuestions = ReturnType<typeof backgroundQuestions>;

/** What the switches' view shows beside the rows: the list could not be read (why, where Home knows the word; and the way to read it again), and the switch of `app` was not turned (why). */
export type SwitchesSaid = { failed?: { why: BackgroundWhy | undefined; retry(): void }; refused?: { app: string; why: BackgroundWhy } };

/**
 * The switches, for one person signed in: the supervisor's list as it is now (none: nobody asked, or it has not said,
 * or it could not be read). `changed` is called whenever what is to be shown is another. `stop` lets go of the list.
 */
export const backgroundSwitches = (hooks: Pick<BackgroundHooks, "backgroundList" | "backgroundSet">, changed: () => void) => {
    let rows: BackgroundRow[] = [];
    let said: SwitchesSaid = {};
    let stopped = false;
    const unwatch = hooks.backgroundList((now) => {
        rows = now.data ?? [];
        // (A list that came says the switches as they are: what was refused before it is said no longer.)
        said = now.error ? { failed: { why: isWhy(now.error.reason) ? now.error.reason : undefined, retry: now.error.retry } } : {};
        changed();
    });
    return {
        rows: (): readonly BackgroundRow[] => rows,
        said: (): SwitchesSaid => said,
        /**
         * The person pressed the switch of `app`: the supervisor is asked to turn it. What is shown changes when its
         * list does. Refused: the switch is as the list has it, and why is said under it until the list is another
         * or a switch is pressed again.
         */
        press(app: string): Promise<BackgroundSaid> | undefined {
            const row = rows.find((one) => one.app === app);
            if (!row) return undefined;
            return hooks
                .backgroundSet(app, !row.on)
                .catch((): BackgroundSaid => ({ ok: false, why: "no-answer" }))
                .then((word) => {
                    if (stopped) return word;
                    const was = said.refused;
                    said = { ...(said.failed ? { failed: said.failed } : {}), ...(word.ok ? {} : { refused: { app, why: word.why } }) };
                    if (was !== said.refused) changed();
                    return word;
                });
        },
        /** "Try again", where the list could not be read: it is read again. */
        again() {
            said.failed?.retry();
        },
        stop() {
            stopped = true;
            unwatch();
        },
    };
};
export type BackgroundSwitches = ReturnType<typeof backgroundSwitches>;

/**
 * THE SWITCHES ARE WATCHED WHILE SETTINGS SHOWS THEM, AND NO LONGER: `show(account)` opens the supervisor's live list
 * for whoever Settings is up for (once: said again for the same account, it is the same list), and `show(undefined)`
 * lets go of it (the frame is closed, or nobody is signed in). Another account's is another list.
 */
export const switchesWhileShown = (hooks: Pick<BackgroundHooks, "backgroundList" | "backgroundSet">, changed: () => void) => {
    let of: { account: string; switches: BackgroundSwitches } | undefined;
    return {
        show(account: string | undefined): BackgroundSwitches | undefined {
            if (of?.account === account) return of?.switches;
            of?.switches.stop();
            of = undefined;
            if (account === undefined) return undefined;
            // (The list's first answer may come inside the call that opens it: `changed` is for what comes after this call has answered.)
            let opening = true;
            const switches: BackgroundSwitches = backgroundSwitches(hooks, () => void (!opening && of?.switches === switches && changed()));
            opening = false;
            of = { account, switches };
            return switches;
        },
        now: (): BackgroundSwitches | undefined => of?.switches,
    };
};

/** A whole number in digits (hooks.ts `Fuel`); anything else counts nothing. */
const whole = (digits: string) => (/^\d+$/.test(digits) ? BigInt(digits) : 0n);
/**
 * Fuel used, as a share of the person's fuel when full: "0.4%", "12%", and "under 0.1%" for less than shows. None:
 * nothing was used, or the network does not bill (no capacity).
 */
export const fuelShare = (used: string, capacity: string): string | undefined => {
    const [part, of] = [whole(used), whole(capacity)];
    if (part === 0n || of === 0n) return undefined;
    const tenths = (part * 1000n) / of;
    if (tenths === 0n) return "under 0.1%";
    return tenths % 10n === 0n || tenths >= 100n ? `${tenths / 10n}%` : `${tenths / 10n}.${tenths % 10n}%`;
};

/** Whether `digits` states an amount of fuel: a whole number in digits. "" (the network's answer did not say) and anything else do not. */
const stated = (digits: string) => /^\d+$/.test(digits);
/**
 * One line of the notice: an app, how many transactions it submitted in the background since the line came up, how
 * many of them the network refused, the fuel they used together (digits; "": AT LEAST ONE OF THEM DID NOT SAY WHAT IT
 * USED, so what they used together is not known, and nothing is said of fuel), and the last of them (its time, and
 * the app's words for it).
 */
export type Noticed = { app: string; count: number; refused: number; fuel: string; last: BackgroundActed };

/**
 * The notices, for one person signed in. `start` opens the hooks' events; the function it returns closes them. A
 * line stays until the person closes it: nothing here takes it down by itself.
 */
export const backgroundNotices = (hooks: Pick<BackgroundHooks, "backgroundActs">) => {
    /** In the order their apps first acted: an app's line stays where it is. */
    let lines: readonly Noticed[] = [];
    const subs = new Set<() => void>();
    const drawn = () => {
        for (const draw of [...subs]) draw();
    };
    const heard = (event: BackgroundActed) => {
        const had = lines.find((one) => one.app === event.app);
        // (NOTHING IS ESTIMATED: a transaction that did not say its fuel leaves the line with none to say.)
        const fuel = stated(event.fuel) && (!had || stated(had.fuel)) ? String(whole(had?.fuel ?? "0") + whole(event.fuel)) : "";
        const line: Noticed = { app: event.app, count: (had?.count ?? 0) + 1, refused: (had?.refused ?? 0) + (event.applied ? 0 : 1), fuel, last: event };
        lines = had ? lines.map((one) => (one === had ? line : one)) : [...lines, line];
        drawn();
    };
    return {
        start: () => hooks.backgroundActs(heard),
        subscribe: (draw: () => void) => {
            subs.add(draw);
            return () => void subs.delete(draw);
        },
        snapshot: () => lines,
        /** The person closed the line of `app`: it goes; what the app submits after it starts a line anew. */
        close(app: string) {
            if (!lines.some((one) => one.app === app)) return;
            lines = lines.filter((one) => one.app !== app);
            drawn();
        },
    };
};
export type BackgroundNotices = ReturnType<typeof backgroundNotices>;
/** Home's facts of a line, in the order they are said: when the last was, the fuel they used (where every one of them said it), and whether any was refused. `time`: how a moment is said. */
export const noticeFacts = (line: Noticed, capacity: string | undefined, time: (at: number) => string): string[] => {
    const share = capacity === undefined ? undefined : fuelShare(line.fuel, capacity);
    return [time(line.last.at), ...(share ? [BACKGROUND_WORDS.used(share)] : []), ...(line.refused ? [BACKGROUND_WORDS.refused(line.refused, line.count)] : [])];
};
