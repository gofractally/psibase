// HOME · ACTING IN THE BACKGROUND, THE QUESTION (the rules: background-core.ts). An app asks whether it may act for
// the person while they are not pressing anything. Home draws the question as A SHEET OF ITS OWN OVER THE STAGE, as
// it draws another app's approval page (dock.css `#ask`): it comes down from under the bar, and never stands in it.
// Whatever the stage shows and however far that is scrolled, the sheet is where the person is looking.
//
//   the title bar   who asks: the app's mark and name, as Home names apps everywhere; and Home's name for what is
//                   asked, the one over the switches in Settings
//   the body        the app's reason, in its own words, as text: nothing of it is ever markup
//   two presses     "Allow" (the one primary) and "Not now"; for a moment after the sheet comes up neither is taken,
//                   and they are drawn so
//   closing it      the × and Escape: nothing is answered for the person and nothing is kept
//
// ONE SHEET AT A TIME: a second app that asks waits until the first is done with. A question that is over before it
// is answered goes. What is under the sheet takes no press and no key while it is up (`under`, the page's own to
// do), and the keyboard is on the sheet's title bar when it comes and back where it was when it goes.
//
// A page that is not React's puts it up with `mountBackground`.
import { useLayoutEffect, useRef, useSyncExternalStore } from "react";
import { createRoot } from "react-dom/client";

import "./background.css";
import { BACKGROUND_NAME, BACKGROUND_WORDS, type BackgroundQuestions, backgroundQuestions } from "./background-core";
import type { BackgroundHooks } from "./hooks";
import { Mark } from "./launcher";

export type BackgroundPage = {
    /** An app as Home names it: the name a person reads, and its picture's address where it has one. */
    app: (account: string) => { name: string; icon?: string };
    /** A sheet is up (true), or none is any more: what is under it takes no press and no key meanwhile. */
    under: (up: boolean) => void;
};
/** `questions`: the person's questions (background-core.ts), heard since before this was first drawn. */
export type BackgroundProps = BackgroundPage & { questions: BackgroundQuestions };

export function BackgroundSheet(props: BackgroundProps) {
    const { questions } = props;
    const { up } = useSyncExternalStore(questions.subscribe, questions.snapshot);
    const head = useRef<HTMLElement>(null);
    const under = useRef(props.under);
    useLayoutEffect(() => {
        under.current = props.under;
    });

    const shown = up !== undefined;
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
            if (were?.isConnected) were.focus({ preventScroll: true });
        };
    }, [shown, questions]);
    // (Each question that comes up has the keyboard on its title bar: not on a button, where a key on its way would press it.)
    const which = up ? `${up.session} ${up.ask}` : "";
    useLayoutEffect(() => {
        if (which) head.current?.focus({ preventScroll: true });
    }, [which]);

    if (!up) return null;
    const app = props.app(up.app);
    return (
        <section id="bg-ask" role="dialog" aria-modal="true" aria-labelledby="bg-ask-app" aria-describedby="bg-ask-reason">
            <header ref={head} tabIndex={-1}>
                <Mark app={{ app: up.app, name: app.name, about: "", icon: app.icon }} />
                <div className="grow">
                    <b id="bg-ask-app">{app.name}</b>
                    <small id="bg-ask-what">{BACKGROUND_NAME}</small>
                </div>
                <button id="bg-ask-x" className="ask-x" type="button" aria-label={BACKGROUND_WORDS.close} onClick={() => questions.answer("undecided")}>
                    ×
                </button>
            </header>
            <div id="bg-ask-body">
                <p id="bg-ask-reason">{up.reason}</p>
                {/* (Another question's buttons are other elements: their moment of taking no press starts anew, and is drawn anew.) */}
                <div className="row" key={which}>
                    <button id="bg-ask-allow" className="press" type="button" onClick={() => questions.answer("allow")}>
                        {BACKGROUND_WORDS.allow}
                    </button>
                    <button id="bg-ask-not-now" className="press quiet" type="button" onClick={() => questions.answer("not-now")}>
                        {BACKGROUND_WORDS["not-now"]}
                    </button>
                </div>
            </div>
        </section>
    );
}

/**
 * The sheet in a page that is not React's: one root in the element given, which is THE FIRST CHILD OF THE STAGE. The
 * element takes no room and stays at the stage's top edge however far the stage is scrolled (background.css
 * `.bg-ask-root`), and the sheet under it is as tall as the stage is: told here whenever the stage's size changes.
 */
export const mountBackground = (into: HTMLElement) => {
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
        draw(account: string, hooks: Pick<BackgroundHooks, "backgroundAsks" | "backgroundAnswer">, page: BackgroundPage) {
            if (of?.account !== account) {
                of?.stop();
                const questions = backgroundQuestions(hooks, () => performance.now());
                of = { account, questions, stop: questions.start() };
            }
            root.render(<BackgroundSheet key={account} questions={of.questions} {...page} />);
        },
        /** Nobody is signed in: no sheet, and nothing is heard. */
        clear() {
            of?.stop();
            of = undefined;
            root.render(null);
        },
    };
};
