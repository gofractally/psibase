// WHAT A PRESS WAS ANSWERED WITH, where the page says it in a line of its own (a sheet's message line, the line
// under the order form's button): the page's own few words for it (`lib/failure.ts`). The text as it came is
// written nowhere until "Details" beside those words is pressed: then it stands under them, for somebody who has
// to quote it. It is never in the word at the foot of the page.
// (An answer with no words of its own is a reason the control beside it already says, the order form's button: then
// "Details" stands alone.)
import { useMemo, useState } from "react";

import type { Quote } from "../hooks";
import { type Said, unreadSaid } from "../lib/failure";
import { useKept } from "../lib/use";
import { CHANGE_IN_SETTINGS, SEND_WITHOUT_ASKING, usePage } from "../view";

/** A line's answer: the page's words for a failure, or words the form or the sheet found itself. */
export type Answered = Said | string;
/** Said as a reason is said, not as an error: the person said no, or nobody answered. */
export const calmly = (answer: Answered): boolean => typeof answer !== "string" && answer.calm;

/**
 * A READING THAT COULD NOT BE HAD (`Quote.unread`), as the page says it (`unreadSaid`); null: it was had. Between two
 * keys, while no reading has come, it stays as the last reading left it (`scope`: what the reading is of). It is the
 * same answer for as long as the same text stands: "Details" that were opened stay open from one key to the next.
 */
export function useUnread(scope: string, q: Pick<Quote, "unread"> | null | undefined): Said | null {
    const text = useKept(scope, q ? (q.unread ?? null) : undefined);
    return useMemo(() => (text == null ? null : unreadSaid(text)), [text]);
}

export function Answer({ answer }: { answer: Answered }) {
    /** The answer whose text is shown: "Details" opens one answer, and the next one comes closed. */
    const [shown, setShown] = useState<Answered | null>(null);
    if (typeof answer === "string") return <>{answer}</>;
    const open = shown === answer;
    return (
        <>
            {answer.text && <span className="said">{answer.text}</span>}
            {answer.raw !== null && <button type="button" className="mini det" aria-expanded={open} onClick={() => setShown(open ? null : answer)}>Details</button>}
            {answer.raw !== null && open && <span className="raw">{answer.raw}</span>}
        </>
    ); // prettier-ignore
}

/**
 * THE ONE QUESTION'S BUTTON ("Send without asking"), the same wherever it stands: in the stop form, and over the open
 * orders where a row asks. Whoever draws it draws it ONLY WHILE THE PERSON'S SWITCH IS OFF (`Page.sends` false).
 * Pressed, the host puts its own question, and that press is the only thing that does (`Page.allow`). Allowed: the
 * plugin says the switch is on, and the caller draws this no more. Not allowed: the button stays, and from then on
 * the line under it says where the switch is changed (plain words: the page has no address of the host's to open).
 */
export function Allow() {
    const page = usePage();
    const [asking, setAsking] = useState(false);
    const ask = async () => {
        setAsking(true);
        await page.allow();
        setAsking(false);
    };
    return (
        <span className="allow">
            <button type="button" className="mini" data-allow disabled={asking} onClick={() => void ask()}>{SEND_WITHOUT_ASKING}</button>
            {page.askedNo && <span className="l2" data-allow-where>{CHANGE_IN_SETTINGS}</span>}
        </span>
    ); // prettier-ignore
}

/** A list that is not what the exchange holds now, and its one button: nothing of it could be read (NOT AVAILABLE), or what is shown was read before and may lack the newest (NOT LIVE). Why is behind Details. */
export const Mark = ({ id, text, again }: { id: string; text: string; again: () => void }) => (
    <div className="unread" id={id}>
        <span className="badge off"><i />{text}</span>
        <button className="ghost" id="reread" onClick={again}>Refresh</button>
    </div>
); // prettier-ignore
