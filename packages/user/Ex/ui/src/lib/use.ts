// How a view holds a live query open, and how it knows its own size.
import { type RefObject, useEffect, useRef, useState } from "react";

import type { Live } from "../hooks";

/**
 * The newest answer of a live query, held open while the view is shown. `key` names the query and its arguments:
 * when it changes the old query is stopped and the new one opened. `open` null: nothing is asked.
 *
 * AN ANSWER IS ITS OWN QUERY'S. A query that was stopped has none: opened again under the same name (a sheet put
 * away and shown again) it starts with nothing until its own answer comes, and what a stopped query hands over
 * late is dropped. (A node answers a moment after it is asked: what the query before it last said would be shown
 * as true in that moment.)
 */
export function useLive<T>(key: string, open: (() => Live<T>) | null): T | undefined {
    const [state, setState] = useState<{ key: string; value: T } | null>(null);
    const opener = useRef(open);
    opener.current = open;
    const asks = open !== null;
    useEffect(() => {
        const make = opener.current;
        if (!make) return;
        let held = true;
        const stop = make()((value) => {
            if (held) setState({ key, value });
        });
        return () => {
            held = false;
            stop();
            setState(null);
        };
    }, [key, asks]);
    // (An answer of the query before this one is not this one's.)
    return asks && state && state.key === key ? state.value : undefined;
}

/**
 * What `value` last was under `scope`, kept through the moments it is not known (undefined): what is asked anew at
 * every key typed has no answer for a moment, and what the answer before it said stands until the new one comes.
 * Under another scope nothing is kept.
 */
export function useKept<T>(scope: string, value: T | undefined): T | undefined {
    const [kept, setKept] = useState({ scope, value });
    const now = kept.scope !== scope || (value !== undefined && !Object.is(value, kept.value)) ? { scope, value } : kept;
    // (Set while drawing: React draws this view again at once, before anything of this pass is shown.)
    if (now !== kept) setKept(now);
    return now.value;
}

/** The size of a box, kept as it changes. */
export function useSize(ref: RefObject<HTMLElement | null>): { w: number; h: number } {
    const [size, setSize] = useState({ w: 0, h: 0 });
    useEffect(() => {
        const el = ref.current;
        if (!el) return;
        const read = () => setSize((s) => (s.w === el.clientWidth && s.h === el.clientHeight ? s : { w: el.clientWidth, h: el.clientHeight }));
        read();
        if (typeof ResizeObserver === "undefined") return;
        const seen = new ResizeObserver(read);
        seen.observe(el);
        return () => seen.disconnect();
    }, [ref]);
    return size;
}

/** Whether the window is as a media query says, kept as the window changes. */
function useMedia(query: string): boolean {
    const [is, setIs] = useState(() => typeof matchMedia === "function" && matchMedia(query).matches);
    useEffect(() => {
        if (typeof matchMedia !== "function") return;
        const media = matchMedia(query);
        const read = () => setIs(media.matches);
        read();
        media.addEventListener("change", read);
        return () => media.removeEventListener("change", read);
    }, [query]);
    return is;
}

/** Whether the narrow layout is on (700 px and narrower). */
export const useNarrow = (): boolean => useMedia("(max-width:700px)");

/**
 * A SHORT PHONE WINDOW: the narrow layout in a window lower than 730 px (the exchange's frame on a phone under Home's
 * bar is 670 high; a phone's whole screen, 844, is not short). MEASURED, in windows 390 and 402 wide: the margin form
 * with its head open, the head at its tallest (a level that says in words that it does not hold: five lines, 96 px),
 * a limit order and something set inside Advanced has 86.2 px for the order's lines in a window 730 high, and four
 * lines (the liq. price, what is paid or got, the fee, and one more) take 83: a window 727 px high is the lowest in
 * which the open head leaves them all four with nothing scrolled. In any lower window the open head costs one of
 * them: there the head opens closed (components/margin.tsx). (A narrower window needs more for the same four with its
 * head open, the form being taller there: 740 px at 360 wide.)
 */
export const SHORT = "(max-width:700px) and (max-height:729px)";
export const useShort = (): boolean => useMedia(SHORT);
