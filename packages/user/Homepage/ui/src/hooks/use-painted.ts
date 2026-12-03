import { useEffect, useState } from "react";

/**
 * False until the browser has painted a frame after `ready` became true.
 *
 * A legacy plugin's request is a synchronous XHR on the page's own thread
 * (Supervisor `plugin-host.ts`), so a query started in the same turn as a
 * commit can hold that commit's paint for the whole request. A query that is
 * not needed for the first content waits for this (gofractally/psibase#2373).
 */
export const usePainted = (ready = true): boolean => {
    const [painted, setPainted] = useState(false);

    useEffect(() => {
        if (!ready) return;
        // The first callback runs before the frame that holds the commit is
        // painted; the second runs after it.
        let second = 0;
        const first = requestAnimationFrame(() => {
            second = requestAnimationFrame(() => setPainted(true));
        });
        return () => {
            cancelAnimationFrame(first);
            cancelAnimationFrame(second);
        };
    }, [ready]);

    return painted;
};
