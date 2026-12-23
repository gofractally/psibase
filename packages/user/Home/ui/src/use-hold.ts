// HOME · A SHEET'S ANSWERS, HELD (hold.ts): whether the two answers of a question of the dock's own are held now, for
// a sheet React draws (signed.tsx, background.tsx).
import { useEffect, useState } from "react";

import { afterHold, inAWhile } from "./hold";

/**
 * Whether the answers drawn under the hold numbered `moment` are held. TRUE FROM THE FIRST PICTURE OF THEM (a hold
 * that began anew has another number: they are never drawn on first and off after), and false by itself when the
 * questions say nothing is left of it (`of.left`, the one rule: hold.ts `holdLeft`); the sheet is then drawn again,
 * with the answers on.
 */
export const useHold = (of: { left(): number }, moment: number): boolean => {
    const [over, setOver] = useState<number>();
    useEffect(() => afterHold(() => of.left(), inAWhile, () => setOver(moment)), [of, moment]);
    return over !== moment;
};
