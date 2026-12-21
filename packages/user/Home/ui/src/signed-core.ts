// HOME · THE RECORD OF WHAT THIS BROWSER SENT, WHAT HOME KEEPS OF IT WHILE IT IS ON THE SCREEN (no element is touched
// here).
//
// The supervisor writes down every transaction this browser sent as the person. An app reads that record only by the
// person's leave, and WHICH APPS HAVE LEAVE IS THE SUPERVISOR'S RECORD, not Home's (Supervisor SIGNED-LOG.md). Home has
// three things to do with it, all through the hooks (hooks.ts `SignedHooks`) and through nothing else:
//
//   THE QUESTION (`signedQuestions`; drawn by signed.tsx). A page of an app reads the record and the app has no line:
//   Home asks the person, IN ITS OWN FIXED WORDS (an app has no say in them: nothing an app wrote is shown), and
//   writes the app's line by what they pressed. "Allow" gives leave. "Not now", AND CLOSING THE QUESTION WITH NOTHING
//   PRESSED, both write a line that says no (the supervisor's rule: the app then has a line, and Settings lists it).
//   ONE QUESTION AT A TIME, the first app that was asked about first. A question that is over (its line was written
//   elsewhere, nobody answered in the supervisor's time, its page is gone) goes, wherever it stands. A PRESS ON
//   "ALLOW" OR "NOT NOW" IS NOT TAKEN FOR A MOMENT after the question comes into view (`SIGNED_HOLD_MS`), counted
//   while the sheet is in view and from when it came into view (`seen`); closing it is taken at once. A line the
//   supervisor did not write is said in the sheet, in Home's own words, until the person closes it; refused as too
//   soon, the question stays to be pressed again.
//
//   THE SWITCHES (`signedSwitches`; drawn by signed-settings.ts). The apps that have a line, each with its switch "Can
//   see your activity", as the supervisor lists them now and again whenever that changes. A press asks the supervisor
//   to write the other line, with how long that app's row had been in view; WHAT IS SHOWN IS ALWAYS ITS LIST, never
//   what was pressed. A list that could not be read, and a line that was not written, are said in Home's own words.
//
//   THE NOTICE (`signedNotices`; drawn by signed.tsx). The supervisor says that a transaction was applied as the
//   account which this browser did not send. Home says so at once, in one line however many there were since the line
//   came up, an id counted once. IT NEVER SAYS "NOT BY YOU" (the person's phone may have sent it) AND NEVER "FINAL".
//   A press on the line opens the app that may read the record: of the apps the supervisor's list says have leave,
//   the one whose line is newest. No app is named here. With no such app the line is words and its × only.
//   WHAT WAS APPLIED WHILE HOME WAS CLOSED joins that same line: the supervisor is asked once, when the notice starts
//   for an account, what the person was not told of (`signedMissed`). AND THE SUPERVISOR IS TOLD WHAT THE PERSON HAS
//   SEEN (`signedTold`), so that it lists it no more: every transaction the line counted when it had been in view
//   for `SIGNED_HOLD_MS` (the page's word, `seen`), and all of them at once when the line is pressed or closed. Each
//   id is said once, `TOLD_MAX` a call, a call after the answer to the one before. Told so, the line stays.
//
// EVERY SENTENCE OF HOME'S IS HERE (`SIGNED_WORDS`). THE SUPERVISOR'S OWN WORDS FOR A REFUSAL ARE NEVER SHOWN: each
// has a sentence of Home's, the same one the background switches say where the meaning is the same.
//
// NOTHING HERE RUNS ON A CLOCK, BUT ONE WAIT: a moment is read when something comes into view and again at a press;
// and the notice waits `SIGNED_HOLD_MS` once, from when its line is in view, before it says the person has seen it.
import { ASK_HOLD_MS } from "./ask-hold";
import { BACKGROUND_SECTION, BACKGROUND_WORDS } from "./background-core";
import type { SignedAsked, SignedElsewhere, SignedHooks, SignedLine, SignedOver, SignedRow, SignedSaid, SignedWhy } from "./hooks";
import { SECTIONS } from "./settings-core";
import { MISSED_MAX, TOLD_MAX } from "./signed-wire";

/** Home's name for what the switch is about: over the switches of the apps that have no other switch beside it. */
export const SIGNED_NAME = "Your activity";
/**
 * WHY NOTHING CHANGED, in Home's own plain words: one sentence for each word the supervisor (or Home) refuses in. The
 * word itself is never shown. Where the background switches have a sentence of the same meaning, it is that one.
 */
const WHY: Record<SignedWhy, string> = {
    "not-the-dock": BACKGROUND_WORDS.why["not-the-dock"],
    "not-signed-in": BACKGROUND_WORDS.why["not-signed-in"],
    "not-this-app": "Your answer did not match the app that asked. Reload this page, then try again.",
    "not-a-line": BACKGROUND_WORDS.why["not-an-answer"],
    "too-soon": BACKGROUND_WORDS.why["too-soon"],
    "not-asked": "This app has not asked to see your activity.",
    unavailable: BACKGROUND_WORDS.why.unavailable,
    "not-a-page": BACKGROUND_WORDS.why["not-a-page"],
    "no-answer": BACKGROUND_WORDS.why["no-answer"],
    refused: BACKGROUND_WORDS.why.refused,
};
/** Home's own words: the question, its answers, the switch, the notice, and what is said where nothing changed. */
export const SIGNED_WORDS = {
    allow: "Allow",
    "not-now": "Not now",
    close: BACKGROUND_WORDS.close,
    /** The question's title. `account`: the app's account. */
    title: (account: string) => `Let @${account} see your activity?`,
    /** The question. `app`: the app as Home names it, its account first. */
    asks: (app: string) => `${app} would like to read the record of every transaction you sent from this browser: which app you used and what it sent.`,
    all: "It sees all of it or none.",
    /** `way`: where the switch is (`signedWay`). */
    change: (way: string) => `You can change this at any time in ${way}.`,
    /** The dock, as the way to the switch names it. */
    home: "Home",
    /** The switch of an app that has a line. */
    switch: "Can see your activity",
    /**
     * The notice: `count` transactions were applied as `account` that this browser did not send. NOT "not by you" (the
     * person's own phone may have sent them), and not "final". `more`: the supervisor listed the most it lists and
     * says there are others, so that no count is all of them.
     */
    elsewhere: (account: string, count: number, more = false) =>
        more
            ? `More than ${MISSED_MAX} transactions were applied as @${account} that were not sent from this browser.`
            : count === 1
              ? `A transaction was applied as @${account} that was not sent from this browser.`
              : `${count} transactions were applied as @${account} that were not sent from this browser.`,
    /** What a press on the notice does. `app`: the app as Home names it. */
    open: (app: string) => `Open ${app}`,
    /** The supervisor did not write the line: said first, then why. `app`: the app as Home names it. */
    notKept: BACKGROUND_WORDS.notKept,
    /** The list of the apps that have a line could not be read: said first, then why where Home knows. */
    notRead: BACKGROUND_WORDS.notRead,
    again: BACKGROUND_WORDS.again,
    /** Why the sheet's answer was not kept. */
    why: WHY,
    /** Why a switch was not turned: the same, but that no question appeared there. */
    whySwitch: { ...WHY, "too-soon": "That press came too soon after this switch appeared. Press again." } as Record<SignedWhy, string>,
} as const;
/** The way to the switch, as the question says it: Home, its settings, then the section the switch is in. */
export const signedWay = () => `${SIGNED_WORDS.home} / ${BACKGROUND_WORDS.settings} / ${SECTIONS.find((section) => section.id === BACKGROUND_SECTION)?.name ?? ""}`;
/**
 * How long the question is in view before "Allow" or "Not now" is taken: Home's one hold (ask-hold.ts `ASK_HOLD_MS`).
 * THE SUPERVISOR REFUSES LEAVE GIVEN SOONER THAN 1200 ms (`too-soon`): this is never less, so that no press Home
 * takes is refused for that (held by a test). And how long the notice's line is in view before the person is said to
 * have seen it.
 */
export const SIGNED_HOLD_MS = ASK_HOLD_MS;
const isWhy = (word: string): word is SignedWhy => Object.prototype.hasOwnProperty.call(WHY, word);
const noAnswer = (): SignedSaid => ({ ok: false, why: "no-answer" });

/** What the person did with the question: the two presses, or closed it with nothing pressed. */
export type SignedPress = "allow" | "not-now" | "closed";
/**
 * What the question's view shows: the question that is up (none: no sheet); whether its line is on its way; `refused`:
 * the supervisor did not write the line, and why (the sheet says so until it is closed); and `moment`, the number of
 * the hold its two presses are under (another number: the hold started anew, and is drawn anew).
 */
export type SignedAsking = { up: SignedAsked | undefined; sending: boolean; moment: number; refused?: SignedWhy };

const same = (a: Pick<SignedAsked, "session" | "ask">, b: Pick<SignedAsked, "session" | "ask">) => a.session === b.session && a.ask === b.ask;
/**
 * One app's question in the line: what the sheet shows of it (`shown`: the first that came), every question about that
 * app that is up at the supervisor, and why its line was not written, where it was not.
 */
type Entry = { shown: SignedAsked; asks: SignedAsked[]; refused?: SignedWhy };

/**
 * The questions, for one person signed in. `now`: a clock in ms (read, never waited on). `start` opens the hooks'
 * events; the function it returns closes them.
 */
export const signedQuestions = (hooks: Pick<SignedHooks, "signedAsks" | "signedAnswer">, now: () => number) => {
    /** In the order their apps were first asked about: the first is up. */
    let line: Entry[] = [];
    /** Whether the sheet is in view (the page's word, `seen`), and when the question that is up came into view. */
    let inView = true;
    let since = 0;
    let moment = 0;
    let sending = false;
    let view: SignedAsking = { up: undefined, sending: false, moment: 0 };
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
        // (A refusal comes only with a line that was on its way and is no longer: it never changes alone.)
        if (first?.shown === view.up && sending === view.sending && moment === view.moment) return;
        view = { up: first?.shown, sending, moment, ...(first?.refused ? { refused: first.refused } : {}) };
        for (const draw of [...subs]) draw();
    };
    const heard = (event: SignedAsked | SignedOver) => {
        if (event.kind === "dock-signed-over") {
            // (An app's question goes when none about it is left. One whose line was not written has none left to be over: it stays until it is closed.)
            for (const entry of line) entry.asks = entry.asks.filter((ask) => !same(ask, event));
            line = line.filter((entry) => entry.asks.length > 0 || entry.refused !== undefined);
            return drawn();
        }
        // THE LINE IS THE APP'S: a second question about an app whose question is up or waits is that same question.
        // (Not one whose line is on its way or was refused: that one is done with.)
        const had = line.find((entry) => entry.shown.app === event.app && entry.refused === undefined && !(sending && entry === line[0]));
        if (had) return void had.asks.push(event);
        line = [...line, { shown: event, asks: [event] }];
        drawn();
    };
    return {
        start: () => hooks.signedAsks(heard),
        subscribe: (draw: () => void) => {
            subs.add(draw);
            return () => void subs.delete(draw);
        },
        snapshot: () => view,
        /**
         * THE PAGE'S WORD ON WHETHER THE SHEET IS IN VIEW (the document is the one the person is looking at, it is this
         * sheet's turn, and nothing else of Home's stands over the stage). Out of view, "Allow" and "Not now" are not
         * taken. Back in view, the hold of the question that is up starts anew.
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
         * counted from the move. THE ONE FIGURE, `SIGNED_HOLD_MS`. (Out of view nothing is taken whatever is said here,
         * and the hold starts when the sheet is back in view.) Closing the sheet with nothing decided is taken as ever.
         */
        moved() {
            if (!line[0]) return;
            hold();
            drawn();
        },
        /**
         * THE PERSON'S PRESS on the question that is up. False: not taken (none is up, a line is on its way, or
         * "Allow" or "Not now" came before the question had been in view for `SIGNED_HOLD_MS`, or its line was
         * refused before).
         *   closed with nothing pressed: the sheet goes at once, and the supervisor is told to write a line that says
         *   no (its rule for a question closed so). Closing the sheet that says a line was refused sends nothing.
         *   "Allow", "Not now": the supervisor is told to write the line, with how long the question had been in
         *   view, and the sheet goes when it has. Refused as too soon: the question stays, to be pressed again.
         *   Refused for anything else: the sheet says why, in Home's words, until it is closed.
         * THE LINE IS WRITTEN ONCE, for the first question about that app that is up: the supervisor ends the others.
         */
        answer(press: SignedPress): boolean {
            const entry = line[0];
            if (!entry || sending) return false;
            const shown = inView ? Math.round(now() - since) : 0;
            const ask = entry.asks[0];
            if (press === "closed") {
                line = line.filter((one) => one !== entry);
                drawn();
                if (ask) void hooks.signedAnswer(ask, "deny", shown).catch(() => undefined);
                return true;
            }
            // (Out of view the time in view is none: neither is taken. Nor where its line was refused: no question about it is left to answer.)
            if (!ask || shown < SIGNED_HOLD_MS) return false;
            sending = true;
            drawn();
            const said = (word: SignedSaid) => {
                // (Over meanwhile, as it is when the line was written: it is not in the line, and another may be up.)
                if (line[0] !== entry) return;
                sending = false;
                if (word.ok) line = line.filter((one) => one !== entry);
                else if (word.why !== "too-soon") {
                    entry.refused = word.why;
                    entry.asks = [];
                }
                drawn();
            };
            void hooks
                .signedAnswer(ask, press === "allow" ? "allow" : "deny", shown)
                .catch(noAnswer)
                .then(said);
            return true;
        },
    };
};
export type SignedQuestions = ReturnType<typeof signedQuestions>;

/** What the switches' view shows beside the rows: the list could not be read (why, where Home knows the word; and the way to read it again), and the line of `app` was not written (why). */
export type SignedSwitchesSaid = { failed?: { why: SignedWhy | undefined; retry(): void }; refused?: { app: string; why: SignedWhy } };

/**
 * The switches, for one person signed in: the supervisor's list as it is now (none: no app has a line, or it has not
 * said, or it could not be read). `changed` is called whenever what is to be shown is another. `now`: a clock in ms
 * (read, never waited on). `stop` lets go of the list.
 */
export const signedSwitches = (hooks: Pick<SignedHooks, "signedList" | "signedSet">, changed: () => void, now: () => number) => {
    let lines: SignedLine[] = [];
    let said: SignedSwitchesSaid = {};
    let stopped = false;
    /** Whether the rows are in view (the page's word, `seen`), and since when each app's row has been. */
    let inView = false;
    const since = new Map<string, number>();
    /** The rows that are in view now: one that came is in view from now, one that is gone is no longer. */
    const rowsNow = () => {
        if (!inView) return since.clear();
        for (const app of [...since.keys()]) if (!lines.some((line) => line.app === app)) since.delete(app);
        for (const line of lines) if (!since.has(line.app)) since.set(line.app, now());
    };
    const unwatch = hooks.signedList((list) => {
        lines = list.data ?? [];
        // (A list that came says the switches as they are: what was refused before it is said no longer.)
        said = list.error ? { failed: { why: isWhy(list.error.reason) ? list.error.reason : undefined, retry: list.error.retry } } : {};
        rowsNow();
        changed();
    });
    return {
        lines: (): readonly SignedLine[] => lines,
        said: (): SignedSwitchesSaid => said,
        /**
         * THE PAGE'S WORD ON WHETHER THE ROWS ARE IN VIEW (Settings shows the section they are in, in the document the
         * person is looking at). The time a row has been in view is counted from when it came into view, and is none
         * while it is not.
         */
        seen(visible: boolean) {
            inView = visible;
            rowsNow();
        },
        /**
         * The person pressed the switch of `app`: the supervisor is asked to write the other line, with how long that
         * row had been in view. What is shown changes when its list does. Refused: the switch is as the list has it,
         * and why is said under it until the list is another or a switch is pressed again.
         */
        press(app: string): Promise<SignedSaid> | undefined {
            const line = lines.find((one) => one.app === app);
            if (!line) return undefined;
            const from = since.get(app);
            return hooks
                .signedSet(app, !line.allowed, from === undefined ? 0 : Math.round(now() - from))
                .catch(noAnswer)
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
export type SignedSwitches = ReturnType<typeof signedSwitches>;

/**
 * THE SWITCHES ARE WATCHED WHILE SETTINGS SHOWS THEM, AND NO LONGER: `show(account)` opens the supervisor's live list
 * for whoever Settings is up for (once: said again for the same account, it is the same list), and `show(undefined)`
 * lets go of it. Another account's is another list.
 */
export const signedSwitchesWhileShown = (hooks: Pick<SignedHooks, "signedList" | "signedSet">, changed: () => void, now: () => number) => {
    let of: { account: string; switches: SignedSwitches } | undefined;
    return {
        show(account: string | undefined): SignedSwitches | undefined {
            if (of?.account === account) return of?.switches;
            of?.switches.stop();
            of = undefined;
            if (account === undefined) return undefined;
            // (The list's first answer may come inside the call that opens it: `changed` is for what comes after this call has answered.)
            let opening = true;
            const switches: SignedSwitches = signedSwitches(hooks, () => void (!opening && of?.switches === switches && changed()), now);
            opening = false;
            of = { account, switches };
            return switches;
        },
        now: (): SignedSwitches | undefined => of?.switches,
    };
};

/** The most ids of transactions that are remembered as told: one told again within that many is not counted twice. */
export const SEEN_IDS_MAX = 512;
/**
 * The notice: how many transactions were applied as `account` that this browser did not send, since the line came up
 * (`more`: and others, which the supervisor did not list); when the newest of them was heard of; and `open`, the app a
 * press opens (none: no app has leave to read the record).
 */
export type SignedNoticed = { account: string; count: number; at: number; more?: true; open?: string };

/** The app a press on the notice opens: of the apps that have leave, the one whose line is newest (the first of them in the list, where two are as new). */
export const readerOf = (lines: readonly SignedLine[]): string | undefined => lines.reduce<SignedLine | undefined>((best, line) => (line.allowed && (!best || line.at > best.at) ? line : best), undefined)?.app;

/** Runs `run` once, `ms` from now; the function returned calls it off. */
const afterMs = (run: () => void, ms: number) => {
    const timer = setTimeout(run, ms);
    return () => clearTimeout(timer);
};

/**
 * The notice, for `account` signed in. `start` opens the hooks' events AND ASKS THE SUPERVISOR, ONCE, WHAT THE PERSON
 * WAS NOT TOLD OF (what was applied while Home was closed joins the same line; refused or unanswered, nothing of it is
 * shown, and it is not asked again); the function it returns closes them. `raise`: told Home's sentence each time the
 * line is another count (the page raises the device's own notification with it, where the person has allowed those
 * before). The line stays until the person closes it or presses it.
 * THE SUPERVISOR'S LIST OF WHO MAY READ THE RECORD IS WATCHED ONLY WHILE THE LINE IS UP.
 * THE SUPERVISOR IS TOLD WHAT THE PERSON HAS SEEN (`signedTold`), each id once: what the line counted when it had been
 * in view for `SIGNED_HOLD_MS` (`seen`: the page's word), and all of it at once at a press on the line or on its ×.
 * Raised on the device, it is not seen. Stopped, nothing more is said.
 */
export const signedNotices = (hooks: Pick<SignedHooks, "signedElsewhere" | "signedList" | "signedMissed" | "signedTold">, account: string, raise?: (sentence: string) => void) => {
    let told: { count: number; at: number; more: boolean } | undefined;
    /** The ids told, the oldest first: an id is counted once. */
    const ids = new Set<string>();
    /** THE LINE'S TRANSACTIONS, each with its row's place in the record (`at`, `name`), and whether the supervisor was told the person has seen it. */
    const rows = new Map<string, SignedRow & { shown: boolean }>();
    let lines: readonly SignedLine[] = [];
    let unwatch: (() => void) | undefined;
    let view: SignedNoticed | undefined;
    const subs = new Set<() => void>();
    /** Whether the line is in view (the page's word, `seen`), and the way to call off the wait that is on. */
    let inView = false;
    let unheld: (() => void) | undefined;
    /** The ids the supervisor is still to be told the person has seen, the first seen first, and whether a call is on its way. */
    let owed: string[] = [];
    let saying = false;
    /** Which start this is (another: what the one before asked is nobody's), and whether it was stopped. */
    let starts = 0;
    let stopped = true;
    const drawn = () => {
        const open = told ? readerOf(lines) : undefined;
        const next: SignedNoticed | undefined = told ? { account, count: told.count, at: told.at, ...(told.more ? { more: true } : {}), ...(open ? { open } : {}) } : undefined;
        // (Another transaction is another count: the line is another when its count, its words or what its press opens is.)
        if (next?.count === view?.count && next?.more === view?.more && next?.open === view?.open) return;
        view = next;
        for (const draw of [...subs]) draw();
    };
    /** `TOLD_MAX` ids a call, A CALL AFTER THE ANSWER TO THE ONE BEFORE. EACH ID IS SAID ONCE: a call that was refused, or had no answer, is not made again (whoever carries it says so in the log), and the next goes on. */
    const say = () => {
        if (saying || !owed.length) return;
        saying = true;
        const after = () => {
            saying = false;
            say();
        };
        void hooks.signedTold(owed.splice(0, TOLD_MAX)).then(after, after);
    };
    /** Those of the line's transactions that the supervisor was not told the person has seen. */
    const unseen = () => [...rows.values()].filter((row) => !row.shown);
    /** THE PERSON HAS SEEN these of them: the supervisor is told, and they are of those no more. */
    const shown = (these: readonly { id: string; shown: boolean }[]) => {
        for (const row of these) {
            row.shown = true;
            owed.push(row.id);
        }
        say();
    };
    /**
     * THE LINE IS IN VIEW: what it counts now is said as seen once it has been for `SIGNED_HOLD_MS`. One wait at a
     * time: a transaction that joins the line meanwhile has its own, after this one. Out of view, the wait is off.
     */
    const hold = () => {
        if (unheld || !inView) return;
        const these = unseen();
        if (!these.length) return;
        unheld = afterMs(() => {
            unheld = undefined;
            shown(these);
            hold();
        }, SIGNED_HOLD_MS);
    };
    const letGo = () => {
        unheld?.();
        unheld = undefined;
    };
    const down = () => {
        told = undefined;
        letGo();
        rows.clear();
        unwatch?.();
        unwatch = undefined;
        lines = [];
        drawn();
    };
    /** A transaction joins the line, with its row's place: the line's moment is that of the newest. */
    const joins = (row: SignedRow) => {
        ids.add(row.id);
        if (ids.size > SEEN_IDS_MAX) ids.delete(ids.values().next().value as string);
        rows.set(row.id, { id: row.id, block: row.block, at: row.at, name: row.name, shown: false });
        told = { count: (told?.count ?? 0) + 1, at: Math.max(told?.at ?? 0, row.at), more: told?.more ?? false };
    };
    /** The line counts more than it did: who may read the record is watched (for the press), the view and the device are told, and the wait of what was not seen yet starts where the line is in view. */
    const counted = () => {
        if (!told) return;
        // (Who may read the record, for the press: watched from the line's first transaction until the line goes.)
        if (!unwatch)
            unwatch = hooks.signedList((list) => {
                lines = list.data ?? [];
                drawn();
            });
        drawn();
        raise?.(SIGNED_WORDS.elsewhere(account, told.count, told.more));
        hold();
    };
    const heard = (event: SignedElsewhere) => {
        // (Only for who Home is signed in as: the carry holds the same, and this does not lean on it.)
        if (event.account !== account || ids.has(event.id)) return;
        joins(event);
        counted();
    };
    return {
        start: () => {
            const mine = ++starts;
            stopped = false;
            const stop = hooks.signedElsewhere(heard);
            // WHAT THE PERSON WAS NOT TOLD OF: asked once, here. What comes back joins the one line, each id counted
            // once (one that was told meanwhile is the same one). Refused, or no answer: nothing is shown of it.
            const missed = hooks.signedMissed();
            void missed.then(
                (said) => {
                    if (mine !== starts || stopped || !said.ok) return;
                    const fresh = said.missed.filter((row) => !ids.has(row.id));
                    for (const row of fresh) joins(row);
                    // (The supervisor listed the most it lists and has others: said of the line that counts these.)
                    if (told && said.more) told.more = true;
                    if (fresh.length || (told && said.more)) counted();
                },
                () => undefined,
            );
            return () => {
                stopped = true;
                stop();
                // (What was still to be said is another account's by now, or nobody's: it is not said.)
                owed = [];
                down();
            };
        },
        subscribe: (draw: () => void) => {
            subs.add(draw);
            return () => void subs.delete(draw);
        },
        snapshot: () => view,
        /** The line's transactions, each with its row's place in the record, in the order they joined it. */
        rows: (): SignedRow[] => [...rows.values()].map(({ id, block, at, name }) => ({ id, block, at, name })),
        /**
         * THE PAGE'S WORD ON WHETHER THE LINE IS IN VIEW (the line is within the window, in the document the person is
         * looking at, and nothing of Home's stands over it). In view for `SIGNED_HOLD_MS`, the person has seen what it
         * counted; out of view before that, the wait starts anew when it is in view again.
         */
        seen(visible: boolean) {
            inView = visible;
            if (visible) hold();
            else letGo();
        },
        /** The person closed the line: they have seen it (the supervisor is told at once), and it goes; a transaction told after it starts a line anew. */
        close() {
            shown(unseen());
            down();
        },
        /** The person pressed the line: the app that may read the record, where there is one (they have seen the line: the supervisor is told at once, and the line goes); undefined: there is none, and nothing happens. */
        press(): string | undefined {
            const open = view?.open;
            if (!open) return undefined;
            shown(unseen());
            down();
            return open;
        },
    };
};
export type SignedNotices = ReturnType<typeof signedNotices>;

/**
 * THE DEVICE'S OWN NOTIFICATION, raised with Home's sentence ONLY WHERE THE PERSON HAS ALREADY ALLOWED HOME'S
 * NOTIFICATIONS in this browser. THE PERMISSION IS NEVER ASKED FOR HERE. `device`: the browser's `Notification`,
 * where it has one. One notification for an account: the next takes its place (`tag`). True: one was raised.
 */
export const raiseOnDevice = (device: { permission: string; new (title: string, options: { body: string; tag: string }): unknown } | undefined, account: string, sentence: string): boolean => {
    if (!device || device.permission !== "granted") return false;
    try {
        new device(SIGNED_WORDS.home, { body: sentence, tag: `signed-elsewhere ${account}` });
        return true;
    } catch {
        // (A browser that raises them only through its service worker: nothing is raised, and Home's own line says it.)
        return false;
    }
};
