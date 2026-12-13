// MARKDOWN, PARSED: the one place the parser is named. Text in, a syntax tree out (mdast); nothing here makes
// HTML, and nothing that draws the tree (../../components/markdown.tsx) knows which parser made it.
//
// The parser is micromark (CommonMark, by its own test suite) through mdast-util-from-markdown, with the GFM
// extension (tables, strikethrough, task lists, bare addresses, footnotes). All of it is bundled into the app's
// own site; nothing is loaded when a page runs. Licences: ./NOTICE.md.
import type { Root } from "mdast";
import { fromMarkdown } from "mdast-util-from-markdown";
import { gfmFromMarkdown } from "mdast-util-gfm";
import { gfm } from "micromark-extension-gfm";

/** The most characters parsed: more is cut (an app bounds its own text long before). */
export const MAX_MARKDOWN = 256 * 1024;

export type MarkdownTree = Root;

export const parseMarkdown = (text: string): MarkdownTree => fromMarkdown(text.length > MAX_MARKDOWN ? text.slice(0, MAX_MARKDOWN) : text, { extensions: [gfm()], mdastExtensions: [gfmFromMarkdown()] });

/** An address a link may have: http or https, whole, with no name or password in it, and nothing else. */
export const safeHref = (href: string): string | null => {
    if (!/^https?:\/\/[^\s<>"'`]+$/i.test(href)) return null;
    try {
        const url = new URL(href);
        return (url.protocol === "http:" || url.protocol === "https:") && !url.username && !url.password ? url.href : null;
    } catch {
        return null;
    }
};
