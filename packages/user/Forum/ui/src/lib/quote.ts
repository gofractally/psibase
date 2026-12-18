// QUOTING A POST: the words a reader selected in a post, put into their reply as a quote of it.
//
// WHAT IS STORED IS PLAIN MARKDOWN, and reads as a quote anywhere: a block quote whose first line is one link, to the
// quoted post's address in Home (../lib/handed-link.ts), saying "@author said:". Nothing else marks it, and no field
// of the chain's knows of it.
//
// WHAT IS DRAWN is the plugin's (client-plugin/src/markdown.rs): a block quote that begins with a link to a post of
// the same topic is headed by THAT POST'S AUTHOR, as the page knows it. The name written in the text is for readers
// of the plain text only; it is never what the page shows.

/** As much of what is selected as this file reads (a `Selection` is one). */
export type Selected = {
    isCollapsed: boolean;
    anchorNode: unknown;
    focusNode: unknown;
    toString(): string;
};

/** The words chosen, and the post they are of. */
export type Chosen = { number: number; author: string; words: string };

type Marked = { dataset?: { quotable?: string; author?: string } };
/** The text of a post (the element marked `data-quotable`: its post's number) that `node` is in. */
const postOf = (node: unknown): Marked | undefined => {
    const from = node as { closest?: (selector: string) => Marked | null; parentElement?: { closest: (selector: string) => Marked | null } | null } | null;
    if (!from) return undefined;
    return (typeof from.closest === "function" ? from.closest("[data-quotable]") : from.parentElement?.closest("[data-quotable]")) ?? undefined;
};

/**
 * What a selection chose to quote: words, ALL OF ONE POST'S TEXT (both ends in the same post's text). Nothing for no
 * selection, for white space only, and for one that begins in one post and ends in another or outside any.
 */
export const chosen = (selection: Selected | null | undefined): Chosen | undefined => {
    if (!selection || selection.isCollapsed) return undefined;
    const [from, to] = [postOf(selection.anchorNode), postOf(selection.focusNode)];
    if (!from || from !== to) return undefined;
    const number = Number(from.dataset?.quotable);
    const author = from.dataset?.author ?? "";
    const words = selection.toString().trim();
    if (!Number.isInteger(number) || number < 1 || !author || !words) return undefined;
    return { number, author, words };
};

/**
 * A line of plain words as Markdown that draws those same words: every character that would begin a form of
 * Markdown (emphasis, code, a link, an element, a heading, a list, a quote, a rule) is written as itself.
 */
const literal = (line: string): string =>
    line
        .trim()
        .replace(/[\\`*[\]<>&]/g, "\\$&")
        // (An underscore inside a word is a letter of it; at a word's edge it would be emphasis.)
        .replace(/(?<![A-Za-z0-9])_|_(?![A-Za-z0-9])/g, "\\_")
        .replace(/^(#{1,6}(?=\s|$)|[-+=~])/, "\\$1")
        .replace(/^(\d{1,9})([.)])(?=\s|$)/, "$1\\$2");

/**
 * THE QUOTE, as it is put into the reply: "> [@author said:](the post's link)", then the words, each line of them a
 * line of the block quote. `link`: the quoted post's address in Home.
 */
export const quoteMarkdown = (author: string, link: string, words: string): string => {
    const lines = words
        .replace(/\r\n?/g, "\n")
        .split("\n")
        .map(literal);
    // (No blank line first or last, and never two together: each would end the quote or open a gap in it.)
    const kept = lines.filter((line, i) => line || (i > 0 && lines[i - 1] !== "" && lines.slice(i).some(Boolean)));
    return [`> [@${author} said:](${link})`, ...kept.map((line) => (line ? `> ${line}` : ">"))].join("\n");
};

/** The reply's text with `quote` added at its end, apart from what was there, and a line to write the answer on. */
export const withQuote = (draft: string, quote: string): string => `${draft.trim() ? `${draft.replace(/\s+$/, "")}\n\n` : ""}${quote}\n\n`;

/**
 * The number of the post of this topic that a link in a post's text leads to: `href` is `topicLink` (the address in
 * Home of the topic's posts, ../lib/handed-link.ts `postsLink`) and a post's number, and nothing more.
 */
export const postOfLink = (href: string, topicLink: string): number | undefined => {
    if (!topicLink || !href.startsWith(topicLink)) return undefined;
    const rest = href.slice(topicLink.length);
    if (!/^[1-9]\d{0,4}$/.test(rest)) return undefined;
    const number = Number(rest);
    return number <= 65535 ? number : undefined;
};

/**
 * WHERE THE "Quote" BUTTON GOES, for a selection drawn at `box` (in the window): ABOVE where the selection begins,
 * as a reader with a mouse expects it; UNDER where it ends for a finger (`touch`), because a phone's own menu for a
 * selection (Copy, Look Up…) is drawn above it and would be drawn over the button. Kept inside the window, and under
 * what is fixed at its top (`top`).
 */
export const buttonPlace = (
    box: { left: number; right: number; top: number; bottom: number },
    button: { width: number; height: number },
    view: { width: number; height: number; top: number },
    touch: boolean,
): { left: number; top: number } => {
    const GAP = 8;
    const above = box.top - button.height - GAP;
    const under = box.bottom + GAP;
    const fits = (top: number) => top >= view.top && top + button.height <= view.height;
    const top = touch ? (fits(under) ? under : fits(above) ? above : Math.max(view.top, view.height - button.height - GAP)) : fits(above) ? above : fits(under) ? under : view.top;
    const left = Math.min(Math.max(GAP, touch ? box.right - button.width : box.left), Math.max(GAP, view.width - button.width - GAP));
    return { left, top };
};
