// What a screen says besides its rows: that what is shown is not updating by itself, and of each field of the
// picture that it is not known yet, that nothing is there, or that it failed. Short, as the terminal view says
// them (cli-view/src/lib.rs), without its keys.
//
// Like the drawn screens (screens.tsx), nothing here asks anything of the plugin: "Read again" leaves through a
// callback, and the page's part opens its queries anew, which is when the plugin reads.
import { type ReactNode } from "react";

import { type Answer, type NotFollowed } from "./picture";
import { Info } from "./screens";

/** What a screen says of a field whose first answer has not come. */
export const NOT_KNOWN = "Not known yet.";

/** What a screen says where its answer has nothing in it. */
export const NOTHING = {
    people: "Nobody yet. Extend somebody good will, or record a favor somebody showed you.",
    history: "Nothing was recorded yet.",
    requests: "No requests yet.",
} as const;

/** What is said while the plugin's answers do not follow the chain by themselves. */
export const NOT_UPDATING = "Not updating by itself right now.";

/**
 * Why, as the plugin says it: the kind the host named and the failure's words, written as the terminal view
 * writes them. Either may be empty; with both empty there is nothing to say.
 */
export const whyNot = ({ kind, text }: NotFollowed): string => (kind && text ? `${kind}: ${text}` : kind || text);

const ReadAgain = ({ onReadAgain }: { onReadAgain: () => void }) => (
    <button type="button" className="btn" onClick={onReadAgain} data-testid="read-again">
        Read again
    </button>
);

/**
 * NOT UPDATING BY ITSELF: the notice a screen carries while the picture does not follow the chain (the plugin's
 * `notFollowed` is not null). What is shown stays; the reason is behind the "i", in the plugin's words; "Read
 * again" asks the page to read anew. Nothing is drawn while the chain is followed.
 */
export function NotUpdating({ notFollowed, onReadAgain }: { notFollowed: NotFollowed | null; onReadAgain: () => void }) {
    if (!notFollowed) return null;
    const reason = whyNot(notFollowed);
    return (
        <div className="fs-notice" role="status" data-testid="not-updating" data-kind={notFollowed.kind}>
            <span className="fs-notice-words">{NOT_UPDATING}</span>
            {reason && <Info label="Why it is not updating">{reason}</Info>}
            <ReadAgain onReadAgain={onReadAgain} />
        </div>
    );
}

/** A field that failed: the failure's words AS THEY ARE, and the way to read again. */
export function Failed({ words, onReadAgain }: { words: string; onReadAgain: () => void }) {
    return (
        <div className="fs-failed" data-testid="failed">
            <p className="problem" role="alert" data-testid="failed-words">
                {words}
            </p>
            <ReadAgain onReadAgain={onReadAgain} />
        </div>
    );
}

/**
 * ONE FIELD OF THE PICTURE ON A SCREEN. Not known yet: said so. Failed: the failure's words and "Read again";
 * nothing that was shown before is shown as if it still held. Known and with nothing in it (`empty`): the
 * screen's own sentence for that (`nothing`). Otherwise its rows, drawn by `children`.
 */
export function Answered<T>({
    answer,
    empty,
    nothing,
    onReadAgain,
    children,
}: {
    answer: Answer<T>;
    empty?: (value: T) => boolean;
    nothing?: ReactNode;
    onReadAgain: () => void;
    children: (value: T) => ReactNode;
}) {
    if (answer.state === "unknown")
        return (
            <p className="quiet" data-testid="not-known">
                {NOT_KNOWN}
            </p>
        );
    if (answer.state === "failed") return <Failed words={answer.words} onReadAgain={onReadAgain} />;
    if (empty?.(answer.value))
        return (
            <p className="quiet" data-testid="nothing">
                {nothing}
            </p>
        );
    return <>{children(answer.value)}</>;
}
