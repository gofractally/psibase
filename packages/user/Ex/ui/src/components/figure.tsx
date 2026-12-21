// THE ONE FIELD A FIGURE IS TYPED IN: a price, an amount, a total, in the two forms and in every sheet.
import { type InputHTMLAttributes, useLayoutEffect, useReducer, useRef, useState } from "react";

import { grouped, typedFigure } from "../lib/num";

type Props = Omit<InputHTMLAttributes<HTMLInputElement>, "value" | "onChange" | "inputMode" | "autoComplete"> & { value: string; set: (plain: string) => void; places: number };
/**
 * WHAT IT HOLDS IS THE PLAIN NUMBER (`value`, and what `set` is told: digits and one point, to `places`), as every
 * reckoning of the page takes it. WHAT IT SHOWS has the whole part grouped by three with ",", written by the field
 * itself as the person types: nobody is asked to put a comma in or to take one out. The caret stays at the digit it
 * was at when a comma comes or goes; Backspace just after a comma takes the digit before it, Delete before one the
 * digit after it (lib/num `typedFigure`). What is pasted with commas, spaces or wide digits is taken as the number it
 * says. WHILE A WORD IS BEING COMPOSED (an input method's keys) the field is left as the method writes it, and is
 * read when the word is done. What another control writes (Max, a part of it, a price picked in the book) is grouped
 * as what is typed is.
 */
export function Figure({ value, set, places, ...rest }: Props) {
    const field = useRef<HTMLInputElement>(null), caret = useRef<number | null>(null); // prettier-ignore
    const [composed, setComposed] = useState<string | null>(null);
    // (a key that leaves the number as it was, a comma typed, changes nothing above: the field is drawn again all the same, and its caret put)
    const [, redraw] = useReducer((n: number) => n + 1, 0);
    const shown = grouped(value);
    useLayoutEffect(() => {
        const el = field.current, at = caret.current; // prettier-ignore
        caret.current = null;
        if (el && at !== null && document.activeElement === el) el.setSelectionRange(at, at);
    });
    const take = (el: HTMLInputElement, deleted: "back" | "forward" | null) => {
        const typed = typedFigure(shown, el.value, el.selectionStart ?? el.value.length, places, deleted);
        caret.current = typed.caret;
        set(typed.plain);
        redraw();
    };
    return (
        <input ref={field} inputMode="decimal" autoComplete="off" {...rest} value={composed ?? shown}
            onCompositionStart={() => setComposed(shown)}
            onCompositionEnd={(e) => { setComposed(null); take(e.currentTarget, null); }}
            onChange={(e) => {
                if (composed !== null) return setComposed(e.target.value);
                const kind = (e.nativeEvent as InputEvent).inputType ?? "";
                take(e.target, kind.startsWith("delete") ? (kind.endsWith("Forward") ? "forward" : "back") : null);
            }} />
    ); // prettier-ignore
}
