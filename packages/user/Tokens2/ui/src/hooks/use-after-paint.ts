import { useEffect, useState } from "react";

/**
 * True once the browser has painted what the component was first rendered
 * with.
 *
 * It is for a component's own question to the plugin. A question to the
 * plugin holds the browser's thread, which this page shares with the
 * supervisor's frame, for as long as the node takes to answer. A component
 * that asks in the render it first appears in sometimes begins a few
 * milliseconds before that render is painted, and holds the paint back by
 * the whole round trip: the same screen then comes at two speeds. Asked
 * after the paint, what is already known is on the screen while the rest
 * is fetched.
 */
export const useAfterPaint = () => {
    const [painted, setPainted] = useState(false);
    useEffect(() => {
        // The first frame after a render is the one that paints it; the
        // second comes when that paint is done.
        let second = 0;
        const first = requestAnimationFrame(() => {
            second = requestAnimationFrame(() => setPainted(true));
        });
        return () => {
            cancelAnimationFrame(first);
            cancelAnimationFrame(second);
        };
    }, []);
    return painted;
};
