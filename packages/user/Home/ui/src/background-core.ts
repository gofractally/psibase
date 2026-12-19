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
//   THE NOTICE (`backgroundNotices`; drawn by background.tsx). Each transaction an app submits in the background
//   is told to the person: one line for an app, however many it submitted since the line came up, until the person
//   closes it.
//
// WHAT IS APPROVED IS SAID IN HOME'S OWN FIXED WORDS (the owner's rule: Home has no way to check what an app's text
// would be approving). EVERY SENTENCE OF HOME'S IS HERE, `BACKGROUND_NAME` and `BACKGROUND_WORDS`: a word is changed
// in this one place. What an app wrote (its purposes when it asks, its words for what it did) is only ever shown set
// apart as the app's own, never among these.
//
// NOTHING HERE RUNS ON A CLOCK: the moment a question came up is read when it comes and again at a press. No app is
// named.
import type { BackgroundActed, BackgroundAnswer, BackgroundAsked, BackgroundHooks, BackgroundOver, BackgroundRow, BackgroundSaid } from "./hooks";
import { SECTIONS } from "./settings-core";

/** Home's name for the setting: under the app's name in the question's title bar, and over the switches. */
export const BACKGROUND_NAME = "Background transactions";
/** Home's own words: the question, what allowing means, the line over the switches, the notice, the buttons. */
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
} as const;
/** The way to the switches in Home, as its sentence says it: Home's settings, then the section the switches are in. */
export const BACKGROUND_SECTION = "apps";
export const backgroundWay = () => `${BACKGROUND_WORDS.settings} › ${SECTIONS.find((section) => section.id === BACKGROUND_SECTION)?.name ?? ""}`;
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

/**
 * One line of the notice: an app, how many transactions it submitted in the background since the line came up, how
 * many of them the network refused, the fuel they used together (digits), and the last of them (its time, and the
 * app's words for it).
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
        const line: Noticed = { app: event.app, count: (had?.count ?? 0) + 1, refused: (had?.refused ?? 0) + (event.applied ? 0 : 1), fuel: String(whole(had?.fuel ?? "0") + whole(event.fuel)), last: event };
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
/** Home's facts of a line, in the order they are said: when the last was, the fuel they used, and whether any was refused. `time`: how a moment is said. */
export const noticeFacts = (line: Noticed, capacity: string | undefined, time: (at: number) => string): string[] => {
    const share = capacity === undefined ? undefined : fuelShare(line.fuel, capacity);
    return [time(line.last.at), ...(share ? [BACKGROUND_WORDS.used(share)] : []), ...(line.refused ? [BACKGROUND_WORDS.refused(line.refused, line.count)] : [])];
};
