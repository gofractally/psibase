// HOW A PLACE IS READ WHEN IT IS MOVED TO: from its top, or from the part its address names.
import { useEffect } from "react";

/**
 * `moves`: how many moves the person has made on the page itself (app.tsx). `where`: what names the place (a doc's
 * name); `part`: the id of the part asked for, or null. At a move, and when a page is opened at an address that names
 * a part, the part is brought into view, or the top. Back and Forward are no moves: the browser puts the page where
 * it was.
 */
export function useArrive(moves: number, where: string, part: string | null): void {
    useEffect(() => {
        const el = part ? document.getElementById(part) : null;
        if (el) el.scrollIntoView?.({ block: "start" });
        else if (moves && typeof scrollTo === "function") scrollTo(0, 0);
    }, [moves, where, part]);
}
