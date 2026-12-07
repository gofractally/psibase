// The keyboard and the pointer as a view is told of them
// (rust/psibase_client_plugin/src/term.rs `Key`, `Mouse`): what
// rust/clpsi/src/tui.rs `key_of` is for a terminal's own events.

/** A key as a view hears it: the character typed, or a name. */
export type Key = { code: string; ctrl: boolean; alt: boolean };

/** What a browser's key event has of use here. */
export type Pressed = { key: string; ctrlKey: boolean; altKey: boolean; metaKey: boolean; shiftKey: boolean; isComposing?: boolean };

const NAMED: Record<string, string> = {
    Enter: "Enter",
    Escape: "Esc",
    Tab: "Tab",
    Backspace: "Backspace",
    Delete: "Delete",
    ArrowUp: "Up",
    ArrowDown: "Down",
    ArrowLeft: "Left",
    ArrowRight: "Right",
    Home: "Home",
    End: "End",
    PageUp: "PageUp",
    PageDown: "PageDown",
};

/**
 * The key a press is, for the terminal; undefined: it is not the
 * terminal's (the browser's own shortcut with the command key, a modifier
 * alone, a key no terminal sends, text that is still being composed).
 */
export const keyOf = (event: Pressed): Key | undefined => {
    if (event.metaKey || event.isComposing) return undefined;
    const mods = { ctrl: event.ctrlKey, alt: event.altKey };
    const key = event.key;
    if (key === "Tab" && event.shiftKey) return { code: "BackTab", ...mods };
    if (NAMED[key]) return { code: NAMED[key], ...mods };
    if (/^F([1-9]|1[0-2])$/.test(key)) return { code: key, ...mods };
    // One character (a letter, a digit, a sign, a space; also one beyond the first plane).
    if ([...key].length === 1) return { code: event.ctrlKey ? key.toLowerCase() : key, ...mods };
    return undefined;
};

/** Text that arrived whole (pasted): each character as its key; a line's end is Enter. */
export const keysOfText = (text: string): Key[] =>
    [...text.replace(/\r\n?/g, "\n")].flatMap((ch): Key[] =>
        ch === "\n" ? [{ code: "Enter", ctrl: false, alt: false }] : ch === "\t" ? [{ code: "Tab", ctrl: false, alt: false }] : ch >= " " ? [{ code: ch, ctrl: false, alt: false }] : [],
    );

/** The cell of a grid of `cols` by `rows` that covers `box` which the point is in; undefined: outside it. */
export const cellAt = (box: { left: number; top: number; width: number; height: number }, cols: number, rows: number, x: number, y: number): { x: number; y: number } | undefined => {
    if (!(box.width > 0 && box.height > 0 && cols > 0 && rows > 0)) return undefined;
    const cx = Math.floor(((x - box.left) / box.width) * cols);
    const cy = Math.floor(((y - box.top) / box.height) * rows);
    return cx >= 0 && cy >= 0 && cx < cols && cy < rows ? { x: cx, y: cy } : undefined;
};
