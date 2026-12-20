// What this page asks of xterm.js besides drawing: which of its two screens
// the shell's screen is drawn on, and what the terminal shows as text.
import type { Terminal } from "@xterm/xterm";

/**
 * THE FIRST THING THE TERMINAL IS WRITTEN, before anything is drawn: its
 * ALTERNATE SCREEN, and no cursor.
 *
 * What is drawn here is a whole screen, composed again for every size
 * (cli-host.wasm, clpsi's screen code): the kind of program a terminal has
 * its alternate screen for, and clpsi enters it in a real terminal
 * (rust/clpsi/src/tui.rs). On its NORMAL screen xterm.js takes every row for
 * a line of text that scrolls, and when the width changes it wraps the lines
 * again to the new width. The shell writes every row to its last column, so
 * on a narrower window every row was wrapped in two; this terminal keeps no
 * rows above its window (`scrollback: 0`), so xterm.js had nowhere to put
 * them: it moved its window one row down in rows it did not have, and, wide
 * again, joined the rows back and was left with fewer rows than the window.
 * The next thing written to the last row threw inside xterm.js, nothing
 * written after it was ever taken in, and the terminal stayed blank. On the
 * alternate screen xterm.js wraps nothing again: a change of size only adds
 * or drops rows and columns, and the shell draws the whole screen for it.
 */
export const ENTER = "\x1b[?1049h\x1b[?25l";

/**
 * What the terminal shows now, a row a line: the rows of its WINDOW, which
 * is what a person sees. (Not the rows from the top of what xterm.js keeps:
 * where it keeps rows above the window, those are not on the screen.)
 */
export const shown = (term: Pick<Terminal, "rows" | "buffer">): string => {
    const lines: string[] = [];
    const buffer = term.buffer.active;
    for (let y = 0; y < term.rows; ++y) lines.push(buffer.getLine(buffer.viewportY + y)?.translateToString(true) ?? "");
    return lines.join("\n");
};
