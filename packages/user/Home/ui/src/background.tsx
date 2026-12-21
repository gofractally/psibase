// HOME · ACTING IN THE BACKGROUND, THE QUESTION (the rules: background-core.ts). An app asks whether it may act for
// the person while they are not pressing anything. Home draws the question as A SHEET OF ITS OWN OVER THE STAGE, as
// it draws another app's approval page (dock.css `#ask`): it comes down from under the bar, and never stands in it.
// Whatever the stage shows and however far that is scrolled, the sheet is where the person is looking.
//
//   the title bar   who asks: the app's mark and name, as Home names apps everywhere; and Home's name for the
//                   setting, the one over the switches in Settings
//   the body        WHAT IS APPROVED, IN HOME'S OWN FIXED WORDS (background-core.ts `BACKGROUND_WORDS`): Home's
//                   sentence naming the app; then what the app wrote, SET APART AS THE APP'S OWN WORDS (a block of
//                   its own, `.app-said`: text, never markup, its line breaks not kept); then what allowing means,
//                   in Home's three sentences. Nothing an app writes stands outside its block.
//   two presses     "Allow" (the one primary) and "Not now"; for a moment after the sheet comes into view neither is
//                   taken, and they are drawn so; and for that moment again each time they stand elsewhere than they
//                   stood (answer-hold.ts `answerMoves`)
//   closing it      the × and Escape: nothing is answered for the person and nothing is kept
//   refused         the supervisor did not take the answer: the body says so in Home's own words
//                   (`BACKGROUND_WORDS.notKept`, `.why`), and its one press is "Close"
//
// ONE SHEET AT A TIME: a second app that asks waits until the first is done with. A question that is over before it
// is answered goes. What is under the sheet takes no press and no key while it is up (`under`, the page's own to
// do), and the keyboard is on the sheet's title bar when it comes and back where it was when it goes. AND ONE SHEET
// OF THE DOCK'S AT A TIME (`turns`, sheet-turns.ts): while the question of another sheet of the dock's own came
// first (signed.tsx), this one waits as it does under anything else of the page's.
//
// IN VIEW. The sheet is not drawn while something else of the page's stands over the stage (`covered`), and it is
// not in view while the document is not the one the person is looking at (a tab behind another, a window put away).
// The questions are told each time that changes (`questions.seen`): the moment before a press is taken, and the time
// the supervisor is told the question was up, are counted from when it came into view.
//
// THE NOTICE (`BackgroundNoticeList`): each transaction an app submits in the background is told, in a list that
// hangs under the bar at the stage's top (never over the bar), takes no keyboard when it comes, and whose lines are
// closed by their × (a button: the keyboard reaches it). One line for an app: Home's sentence with the count, Home's
// facts (when, the fuel, whether any was refused), and the app's own words for the last, set apart as in the sheet.
// A line of Home's own that is no app's stands first in the same list (`first`: signed.tsx).
//
// A page that is not React's puts the sheet up with `mountBackground`, and the list with signed.tsx `mountNotices`.
import { type ReactNode, useLayoutEffect, useRef, useSyncExternalStore } from "react";
import { createRoot } from "react-dom/client";

import { answerMoves } from "./answer-hold";
import { answerParts } from "./answer-parts";
import "./background.css";
import { BACKGROUND_NAME, BACKGROUND_WORDS, type BackgroundNotices, type BackgroundQuestions, backgroundQuestions, backgroundWay, noticeFacts } from "./background-core";
import type { BackgroundHooks } from "./hooks";
import { Mark } from "./launcher";
import { type SheetTurns, whichOf } from "./sheet-turns";

/** This sheet's name among the dock's own (sheet-turns.ts). */
export const BACKGROUND_SHEET = "background";
/** No other sheet to take turns with. */
const ALONE = { subscribe: () => () => undefined, snapshot: () => 0 };

export type BackgroundPage = {
    /**
     * An app as Home names it in its own sentences (`name`), its picture's address where it has one, and what its
     * mark's letter is of where it has none (`label`; none: `name`).
     */
    app: (account: string) => { name: string; label?: string; icon?: string };
    /** A sheet is up (true), or none is any more: what is under it takes no press and no key meanwhile. */
    under: (up: boolean) => void;
    /** Something else of the page's stands over the stage, or asks the person something: the sheet waits, not drawn, and its moment has not started. */
    covered?: boolean;
    /** The dock's sheets take turns: this one is drawn only while no other's question came before its own. */
    turns?: SheetTurns;
};
/** `questions`: the person's questions (background-core.ts), heard since before this was first drawn. */
export type BackgroundProps = BackgroundPage & { questions: BackgroundQuestions };

export function BackgroundSheet(props: BackgroundProps) {
    const { questions } = props;
    const { up, refused, moment } = useSyncExternalStore(questions.subscribe, questions.snapshot, questions.snapshot);
    const turns = props.turns ?? ALONE;
    useSyncExternalStore(turns.subscribe, turns.snapshot, turns.snapshot);
    // (Not this sheet's turn: another sheet's question came first, and is asked first.)
    const covered = props.covered === true || (up !== undefined && props.turns !== undefined && !props.turns.mine(BACKGROUND_SHEET, whichOf(up)));
    const head = useRef<HTMLElement>(null);
    const under = useRef(props.under);
    useLayoutEffect(() => {
        under.current = props.under;
    });
    // (Whether the sheet is in view, said when this is first drawn and whenever it changes: the questions keep the time by it.)
    useLayoutEffect(() => {
        const say = () => questions.seen(!covered && document.visibilityState === "visible");
        say();
        document.addEventListener("visibilitychange", say);
        return () => document.removeEventListener("visibilitychange", say);
    }, [questions, covered]);

    const shown = up !== undefined && !covered;
    useLayoutEffect(() => {
        if (!shown) return;
        const were = document.activeElement instanceof HTMLElement && document.activeElement !== document.body ? document.activeElement : null;
        under.current(true);
        // (Escape closes it. Heard before the page's own keys: a key that closes the sheet is not also a key of what is under it.)
        const onKey = (event: KeyboardEvent) => {
            if (event.key !== "Escape") return;
            event.preventDefault();
            event.stopPropagation();
            questions.answer("undecided");
        };
        document.addEventListener("keydown", onKey, true);
        return () => {
            document.removeEventListener("keydown", onKey, true);
            under.current(false);
            // (The keyboard goes back where it was, unless something else took it meanwhile: a window of the page's that came over the sheet keeps it.)
            const has = document.activeElement;
            if (were?.isConnected && (!has || has === document.body || !has.isConnected || has.closest("#bg-ask"))) were.focus({ preventScroll: true });
        };
    }, [shown, questions]);
    // (Each question that comes up has the keyboard on its title bar: not on a button, where a key on its way would press it.)
    const which = up && !covered ? `${up.session} ${up.ask}` : "";
    // (And where its answer was refused: the press the keyboard was on is gone, and what the sheet says now is read from its title bar on.)
    useLayoutEffect(() => {
        if (which) head.current?.focus({ preventScroll: true });
    }, [which, refused]);
    // THE ANSWERS MOVED (answer-hold.ts `answerMoves`; issue 2945): "Allow" and "Not now" stand elsewhere than they
    // stood (the sheet came to rest, its words wrapped, the window was turned). The questions are told, and their hold
    // starts anew (`questions.moved`). Watched while the question's two answers are drawn, and looked at each time
    // this is drawn.
    const moves = useRef<{ look(): void } | undefined>(undefined);
    useLayoutEffect(() => {
        if (!which || refused) return;
        const watch = answerMoves({ answers: () => [document.getElementById("bg-ask-allow"), document.getElementById("bg-ask-not-now")], moved: () => questions.moved(), page: document, parts: answerParts(() => [document.getElementById("bg-ask-body")]) });
        moves.current = watch;
        return () => {
            moves.current = undefined;
            watch.end();
        };
    }, [which, refused, questions]);
    useLayoutEffect(() => moves.current?.look());

    if (!up || covered) return null;
    const app = props.app(up.app);
    return (
        <section id="bg-ask" role="dialog" aria-modal="true" aria-labelledby="bg-ask-app" aria-describedby={refused ? "bg-ask-refused" : "bg-ask-asks bg-ask-reason"}>
            <header ref={head} tabIndex={-1}>
                <Mark app={{ app: up.app, name: app.label ?? app.name, about: "", icon: app.icon }} />
                <div className="grow">
                    <b id="bg-ask-app">{app.name}</b>
                    <small id="bg-ask-what">{BACKGROUND_NAME}</small>
                </div>
                <button id="bg-ask-x" className="ask-x" type="button" aria-label={BACKGROUND_WORDS.close} onClick={() => questions.answer("undecided")}>
                    ×
                </button>
            </header>
            {refused ? (
                // (The supervisor did not take the answer: nothing was kept. Home's own words for it, and the one press.)
                <div id="bg-ask-body">
                    <p id="bg-ask-refused" role="alert">
                        {BACKGROUND_WORDS.notKept(app.name)} {BACKGROUND_WORDS.why[refused]}
                    </p>
                    <div className="row done">
                        <button id="bg-ask-done" className="press" type="button" onClick={() => questions.answer("undecided")}>
                            {BACKGROUND_WORDS.close}
                        </button>
                    </div>
                </div>
            ) : (
                <div id="bg-ask-body">
                    <p id="bg-ask-asks">{BACKGROUND_WORDS.asks(app.name)}</p>
                    <blockquote id="bg-ask-reason" className="app-said">
                        {up.reason}
                    </blockquote>
                    <p id="bg-ask-fuel">{BACKGROUND_WORDS.fuel}</p>
                    <p id="bg-ask-told">{BACKGROUND_WORDS.told}</p>
                    <p id="bg-ask-change">{BACKGROUND_WORDS.change(backgroundWay())}</p>
                    {/* (Another question's buttons, and this one's when it comes into view again, are other elements: their moment of taking no press starts anew, and is drawn anew.) */}
                    <div className="row" key={`${which} ${moment}`}>
                        <button id="bg-ask-allow" className="press" type="button" onClick={() => questions.answer("allow")}>
                            {BACKGROUND_WORDS.allow}
                        </button>
                        <button id="bg-ask-not-now" className="press quiet" type="button" onClick={() => questions.answer("not-now")}>
                            {BACKGROUND_WORDS["not-now"]}
                        </button>
                    </div>
                </div>
            )}
        </section>
    );
}

/**
 * The sheet in a page that is not React's: one root in the element given, which is THE FIRST CHILD OF THE STAGE. The
 * element takes no room and stays at the stage's top edge however far the stage is scrolled (background.css
 * `.bg-ask-root`), and the sheet under it is as tall as the stage is: told here whenever the stage's size changes.
 * `turns`: the dock's sheets take turns by it (the same one the other sheet was mounted with).
 */
export const mountBackground = (into: HTMLElement, turns?: SheetTurns) => {
    const root = createRoot(into);
    into.classList.add("bg-ask-root");
    const stage = into.parentElement;
    const tall = () => into.style.setProperty("--bg-stage-h", `${stage?.clientHeight ?? 0}px`);
    const sized = new ResizeObserver(tall);
    if (stage) sized.observe(stage);
    tall();
    /** Whose questions are heard now, and the way to stop hearing them. */
    let of: { account: string; questions: BackgroundQuestions; stop: () => void } | undefined;
    return {
        /**
         * `account`: whose questions these are; they are heard from this call on, whenever the sheet is drawn.
         * Another account's are another sheet's: nothing asked of one person is shown to the next.
         */
        draw(account: string, hooks: Pick<BackgroundHooks, "backgroundAsks" | "backgroundAnswer">, page: Omit<BackgroundPage, "turns">) {
            if (of?.account !== account) {
                of?.stop();
                // (Each question is given its place among the dock's sheets as it comes, before it is kept: sheet-turns.ts.)
                const questions = backgroundQuestions(turns ? { backgroundAnswer: hooks.backgroundAnswer, backgroundAsks: turns.hearing(BACKGROUND_SHEET, hooks.backgroundAsks) } : hooks, () => performance.now());
                const unfollow = turns?.follow(BACKGROUND_SHEET, questions);
                const unheard = questions.start();
                of = {
                    account,
                    questions,
                    stop: () => {
                        unheard();
                        unfollow?.();
                    },
                };
            }
            root.render(<BackgroundSheet key={account} questions={of.questions} turns={turns} {...page} />);
        },
        /** Nobody is signed in: no sheet, and nothing is heard. */
        clear() {
            of?.stop();
            of = undefined;
            root.render(null);
        },
    };
};

/** How a moment is said in a notice: the hour and the minute, as the device says them. */
export const timeOf = (at: number) => new Date(at).toLocaleTimeString([], { hour: "numeric", minute: "2-digit" });

export type NoticePage = {
    app: BackgroundPage["app"];
    /** The person's fuel when full, in digits (hooks.ts `Fuel`); none: not known, or the network does not bill. */
    capacity: () => string | undefined;
};
/**
 * `notices`: the person's notices (background-core.ts), heard since before this was first drawn. `first`: a line of
 * Home's own that is no app's, where there is one now (signed.tsx `SignedNotice`); it stands before the apps' lines.
 */
export function BackgroundNoticeList(props: NoticePage & { notices: BackgroundNotices; first?: ReactNode }) {
    const { notices } = props;
    const lines = useSyncExternalStore(notices.subscribe, notices.snapshot, notices.snapshot);
    if (!lines.length && !props.first) return null;
    return (
        <section id="bg-notices" aria-label={BACKGROUND_WORDS.notices} aria-live="polite">
            {props.first}
            {lines.map((line) => {
                const app = props.app(line.app);
                return (
                    <article className="bg-notice" key={line.app} data-app={line.app}>
                        <Mark app={{ app: line.app, name: app.label ?? app.name, about: "", icon: app.icon }} />
                        <div className="grow">
                            <b className="bg-notice-what">{BACKGROUND_WORDS.acted(app.name, line.count)}</b>
                            <small className="bg-notice-facts">{noticeFacts(line, props.capacity(), timeOf).join(" · ")}</small>
                            {line.last.words ? <blockquote className="app-said">{line.last.words}</blockquote> : null}
                        </div>
                        <button className="ask-x" type="button" aria-label={BACKGROUND_WORDS.close} onClick={() => notices.close(line.app)}>
                            ×
                        </button>
                    </article>
                );
            })}
        </section>
    );
}
