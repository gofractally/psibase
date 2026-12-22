// HOME · HOW MUCH HISTORY THIS DEVICE KEEPS, THE QUESTION BEFORE A LIMIT IS LOWERED (the rules and the words:
// signed-keep-core.ts).
//
// An app that may read the record of what this browser sent asks to keep it for fewer days, or in less space. Home
// asks the person first, ON THE SHEET ITS QUESTION ABOUT THE RECORD IS ASKED ON (signed.tsx; signed.css `#signed-ask`:
// the same frame, with the same manners), not on a second kind of sheet:
//
//   the title bar   WHO ASKS: the app's mark, and the app as Home names it (from Home's own list, its account first)
//   the body        HOME'S OWN WORDS AND FIGURES AND NOTHING ELSE: the question; one line for each setting that
//                   changes, the new value first and the present one after it; what would go today, or that nothing
//                   would. Of what the app wrote there are only the two numbers it asked for
//   two presses     "Keep less" (the one primary) and "Not now"; for a moment after the sheet comes into view neither
//                   is taken, and they are drawn so
//   closing it      the × and Escape: the sheet goes at once, and that is a no
//   asked again     the supervisor found that more would go than was shown: the same sheet with the new figures, and
//                   one line that says they changed
//   refused         the supervisor did not take the yes: the body says so in Home's own words, and its one press is
//                   "Close"
//
// ONE SHEET OF THE DOCK'S AT A TIME (`turns`, sheet-turns.ts): while another sheet's question came first, or something
// else of the page's stands over the stage (`covered`), this one waits, not drawn, and its moment has not started.
// What is under the sheet takes no press and no key while it is up (`under`), and the keyboard is on the sheet's title
// bar when it comes and back where it was when it goes.
//
// A page that is not React's puts it up with `mountSignedKeep`.
import { useLayoutEffect, useRef, useSyncExternalStore } from "react";
import { createRoot } from "react-dom/client";

import type { SignedKeepHooks } from "./hooks";
import { Mark } from "./launcher";
import { type SheetTurns, whichOf } from "./sheet-turns";
import "./signed.css";
import "./signed-keep.css";
import { KEEP_WORDS, type KeepQuestions, changesOf, keepQuestions, todayOf } from "./signed-keep-core";

/** This sheet's name among the dock's own (sheet-turns.ts). Its questions are numbered apart from the other sheets'. */
export const KEEP_SHEET = "signed-keep";
/** No other sheet to take turns with. */
const ALONE = { subscribe: () => () => undefined, snapshot: () => 0 };

export type KeepPage = {
    /**
     * An app as Home names it in its own sentences (`name`: its account first), its picture's address where it has
     * one, and what its mark's letter is of where it has none (`label`; none: its account).
     */
    app: (account: string) => { name: string; label?: string; icon?: string };
    /** The sheet is up (true), or is no more: what is under it takes no press and no key meanwhile. */
    under: (up: boolean) => void;
    /** Something else of the page's stands over the stage, or asks the person something: the sheet waits, not drawn, and its moment has not started. */
    covered?: boolean;
    /** The dock's sheets take turns: this one is drawn only while no other's question came before its own. */
    turns?: SheetTurns;
};
/** `questions`: the person's questions (signed-keep-core.ts), heard since before this was first drawn. */
export type KeepProps = KeepPage & { questions: KeepQuestions };

export function KeepSheet(props: KeepProps) {
    const { questions } = props;
    const { up, refused, moment } = useSyncExternalStore(questions.subscribe, questions.snapshot, questions.snapshot);
    const turns = props.turns ?? ALONE;
    useSyncExternalStore(turns.subscribe, turns.snapshot, turns.snapshot);
    // (Not this sheet's turn: another sheet's question came first, and is asked first.)
    const waits = props.covered === true || (up !== undefined && props.turns !== undefined && !props.turns.mine(KEEP_SHEET, whichOf(up)));
    const head = useRef<HTMLElement>(null);
    const under = useRef(props.under);
    useLayoutEffect(() => {
        under.current = props.under;
    });
    // (Whether the sheet is in view, said when this is first drawn and whenever it changes: the questions keep the time by it.)
    useLayoutEffect(() => {
        const say = () => questions.seen(!waits && document.visibilityState === "visible");
        say();
        document.addEventListener("visibilitychange", say);
        return () => document.removeEventListener("visibilitychange", say);
    }, [questions, waits]);

    const shown = up !== undefined && !waits;
    useLayoutEffect(() => {
        if (!shown) return;
        const were = document.activeElement instanceof HTMLElement && document.activeElement !== document.body ? document.activeElement : null;
        under.current(true);
        // (Escape closes it. Heard before the page's own keys: a key that closes the sheet is not also a key of what is under it.)
        const onKey = (event: KeyboardEvent) => {
            if (event.key !== "Escape") return;
            event.preventDefault();
            event.stopPropagation();
            questions.answer("closed");
        };
        document.addEventListener("keydown", onKey, true);
        return () => {
            document.removeEventListener("keydown", onKey, true);
            under.current(false);
            // (The keyboard goes back where it was, unless something else took it meanwhile.)
            const has = document.activeElement;
            if (were?.isConnected && (!has || has === document.body || !has.isConnected || has.closest("#signed-ask"))) were.focus({ preventScroll: true });
        };
    }, [shown, questions]);
    // (Each question that comes up has the keyboard on its title bar: not on a button, where a key on its way would press it.)
    const which = up && !waits ? whichOf(up) : "";
    // (And where its yes was refused: the press the keyboard was on is gone, and what the sheet says now is read from its title bar on.)
    useLayoutEffect(() => {
        if (which) head.current?.focus({ preventScroll: true });
    }, [which, refused]);

    if (!up || waits) return null;
    const app = props.app(up.app);
    return (
        <section id="signed-ask" data-asks="keep" role="dialog" aria-modal="true" aria-labelledby="signed-ask-title signed-keep-asks" aria-describedby={refused ? "signed-keep-refused" : "signed-keep-changes signed-keep-today"}>
            <header ref={head} tabIndex={-1}>
                <Mark app={{ app: up.app, name: app.label ?? up.app, about: "", icon: app.icon }} />
                <div className="grow">
                    <b id="signed-ask-title">{app.name}</b>
                </div>
                <button id="signed-ask-x" className="ask-x" type="button" aria-label={KEEP_WORDS.close} onClick={() => questions.answer("closed")}>
                    ×
                </button>
            </header>
            {refused ? (
                // (The supervisor did not take the yes: nothing was changed. Home's own words for it, and the one press.)
                <div id="signed-ask-body">
                    <p id="signed-keep-refused" role="alert">
                        {KEEP_WORDS.notKept} {KEEP_WORDS.why[refused]}
                    </p>
                    <div className="row done">
                        <button id="signed-keep-done" className="press" type="button" onClick={() => questions.answer("closed")}>
                            {KEEP_WORDS.close}
                        </button>
                    </div>
                </div>
            ) : (
                <div id="signed-ask-body">
                    <h2 id="signed-keep-asks">{KEEP_WORDS.asks}</h2>
                    {up.again ? (
                        <p id="signed-keep-again" role="status">
                            {KEEP_WORDS.again}
                        </p>
                    ) : null}
                    <ul id="signed-keep-changes">
                        {changesOf(up.was, up.asked).map((change) => (
                            <li key={change.id} data-setting={change.id}>
                                <b>{change.to}</b> <span>({change.now})</span>
                            </li>
                        ))}
                    </ul>
                    <p id="signed-keep-today">{todayOf(up.removes)}</p>
                    {/* (Another question's buttons, this one's when it comes into view again, and this one's when its figures are others, are other elements: their moment of taking no press starts anew, and is drawn anew.) */}
                    <div className="row" key={`${which} ${moment}`}>
                        <button id="signed-keep-yes" className="press" type="button" onClick={() => questions.answer("yes")}>
                            {KEEP_WORDS.yes}
                        </button>
                        <button id="signed-keep-no" className="press quiet" type="button" onClick={() => questions.answer("no")}>
                            {KEEP_WORDS.no}
                        </button>
                    </div>
                </div>
            )}
        </section>
    );
}

/**
 * The sheet in a page that is not React's: one root in the element given, a child of the stage beside the other
 * sheets' (`turns`: the same one those were mounted with). The element takes no room and stays at the stage's top edge
 * however far the stage is scrolled (signed.css `.signed-ask-root`), and the sheet under it is as tall as the stage
 * is: told here whenever the stage's size changes.
 */
export const mountSignedKeep = (into: HTMLElement, turns?: SheetTurns) => {
    const root = createRoot(into);
    into.classList.add("signed-ask-root");
    const stage = into.parentElement;
    const tall = () => into.style.setProperty("--signed-stage-h", `${stage?.clientHeight ?? 0}px`);
    const sized = new ResizeObserver(tall);
    if (stage) sized.observe(stage);
    tall();
    /** Whose questions are heard now, and the way to stop hearing them. */
    let of: { account: string; questions: KeepQuestions; stop: () => void } | undefined;
    return {
        /**
         * `account`: whose questions these are; they are heard from this call on, whenever the sheet is drawn.
         * Another account's are another sheet's: nothing asked of one person is shown to the next.
         */
        draw(account: string, hooks: SignedKeepHooks, page: Omit<KeepPage, "turns">) {
            if (of?.account !== account) {
                of?.stop();
                // (Each question is given its place among the dock's sheets as it comes, before it is kept: sheet-turns.ts.)
                const questions = keepQuestions(turns ? { signedKeepAnswer: hooks.signedKeepAnswer, signedKeepAsks: turns.hearing(KEEP_SHEET, hooks.signedKeepAsks) } : hooks, () => performance.now());
                const unfollow = turns?.follow(KEEP_SHEET, questions);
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
            root.render(<KeepSheet key={account} questions={of.questions} turns={turns} {...page} />);
        },
        /** Nobody is signed in: no sheet, and nothing is heard. */
        clear() {
            of?.stop();
            of = undefined;
            root.render(null);
        },
    };
};
