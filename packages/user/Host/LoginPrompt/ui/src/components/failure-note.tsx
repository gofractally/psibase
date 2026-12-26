import type { ReactNode } from "react";

import { linesOf } from "../lib/failure";

/**
 * What did not happen, in the page's own sentence, and under it the reason as it came (lib/failure.ts). `children`:
 * what the person can do about it, under the two.
 */
export const FailureNote = ({
    sentence,
    failure,
    children,
}: {
    sentence: string;
    failure: unknown;
    children?: ReactNode;
}) => {
    const [said, reason] = linesOf(sentence, failure);
    return (
        <div
            role="alert"
            className="border-destructive/40 mb-4 rounded-md border px-3 py-2 text-sm"
        >
            <p className="text-destructive font-medium">{said}</p>
            {reason && (
                <p className="text-muted-foreground mt-1 break-words">
                    {reason}
                </p>
            )}
            {children}
        </div>
    );
};
