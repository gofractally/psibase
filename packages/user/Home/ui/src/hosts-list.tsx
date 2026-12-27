// HOME · A LIST OF SERVERS AN APP WANTS TO CONTACT, THE QUESTION (the rule: hosts-list-core.ts; the words:
// approvals.ts `hostListWords`). The question about one host stands in the dock's bar; a list has no room there. It
// is drawn as A SHEET OF THE DOCK'S OWN OVER THE STAGE, in the shape of the sheet that asks about background
// transactions (background.tsx): it comes down from under the bar and never stands in it.
//
//   the title bar   the app's mark, and THE QUESTION ITSELF, the app by its account first
//   the body        one line for all where every host is outside the network; then A ROW FOR EACH HOST: a tick (on at
//                   first), the host exactly as it will be requested, and under it what the Hosts registry knows of
//                   it; then what allowing means and where it is taken back
//   two presses     "Allow", the one primary: the ticked hosts are allowed, each by a line of its own, and those not
//                   ticked are kept as "Don't allow". It is OFF WHILE NO ROW IS TICKED, with the reason beside it.
//                   And "Don't allow": every row is kept so. For a moment after the sheet appears neither takes a
//                   press, and they are drawn so.
//   closing it      the × and Escape: NOTHING IS KEPT, of any row, and the app is answered no for each
//   the keyboard    Tab walks the rows and the presses; Space ticks; Enter is "Allow" wherever the keyboard is in the
//                   sheet but on another press, which it presses
//
// What is under the sheet takes no press and no key while it is up (`under`, the page's own to do); the keyboard is on
// the sheet's title bar when it comes, and back where it was when it goes. ONE QUESTION AT A TIME: the rule puts none
// while another is up (hosts-core.ts `allowStep`), and the page draws the dock's other sheets only once this one is gone.
//
// A page that is not React's puts the sheet up with `mountHostsSheet`.
import { useLayoutEffect, useRef, useState } from "react";
import { createRoot } from "react-dom/client";

import { type HostListAsked, hostListWords } from "./approvals";
import "./hosts-list.css";
import type { ListSaid } from "./hosts-list-core";
import { Mark } from "./launcher";

export type HostsSheetProps = {
    /** What is asked: the app, and the rows (approvals.ts `hostListAsked`). */
    asked: HostListAsked;
    /** The app's mark: what its letter is of, and its picture's address where it has one. */
    mark: { label: string; icon?: string };
    /** What the person did. (Whether it is taken yet is the rule's: hosts-list-core.ts `hostListPress`.) */
    answer: (said: ListSaid) => void;
    /** The sheet is up (true), or no longer: what is under it takes no press and no key meanwhile. */
    under: (up: boolean) => void;
};

export function HostsSheet(props: HostsSheetProps) {
    const { asked } = props;
    // (EVERY ROW IS TICKED AT FIRST: what is kept here is the rows the person took the tick off.)
    const [off, setOff] = useState<ReadonlySet<string>>(() => new Set());
    const ticked = asked.rows.map((row) => row.host).filter((host) => !off.has(host));
    const words = hostListWords(asked, ticked.length);
    const head = useRef<HTMLElement>(null);
    const now = useRef({ answer: props.answer, under: props.under, ticked });
    useLayoutEffect(() => {
        now.current = { answer: props.answer, under: props.under, ticked };
    });
    useLayoutEffect(() => {
        const were = document.activeElement instanceof HTMLElement && document.activeElement !== document.body ? document.activeElement : null;
        now.current.under(true);
        // (The keyboard is on the title bar: not on a tick or a press, where a key on its way would land.)
        head.current?.focus({ preventScroll: true });
        // (Heard before the page's own keys: a key of the sheet's is not also a key of what is under it.)
        const onKey = (event: KeyboardEvent) => {
            if (event.key === "Escape") {
                event.preventDefault();
                event.stopPropagation();
                return now.current.answer("close");
            }
            // ENTER IS THE PRIMARY ACTION, in the sheet. (On a press it is that press's own key; outside the sheet it is not the sheet's.)
            if (event.key !== "Enter" || !(event.target instanceof Element) || !event.target.closest("#hosts-ask") || event.target.closest("button")) return;
            event.preventDefault();
            event.stopPropagation();
            if (now.current.ticked.length) now.current.answer({ allow: now.current.ticked });
        };
        document.addEventListener("keydown", onKey, true);
        return () => {
            document.removeEventListener("keydown", onKey, true);
            now.current.under(false);
            // (The keyboard goes back where it was, unless something else took it meanwhile.)
            const has = document.activeElement;
            if (were?.isConnected && (!has || has === document.body || !has.isConnected || has.closest("#hosts-ask"))) were.focus({ preventScroll: true });
        };
    }, []);
    const tick = (host: string) =>
        setOff((was) => {
            const next = new Set(was);
            if (!next.delete(host)) next.add(host);
            return next;
        });
    return (
        <section id="hosts-ask" role="dialog" aria-modal="true" aria-labelledby="hosts-ask-title" aria-describedby="hosts-ask-means">
            <header ref={head} tabIndex={-1}>
                <Mark app={{ app: asked.app, name: props.mark.label, about: "", icon: props.mark.icon }} />
                <div className="grow">
                    <b id="hosts-ask-title">{words.title}</b>
                </div>
                <button id="hosts-ask-x" className="ask-x" type="button" aria-label={words.close} onClick={() => props.answer("close")}>
                    ×
                </button>
            </header>
            <div id="hosts-ask-body">
                {words.outside ? <p id="hosts-ask-outside">{words.outside}</p> : null}
                <ul id="hosts-ask-rows">
                    {words.rows.map((row) => (
                        <li key={row.host}>
                            <label className="hosts-row">
                                <input type="checkbox" checked={!off.has(row.host)} onChange={() => tick(row.host)} />
                                <span className="hosts-host">{row.host}</span>
                                <small className="hosts-known">{row.known}</small>
                            </label>
                        </li>
                    ))}
                </ul>
                <p id="hosts-ask-means">{words.means}</p>
                <div className="row">
                    {/* ("ALLOW" IS OFF WHILE NO ROW IS TICKED, and why is said beside it: it is not left to fail at the press.) */}
                    {words.why === undefined ? null : (
                        <small id="hosts-ask-why" role="status">
                            {words.why}
                        </small>
                    )}
                    <button id="hosts-ask-allow" className="press" type="button" disabled={words.why !== undefined} aria-describedby={words.why === undefined ? undefined : "hosts-ask-why"} onClick={() => props.answer({ allow: ticked })}>
                        {words.allow}
                    </button>
                    <button id="hosts-ask-deny" className="press quiet" type="button" onClick={() => props.answer("deny")}>
                        {words.deny}
                    </button>
                </div>
            </div>
        </section>
    );
}

/**
 * The sheet in a page that is not React's: one root in the element given, which is A CHILD OF THE STAGE. The element
 * takes no room and stays at the stage's top edge however far the stage is scrolled (hosts-list.css
 * `.hosts-ask-root`), and the sheet under it is as tall as the stage is: told here whenever the stage's size changes.
 */
export const mountHostsSheet = (into: HTMLElement) => {
    const root = createRoot(into);
    into.classList.add("hosts-ask-root");
    const stage = into.parentElement;
    const tall = () => into.style.setProperty("--hosts-stage-h", `${stage?.clientHeight ?? 0}px`);
    const sized = new ResizeObserver(tall);
    if (stage) sized.observe(stage);
    tall();
    return {
        /** The question that is to be seen now, or none. `which`: the question's own name; another name is another question, with every row ticked. */
        draw(up: (HostsSheetProps & { which: string }) | undefined) {
            if (!up) return root.render(null);
            const { which, ...props } = up;
            root.render(<HostsSheet key={which} {...props} />);
        },
    };
};
