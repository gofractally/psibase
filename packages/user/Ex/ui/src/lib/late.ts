// A PART OF THE PAGE THAT IS FETCHED WHEN IT IS FIRST ASKED FOR, and drawn the moment it has come.
//
// (Not React's `lazy` under a Suspense. React holds back what follows a fallback it has drawn until 300 ms have
// passed since the fallback: measured here on 2026-12-21, the landing page's script had come 5 ms after the page
// was first drawn and the landing page was shown 300 ms later, at every first visit. Here nothing is held back:
// a part that is already here is drawn in the page's first drawing, and one that comes later in the drawing after.)
import { type ComponentType, type ReactNode, createElement, useEffect, useState } from "react";

export type Late<P> = ((props: P) => ReactNode) & {
    /** Asks for the part now. Once: asking while it is on its way, or here, fetches nothing. */
    ask: () => Promise<void>;
};

/** `fetch` brings the part; `wait` stands in its place until it has come. */
export const late = <P extends object>(fetch: () => Promise<ComponentType<P>>, wait: ReactNode = null): Late<P> => {
    let part: ComponentType<P> | null = null;
    let asked: Promise<void> | null = null;
    const ask = () =>
        (asked ??= fetch().then(
            (came) => void (part = came),
            // (It could not be fetched: where the part is next drawn it is asked for again.)
            () => void (asked = null),
        ));
    const Part = (props: P) => {
        const [, drawAgain] = useState(0);
        useEffect(() => {
            let shown = true;
            if (!part) void ask().then(() => shown && drawAgain((n) => n + 1));
            return () => {
                shown = false;
            };
        }, []);
        return part ? createElement(part, props) : wait;
    };
    return Object.assign(Part, { ask });
};
