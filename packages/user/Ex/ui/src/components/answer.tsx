// WHAT A PRESS WAS ANSWERED WITH, where the page says it in a line of its own (a sheet's message line, the line
// under the order form's button): the page's own few words for it (`lib/failure.ts`). The text as it came is
// written nowhere until "Details" beside those words is pressed: then it stands under them, for somebody who has
// to quote it. It is never in the word at the foot of the page.
import { useState } from "react";

import type { Said } from "../lib/failure";

/** A line's answer: the page's words for a failure, or words the form or the sheet found itself. */
export type Answered = Said | string;
/** Said as a reason is said, not as an error: the person said no, or nobody answered. */
export const calmly = (answer: Answered): boolean => typeof answer !== "string" && answer.calm;

export function Answer({ answer }: { answer: Answered }) {
    /** The answer whose text is shown: "Details" opens one answer, and the next one comes closed. */
    const [shown, setShown] = useState<Answered | null>(null);
    if (typeof answer === "string") return <>{answer}</>;
    const open = shown === answer;
    return (
        <>
            <span className="said">{answer.text}</span>
            {answer.raw !== null && <button type="button" className="mini det" aria-expanded={open} onClick={() => setShown(open ? null : answer)}>Details</button>}
            {answer.raw !== null && open && <span className="raw">{answer.raw}</span>}
        </>
    ); // prettier-ignore
}
