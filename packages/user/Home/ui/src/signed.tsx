// HOME · THE RECORD OF WHAT THIS BROWSER SENT, THE QUESTION AND THE NOTICE (the rules: signed-core.ts).
//
// THE QUESTION. A page of an app reads the record of what the person sent from this browser, and the app has no leave
// yet. Home asks on A SHEET OF ITS OWN OVER THE STAGE, in the shape of the sheet that asks about background
// transactions (background.tsx), and with the same manners:
//
//   the title bar   the app's mark, and Home's question naming the app BY ITS ACCOUNT
//   the body        HOME'S OWN FIXED WORDS AND NOTHING ELSE (signed-core.ts `SIGNED_WORDS`): the app as Home names it
//                   (its account first), what it would read, that it is all or none, and where this is changed.
//                   NO TEXT OF THE APP'S IS IN THE SHEET: Home has no way to check anything an app says
//   two presses     "Allow" (the one primary) and "Not now"; for a moment after the sheet comes into view neither is
//                   taken, and they are drawn so
//   closing it      the × and Escape: the sheet goes at once (the supervisor writes a line that says no, its rule)
//   refused         the supervisor did not write the line: the body says so in Home's own words, and its one press
//                   is "Close"
//
// ONE SHEET OF THE DOCK'S AT A TIME (`turns`, sheet-turns.ts): while the other sheet's question came first, or
// something else of the page's stands over the stage (`covered`), this one waits, not drawn, and its moment has not
// started. What is under the sheet takes no press and no key while it is up (`under`), and the keyboard is on the
// sheet's title bar when it comes and back where it was when it goes.
//
// THE NOTICE (`SignedNotice`): a transaction was applied as the account that this browser did not send. One line of
// Home's own, first in the list where the notices of background transactions are (`Notices`), which takes no keyboard
// when it comes. Where an app may read the record, the line is a press that opens that app, named by its account; the
// × closes the line. WHETHER THE PERSON CAN SEE THE LINE is said to the notice from here (`seen`): the line is within
// the window, the document is the one they are looking at, and no sheet of Home's stands over it.
//
// A page that is not React's puts them up with `mountSigned` and `mountNotices`.
import { useLayoutEffect, useRef, useSyncExternalStore } from "react";
import { createRoot } from "react-dom/client";

import { BackgroundNoticeList, type NoticePage, timeOf } from "./background";
import { type BackgroundNotices, backgroundNotices } from "./background-core";
import type { BackgroundHooks, SignedHooks } from "./hooks";
import { Mark } from "./launcher";
import { type SheetTurns, whichOf } from "./sheet-turns";
import "./signed.css";
import { SIGNED_WORDS, type SignedNotices, type SignedQuestions, raiseOnDevice, signedNotices, signedQuestions, signedWay } from "./signed-core";

/** This sheet's name among the dock's own (sheet-turns.ts). */
export const SIGNED_SHEET = "signed";
/** No other sheet to take turns with. */
const ALONE = { subscribe: () => () => undefined, snapshot: () => 0 };

export type SignedPage = {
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
/** `questions`: the person's questions (signed-core.ts), heard since before this was first drawn. */
export type SignedProps = SignedPage & { questions: SignedQuestions };

export function SignedSheet(props: SignedProps) {
    const { questions } = props;
    const { up, refused, moment } = useSyncExternalStore(questions.subscribe, questions.snapshot, questions.snapshot);
    const turns = props.turns ?? ALONE;
    useSyncExternalStore(turns.subscribe, turns.snapshot, turns.snapshot);
    // (Not this sheet's turn: another sheet's question came first, and is asked first.)
    const covered = props.covered === true || (up !== undefined && props.turns !== undefined && !props.turns.mine(SIGNED_SHEET, whichOf(up)));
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
    const which = up && !covered ? whichOf(up) : "";
    // (And where its line was refused: the press the keyboard was on is gone, and what the sheet says now is read from its title bar on.)
    useLayoutEffect(() => {
        if (which) head.current?.focus({ preventScroll: true });
    }, [which, refused]);

    if (!up || covered) return null;
    const app = props.app(up.app);
    return (
        <section id="signed-ask" role="dialog" aria-modal="true" aria-labelledby="signed-ask-title" aria-describedby={refused ? "signed-ask-refused" : "signed-ask-asks signed-ask-all signed-ask-change"}>
            <header ref={head} tabIndex={-1}>
                <Mark app={{ app: up.app, name: app.label ?? up.app, about: "", icon: app.icon }} />
                <div className="grow">
                    <b id="signed-ask-title">{SIGNED_WORDS.title(up.app)}</b>
                </div>
                <button id="signed-ask-x" className="ask-x" type="button" aria-label={SIGNED_WORDS.close} onClick={() => questions.answer("closed")}>
                    ×
                </button>
            </header>
            {refused ? (
                // (The supervisor did not write the line: nothing was changed. Home's own words for it, and the one press.)
                <div id="signed-ask-body">
                    <p id="signed-ask-refused" role="alert">
                        {SIGNED_WORDS.notKept(app.name)} {SIGNED_WORDS.why[refused]}
                    </p>
                    <div className="row done">
                        <button id="signed-ask-done" className="press" type="button" onClick={() => questions.answer("closed")}>
                            {SIGNED_WORDS.close}
                        </button>
                    </div>
                </div>
            ) : (
                <div id="signed-ask-body">
                    <p id="signed-ask-asks">{SIGNED_WORDS.asks(app.name)}</p>
                    <p id="signed-ask-all">{SIGNED_WORDS.all}</p>
                    <p id="signed-ask-change">{SIGNED_WORDS.change(signedWay())}</p>
                    {/* (Another question's buttons, and this one's when it comes into view again, are other elements: their moment of taking no press starts anew, and is drawn anew.) */}
                    <div className="row" key={`${which} ${moment}`}>
                        <button id="signed-ask-allow" className="press" type="button" onClick={() => questions.answer("allow")}>
                            {SIGNED_WORDS.allow}
                        </button>
                        <button id="signed-ask-not-now" className="press quiet" type="button" onClick={() => questions.answer("not-now")}>
                            {SIGNED_WORDS["not-now"]}
                        </button>
                    </div>
                </div>
            )}
        </section>
    );
}

/**
 * The sheet in a page that is not React's: one root in the element given, a child of the stage beside the other
 * sheet's (`turns`: the same one that sheet was mounted with). The element takes no room and stays at the stage's top
 * edge however far the stage is scrolled (signed.css `.signed-ask-root`), and the sheet under it is as tall as the
 * stage is: told here whenever the stage's size changes.
 */
export const mountSigned = (into: HTMLElement, turns?: SheetTurns) => {
    const root = createRoot(into);
    into.classList.add("signed-ask-root");
    const stage = into.parentElement;
    const tall = () => into.style.setProperty("--signed-stage-h", `${stage?.clientHeight ?? 0}px`);
    const sized = new ResizeObserver(tall);
    if (stage) sized.observe(stage);
    tall();
    /** Whose questions are heard now, and the way to stop hearing them. */
    let of: { account: string; questions: SignedQuestions; stop: () => void } | undefined;
    return {
        /**
         * `account`: whose questions these are; they are heard from this call on, whenever the sheet is drawn.
         * Another account's are another sheet's: nothing asked of one person is shown to the next.
         */
        draw(account: string, hooks: Pick<SignedHooks, "signedAsks" | "signedAnswer">, page: Omit<SignedPage, "turns">) {
            if (of?.account !== account) {
                of?.stop();
                // (Each question is given its place among the dock's sheets as it comes, before it is kept: sheet-turns.ts.)
                const questions = signedQuestions(turns ? { signedAnswer: hooks.signedAnswer, signedAsks: turns.hearing(SIGNED_SHEET, hooks.signedAsks) } : hooks, () => performance.now());
                const unfollow = turns?.follow(SIGNED_SHEET, questions);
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
            root.render(<SignedSheet key={account} questions={of.questions} turns={turns} {...page} />);
        },
        /** Nobody is signed in: no sheet, and nothing is heard. */
        clear() {
            of?.stop();
            of = undefined;
            root.render(null);
        },
    };
};

/** What the notice needs of the page: an app as Home names it in its own sentences (its account first), and what opens one in Home. */
export type SignedNoticePage = { named: (account: string) => string; open: (app: string) => void };

/** How much of the line is within the window where the person can see it: all of it, but for what a browser rounds away. */
const IN_VIEW = 0.99;

/**
 * How the notice says when: the hour and the minute, as the other notices say them, where that was today; and the day
 * before them where it was not (what was applied while Home was closed may be days old), with the year where it was
 * another year.
 */
export const whenOf = (at: number, now: number = Date.now()) => {
    const [then, today] = [new Date(at), new Date(now)];
    if (then.getFullYear() === today.getFullYear() && then.getMonth() === today.getMonth() && then.getDate() === today.getDate()) return timeOf(at);
    return `${then.toLocaleDateString([], { day: "numeric", month: "short", ...(then.getFullYear() === today.getFullYear() ? {} : { year: "numeric" }) })}, ${timeOf(at)}`;
};

/** `notices`: the person's notice (signed-core.ts), heard since before this was first drawn; or, with `role`, that of the role they act in: the same line under a name of its own. */
export function SignedNotice(props: SignedNoticePage & { notices: SignedNotices; role?: boolean }) {
    const { notices } = props;
    const id = props.role ? "signed-elsewhere-role" : "signed-elsewhere";
    const seen = useSyncExternalStore(notices.subscribe, notices.snapshot, notices.snapshot);
    const line = useRef<HTMLElement>(null);
    const up = seen !== undefined;
    // (Whether the person can see the line, said when it is drawn and whenever that changes: the notice keeps the time
    // by it. A sheet of Home's makes what is under it take no press: under one, the line is not in view.)
    useLayoutEffect(() => {
        const drawn = line.current;
        if (!drawn) return;
        let within = false;
        const say = () => notices.seen(within && document.visibilityState === "visible" && !drawn.closest("[inert]"));
        const watched = new IntersectionObserver(
            (entries) => {
                within = (entries[entries.length - 1]?.intersectionRatio ?? 0) >= IN_VIEW;
                say();
            },
            { threshold: IN_VIEW },
        );
        watched.observe(drawn);
        const stood = new MutationObserver(say);
        stood.observe(document.body, { attributes: true, attributeFilter: ["inert"], subtree: true });
        document.addEventListener("visibilitychange", say);
        return () => {
            watched.disconnect();
            stood.disconnect();
            document.removeEventListener("visibilitychange", say);
            notices.seen(false);
        };
    }, [notices, up]);
    if (!seen) return null;
    const words = (
        <>
            <b className="bg-notice-what">{SIGNED_WORDS.elsewhere(seen.account, seen.count, seen.more)}</b>
            <small className="bg-notice-facts">{whenOf(seen.at)}</small>
        </>
    );
    return (
        <article className="bg-notice signed-notice" id={id} data-count={seen.count} ref={line}>
            {seen.open ? (
                // (An app may read the record: the line is the press that opens it, and says which app, by its account.)
                <button
                    className="grow signed-open"
                    id={`${id}-open`}
                    type="button"
                    data-app={seen.open}
                    onClick={() => {
                        const app = notices.press();
                        if (app) props.open(app);
                    }}
                >
                    {words}
                    <span className="signed-open-app">{SIGNED_WORDS.open(props.named(seen.open))}</span>
                </button>
            ) : (
                <div className="grow">{words}</div>
            )}
            <button className="ask-x" type="button" aria-label={SIGNED_WORDS.close} onClick={() => notices.close()}>
                ×
            </button>
        </article>
    );
}

/** No role is in use: no notice of one. */
const NO_ROLE = { subscribe: () => () => undefined, snapshot: () => undefined };

/**
 * THE DOCK'S NOTICES, one list: Home's own line of a transaction this browser did not send first, then a line for each
 * app that submitted in the background. `acting`: the notice of the role the person acts in, where they act in one:
 * A LINE OF ITS OWN UNDER THE PERSON'S, which says the role's account (a line says one account).
 */
export function Notices(props: NoticePage & SignedNoticePage & { notices: BackgroundNotices; seen: SignedNotices; acting?: SignedNotices }) {
    const acting = props.acting ?? NO_ROLE;
    const line = useSyncExternalStore(props.seen.subscribe, props.seen.snapshot, props.seen.snapshot);
    const role = useSyncExternalStore(acting.subscribe, acting.snapshot, acting.snapshot);
    const first =
        line || role ? (
            <>
                {line ? <SignedNotice notices={props.seen} named={props.named} open={props.open} /> : null}
                {role && props.acting ? <SignedNotice notices={props.acting} role named={props.named} open={props.open} /> : null}
            </>
        ) : undefined;
    return <BackgroundNoticeList notices={props.notices} app={props.app} capacity={props.capacity} first={first} />;
}

/**
 * The notices in a page that is not React's: one root in the element given, a child of the stage that takes no room
 * and stays at the stage's top edge (background.css `.bg-notice-root`).
 */
export const mountNotices = (into: HTMLElement) => {
    const root = createRoot(into);
    into.classList.add("bg-notice-root");
    let of: { whose: string; notices: BackgroundNotices; seen: SignedNotices; stop: () => void } | undefined;
    /** The notice of the role the person acts in, heard since that role was first said here. */
    let acting: { account: string; seen: SignedNotices; stop: () => void } | undefined;
    const left = () => {
        acting?.stop();
        acting = undefined;
    };
    /** The device's own notification as well, only where the person has allowed Home's before: never asked for here. */
    const raised = (account: string) => (sentence: string) => void raiseOnDevice(typeof Notification === "undefined" ? undefined : Notification, account, sentence);
    return {
        /**
         * `whose`: whose notices these are (another: another list, which starts empty); they are heard from this call
         * on. `account`: who Home is signed in as. What was applied as them while Home was closed is asked for once,
         * for each `whose`. `role`: the account of the role they act in, where they act in one: A TRANSACTION THAT
         * THIS BROWSER DID NOT SEND IS TOLD FOR THOSE TWO ACCOUNTS AND NO OTHER, each in a line that says which. A
         * role's is heard from the call that first says it until one says another, or none; entering one asks nothing.
         */
        draw(whose: string, account: string, hooks: Pick<BackgroundHooks, "backgroundActs"> & Pick<SignedHooks, "signedElsewhere" | "signedList" | "signedMissed" | "signedTold">, page: NoticePage & SignedNoticePage, role?: string) {
            if (of?.whose !== whose) {
                of?.stop();
                left();
                const notices = backgroundNotices(hooks);
                const seen = signedNotices(hooks, account, raised(account));
                const [unheard, unseen] = [notices.start(), seen.start()];
                of = {
                    whose,
                    notices,
                    seen,
                    stop: () => {
                        unheard();
                        unseen();
                    },
                };
            }
            const as = role === account ? undefined : role;
            if (acting?.account !== as) {
                left();
                if (as !== undefined) {
                    const seen = signedNotices(hooks, as, raised(as), "role");
                    acting = { account: as, seen, stop: seen.start() };
                }
            }
            root.render(<Notices key={whose} notices={of.notices} seen={of.seen} acting={acting?.seen} {...page} />);
        },
        /** Nobody is signed in, or the list is to start empty: no notice, and nothing is heard. */
        clear() {
            of?.stop();
            left();
            of = undefined;
            root.render(null);
        },
    };
};
