// HOME · HOW MUCH HISTORY THIS DEVICE KEEPS, THE QUESTION BEFORE A LIMIT IS LOWERED: what Home keeps of it while it is
// on the screen, and every word it says (no element is touched here; drawn by signed-keep.tsx).
//
// The supervisor keeps the record of what this browser sent under two settings of the person's: for how many days,
// and in how much space (Supervisor SIGNED-LOG.md). An app that may read the record may ask to change them. A change
// that lowers a limit takes something away, today or later, so THE SUPERVISOR CHANGES NOTHING UNTIL THE PERSON HAS SAID
// YES TO HOME: it hands Home the settings that hold, those asked for, and what they would take away today.
//
//   THE WORDS ARE HOME'S, EVERY ONE (`KEEP_WORDS`). Of what the app wrote, the question holds the two numbers it asked
//   for and nothing else. A setting that does not change is not said. The new value stands first, the present one
//   after it. 0 is "no limit", never "0 days". A size is written as a person writes one (`sizeOf`), a count with its
//   thousands apart.
//   ONE QUESTION AT A TIME, the first app that was asked about first. A question that comes again for an app whose
//   question is up or waits IS that question, with its new figures: the one before is over, and nothing is said to
//   the supervisor about it.
//   "KEEP LESS" AND "NOT NOW" ARE NOT TAKEN FOR A MOMENT after the question comes into view (`SIGNED_HOLD_MS`, the
//   same moment as Home's other question), counted while the sheet is in view and from when it came into view
//   (`seen`). Closing the sheet is taken at once, and is a no.
//   A YES THE SUPERVISOR TOOK LEAVES THE SHEET UP until the supervisor says what came of it. It works the figures out
//   again: where more would go than the sheet showed it asks once more, and THE SAME SHEET STAYS, with the new
//   figures in it; where not, it changes the settings and the question is over, and the sheet goes then.
//   A YES THE SUPERVISOR DID NOT TAKE is said in the sheet, in Home's own words, until the person closes it; refused
//   as too soon, the question stays to be pressed again. A no is never waited for: nothing changes by it.
//
// Nothing here runs on a clock: a moment is read when the question comes into view and again at a press.
import type { SignedKeep, SignedKeepAsked, SignedKeepHooks, SignedKeepOver, SignedRemoves, SignedSaid, SignedWhy } from "./hooks";
import { SIGNED_HOLD_MS, SIGNED_WORDS } from "./signed-core";

/** A count as a person writes one: its thousands apart. */
export const countOf = (count: number): string => count.toLocaleString("en-US");

const UNITS = ["KB", "MB", "GB", "TB"] as const;
/** A size as it is shown: one place after the point under a hundred, none from there on. */
const rounded = (value: number) => (value >= 99.95 ? Math.round(value) : Math.round(value * 10) / 10);
/**
 * A SIZE AS A PERSON WRITES ONE: "4.2 MB", "50 MB", "256 MB", "1 GB", "900 bytes". Counted in steps of 1,024, as the
 * supervisor counts the space (what it calls 256 MiB reads "256 MB" here, the figure the person chose), and named
 * with the letters people use. No "0" after the point, and never a figure of 1,024 or more of a unit that has a
 * larger one.
 */
export const sizeOf = (bytes: number): string => {
    if (bytes < 1024) return bytes === 1 ? "1 byte" : `${countOf(bytes)} bytes`;
    let value = bytes / 1024;
    let unit = 0;
    while (rounded(value) >= 1024 && unit < UNITS.length - 1) {
        value /= 1024;
        unit++;
    }
    return `${rounded(value).toLocaleString("en-US", { maximumFractionDigits: 1 })} ${UNITS[unit]}`;
};

const NO_LIMIT = "no limit";
/** How long a transaction is kept, as it is said: 0 is no limit. */
export const daysOf = (days: number): string => (days === 0 ? NO_LIMIT : days === 1 ? "1 day" : `${countOf(days)} days`);
/** How much space the record may use, as it is said: 0 is no limit. */
export const spaceOf = (bytes: number): string => (bytes === 0 ? NO_LIMIT : sizeOf(bytes));
const transactions = (count: number) => (count === 1 ? "1 transaction" : `${countOf(count)} transactions`);
/** "the date they were sent", of that many. */
const theirDate = (count: number) => `the date ${count === 1 ? "it was" : "they were"} sent`;

/**
 * WHY A YES WAS NOT TAKEN, in Home's own plain words: one sentence for each word the supervisor (or Home) refuses in.
 * The word itself is never shown. The sentences of Home's other question, but for the one that would speak of it,
 * and for the one that says "Try again": the sheet that says why has one press, "Close", and the way to try again
 * is the app's own (the person chooses there once more), so that is what is said.
 */
const WHY: Record<SignedWhy, string> = { ...SIGNED_WORDS.why, "not-asked": "This question is no longer open.", "no-answer": "No answer came. Close this, then choose again in the app." };

/** Home's own words: the question, its two answers, what changes, what goes today, and what is said where nothing changed. */
export const KEEP_WORDS = {
    asks: "Keep less history on this device?",
    yes: "Keep less",
    no: SIGNED_WORDS["not-now"],
    close: SIGNED_WORDS.close,
    /** The setting of days as asked for (said first), and as it is now (said after it, in brackets). */
    days: (asked: number) => (asked === 0 ? "No time limit" : `Keep for ${daysOf(asked)}`),
    /** The setting of space, the same way. */
    space: (asked: number) => (asked === 0 ? "No space limit" : `Use at most ${spaceOf(asked)}`),
    now: (was: string) => `now: ${was}`,
    /** Nothing would go today (the setting takes later what grows older, or larger, than it allows). */
    nothing: "Nothing would be removed today.",
    /** The question came again after the person's yes: more would go than they were shown. */
    again: "The figures changed. Nothing has been removed.",
    /** A yes that was not taken: said first, then why (`why`). */
    notKept: "Your history is kept as it was.",
    why: WHY,
} as const;

/** One setting that changes: which, the new value as it is said, and the present one. */
export type KeepChange = { id: "days" | "space"; to: string; now: string };
/** THE SETTINGS THAT CHANGE, the days first: one for each that is another number than it was. One that stays is not said. */
export const changesOf = (was: SignedKeep, asked: SignedKeep): KeepChange[] => [
    ...(asked.keepDays !== was.keepDays ? [{ id: "days" as const, to: KEEP_WORDS.days(asked.keepDays), now: KEEP_WORDS.now(daysOf(was.keepDays)) }] : []),
    ...(asked.quota !== was.quota ? [{ id: "space" as const, to: KEEP_WORDS.space(asked.quota), now: KEEP_WORDS.now(spaceOf(was.quota)) }] : []),
];
/** A change as one line: "Keep for 90 days (now: no limit)". */
export const lineOf = (change: KeepChange): string => `${change.to} (${change.now})`;

/**
 * WHAT WOULD GO TODAY, in one or two sentences: how many transactions would be kept in a shorter form (their large
 * parts go; what each did stays), how many only as the date they were sent (the supervisor keeps that date and half
 * of the id, and nothing of which app or what was sent), and the space that frees. A part that is 0 is not said; all
 * three 0: nothing would be removed today.
 */
export const todayOf = (removes: SignedRemoves): string => {
    const { toPruned: shorter, toRemembered: dates, bytes } = removes;
    if (!shorter && !dates) return bytes ? `Today that would free ${sizeOf(bytes)}.` : KEEP_WORDS.nothing;
    const frees = bytes ? ` That frees ${sizeOf(bytes)}.` : "";
    if (shorter && dates) return `Today ${transactions(shorter)} would be kept in a shorter form and ${countOf(dates)} only as ${theirDate(dates)}.${frees}`;
    return shorter ? `Today ${transactions(shorter)} would be kept in a shorter form.${frees}` : `Today ${transactions(dates)} would be kept only as ${theirDate(dates)}.${frees}`;
};

/** What the person did with the question: the two presses, or closed it with nothing pressed. */
export type KeepPress = "yes" | "no" | "closed";
/**
 * What the question's view shows: the question that is up (none: no sheet); `refused`: the supervisor did not take
 * the yes, and why (the sheet says so until it is closed); and `moment`, the number of the hold its two presses are
 * under (another number: the hold started anew, and is drawn anew).
 */
export type KeepAsking = { up: SignedKeepAsked | undefined; moment: number; refused?: SignedWhy };

const same = (a: Pick<SignedKeepAsked, "session" | "ask">, b: Pick<SignedKeepAsked, "session" | "ask">) => a.session === b.session && a.ask === b.ask;
const noAnswer = (): SignedSaid => ({ ok: false, why: "no-answer" });
/** The refusals that say the supervisor has no such question any more: closing the sheet that says so tells it nothing. */
const GONE: readonly SignedWhy[] = ["not-asked", "not-a-page"];
/**
 * One app's question in the line: the question as it is shown (its newest figures); why its yes was not taken, where
 * it was not; and `taken`: the supervisor took its yes, and has not said since what came of it (the same question
 * with other figures, or that it is over).
 */
type Entry = { shown: SignedKeepAsked; refused?: SignedWhy; taken?: true };

/**
 * The questions, for one person signed in. `now`: a clock in ms (read, never waited on). `start` opens the hooks'
 * events; the function it returns closes them.
 */
export const keepQuestions = (hooks: SignedKeepHooks, now: () => number) => {
    /** In the order their apps were first asked about: the first is up. */
    let line: Entry[] = [];
    /** Whether the sheet is in view (the page's word, `seen`), and when the question that is up came into view. */
    let inView = true;
    let since = 0;
    let moment = 0;
    /** A yes is on its way to the supervisor: nothing else is taken until its answer came. */
    let sending = false;
    let view: KeepAsking = { up: undefined, moment: 0 };
    const subs = new Set<() => void>();
    /** The hold of the question that is up starts now. */
    const hold = () => {
        since = now();
        moment++;
    };
    /** The line changed: where another question is up now (or the same with other figures), its moment starts. */
    const drawn = () => {
        const first = line[0];
        if (first?.shown !== view.up) {
            sending = false;
            if (first) hold();
        }
        if (first?.shown === view.up && moment === view.moment && first?.refused === view.refused) return;
        view = { up: first?.shown, moment, ...(first?.refused ? { refused: first.refused } : {}) };
        for (const draw of [...subs]) draw();
    };
    const heard = (event: SignedKeepAsked | SignedKeepOver) => {
        if (event.kind === "dock-signed-keep-over") {
            // (One whose yes was not taken says so until it is closed: it has no question left to be over.)
            line = line.filter((entry) => !(same(entry.shown, event) && entry.refused === undefined));
            return drawn();
        }
        // THE QUESTION IS THE APP'S, ABOUT ONE ACCOUNT'S SETTINGS: one that comes again while it is up or waits takes
        // its place, with the new figures. (Not one whose yes was refused: that one is done with.)
        const had = line.find((entry) => entry.shown.app === event.app && entry.shown.account === event.account && entry.refused === undefined);
        if (had) {
            had.shown = event;
            // (Asked once more after a yes that was taken: THE SAME SHEET, with the new figures, to be answered anew.)
            delete had.taken;
        } else line = [...line, { shown: event }];
        drawn();
    };
    return {
        start: () => hooks.signedKeepAsks(heard),
        subscribe: (draw: () => void) => {
            subs.add(draw);
            return () => void subs.delete(draw);
        },
        snapshot: () => view,
        /**
         * THE PAGE'S WORD ON WHETHER THE SHEET IS IN VIEW (the document is the one the person is looking at, it is this
         * sheet's turn, and nothing else of Home's stands over the stage). Out of view, "Keep less" and "Not now" are
         * not taken. Back in view, the hold of the question that is up starts anew.
         */
        seen(visible: boolean) {
            if (visible === inView) return;
            inView = visible;
            if (!visible || !line[0]) return;
            hold();
            drawn();
        },
        /**
         * THE PERSON'S PRESS on the question that is up. False: not taken (none is up, a yes is on its way, or "Keep
         * less" or "Not now" came before the question had been in view for `SIGNED_HOLD_MS`, or its yes was refused
         * before).
         *   closed with nothing pressed, and "Not now": the sheet goes at once, and the supervisor is told no. Nothing
         *   changes by a no, so its answer is not waited for. Closing the sheet that says a yes was refused tells it no
         *   as well (the app's page is still waiting for an answer), but where the refusal said that the question is
         *   open no longer.
         *   "Keep less": the supervisor is told yes, with how long the question had been in view. ONCE IT HAS TAKEN
         *   THE YES THE SHEET STAYS, taking no answer, until the supervisor says what came of it: the same question
         *   once more with other figures (the sheet's words change, and its answers have their moment anew), or that
         *   the question is over (the sheet goes). Closing the sheet meanwhile takes it away and tells the supervisor
         *   nothing: the yes is given. Refused as too soon: the question stays, to be pressed again. Refused for
         *   anything else: the sheet says why, in Home's words, until it is closed.
         */
        answer(press: KeepPress): boolean {
            const entry = line[0];
            if (!entry) return false;
            if (entry.taken) {
                if (press !== "closed") return false;
                line = line.filter((one) => one !== entry);
                drawn();
                return true;
            }
            if (sending) return false;
            const asked = entry.shown;
            const shown = inView ? Math.round(now() - since) : 0;
            const no = () => {
                line = line.filter((one) => one !== entry);
                drawn();
                if (entry.refused === undefined || !GONE.includes(entry.refused)) void hooks.signedKeepAnswer(asked, false, shown).catch(() => undefined);
                return true;
            };
            if (press === "closed") return no();
            // (Out of view the time in view is none: neither is taken. Nor where its yes was refused: the sheet's one press then is "Close".)
            if (entry.refused !== undefined || shown < SIGNED_HOLD_MS) return false;
            if (press === "no") return no();
            sending = true;
            const said = (word: SignedSaid) => {
                // (Over meanwhile, or asked again with other figures: this answer was to a question that is up no longer.)
                if (line[0] !== entry || entry.shown !== asked) return;
                // (Taken: nothing more is taken of this question until the supervisor's next word on it. `heard`.)
                if (word.ok) return void (entry.taken = true);
                sending = false;
                if (word.why !== "too-soon") entry.refused = word.why;
                drawn();
            };
            void hooks.signedKeepAnswer(asked, true, shown).catch(noAnswer).then(said);
            return true;
        },
    };
};
export type KeepQuestions = ReturnType<typeof keepQuestions>;
