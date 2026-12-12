// A small markdown reader for an app's description.
//
// It turns the text into a TREE OF PLAIN VALUES (below); the page draws
// that tree as elements (../components/markdown.tsx). No HTML is ever made
// from the text: whatever is not one of the few forms understood here is
// TEXT, and is shown as the characters it is. So raw HTML in a description
// shows as text, there are no pictures (an image is shown as its source
// text), and a link is a link only if it is https to an ordinary host;
// the page shows that host beside it.
//
// Understood: headings (#, ##, ###), paragraphs, lists (-, *, 1.), fenced
// code (```), and inside a line: `code`, **strong**, *emphasis* (_too_),
// [text](https://…). Nothing nests deeper than a few levels, and the whole
// is bounded.

export type Inline =
    | { kind: "text"; text: string }
    | { kind: "code"; text: string }
    | { kind: "strong"; children: Inline[] }
    | { kind: "em"; children: Inline[] }
    | { kind: "link"; href: string; host: string; children: Inline[] };

export type Block =
    | { kind: "heading"; level: 1 | 2 | 3; children: Inline[] }
    | { kind: "paragraph"; children: Inline[] }
    | { kind: "list"; ordered: boolean; items: Inline[][] }
    | { kind: "code"; text: string };

/** The most text that is read, in characters; the rest is not shown. */
export const MAX_TEXT = 32 * 1024;
/** The most blocks that are drawn. */
export const MAX_BLOCKS = 400;
const MAX_DEPTH = 3;
const MAX_LINK = 200;

/**
 * An address a description may link to: https, an ordinary host name (no
 * user part, no port tricks, no bare IP-less single label), nothing but
 * printable ASCII, bounded. Returns the host, or null.
 */
export const linkHost = (href: string): string | null => {
    if (href.length > MAX_LINK || !/^https:\/\/[\x21-\x7e]+$/.test(href)) return null;
    if (/[\\"'<>`]/.test(href)) return null;
    const host = href.slice("https://".length).split(/[/?#]/)[0];
    if (!/^[a-z0-9]([a-z0-9-]*[a-z0-9])?(\.[a-z0-9]([a-z0-9-]*[a-z0-9])?)+$/i.test(host)) return null;
    // (A name, not a number: the last label is letters.)
    if (!/\.[a-z]{2,}$/i.test(host)) return null;
    return host.toLowerCase();
};

const text = (value: string): Inline => ({ kind: "text", text: value });

/** Joins neighbouring pieces of text. */
const tidy = (parts: Inline[]): Inline[] => {
    const out: Inline[] = [];
    for (const part of parts) {
        const last = out[out.length - 1];
        if (part.kind === "text" && last?.kind === "text") last.text += part.text;
        else if (part.kind !== "text" || part.text) out.push(part);
    }
    return out;
};

/** The inline forms of one run of text. */
export const inline = (source: string, depth = 0, links = true): Inline[] => {
    const out: Inline[] = [];
    let plain = "";
    const flush = () => {
        if (plain) out.push(text(plain));
        plain = "";
    };
    let i = 0;
    while (i < source.length) {
        const c = source[i];
        // A backslash before a mark: the mark is text.
        if (c === "\\" && i + 1 < source.length && /[\\`*_[\]()#!-]/.test(source[i + 1])) {
            plain += source[i + 1];
            i += 2;
            continue;
        }
        if (c === "`") {
            const end = source.indexOf("`", i + 1);
            if (end > i + 1) {
                flush();
                out.push({ kind: "code", text: source.slice(i + 1, end) });
                i = end + 1;
                continue;
            }
        }
        if (depth < MAX_DEPTH && (c === "*" || c === "_")) {
            const mark = source.startsWith(c + c, i) ? c + c : c;
            const end = source.indexOf(mark, i + mark.length);
            const inner = end > 0 ? source.slice(i + mark.length, end) : "";
            // (An underscore inside a word is a character of the word.)
            const inWord = c === "_" && ((i > 0 && /\w/.test(source[i - 1])) || (end > 0 && /\w/.test(source[end + mark.length] ?? "")));
            if (end > 0 && inner.trim() === inner && inner && !inWord) {
                flush();
                out.push({ kind: mark.length === 2 ? "strong" : "em", children: inline(inner, depth + 1, links) });
                i = end + mark.length;
                continue;
            }
        }
        if (links && c === "[" && source[i - 1] !== "!") {
            const close = source.indexOf("](", i + 1);
            const end = close > 0 ? source.indexOf(")", close + 2) : -1;
            if (close > i + 1 && end > 0) {
                const label = source.slice(i + 1, close);
                const href = source.slice(close + 2, end).trim();
                const host = linkHost(href);
                if (host && !label.includes("[")) {
                    flush();
                    // (No link inside a link: the label's own forms are drawn, its links are not.)
                    out.push({ kind: "link", href, host, children: inline(label, depth + 1, false) });
                    i = end + 1;
                    continue;
                }
            }
        }
        plain += c;
        i += 1;
    }
    flush();
    return tidy(out);
};

const LIST = /^\s{0,3}(?:([-*])|(\d{1,3})[.)])\s+(.*)$/;
const HEADING = /^(#{1,6})\s+(.*?)\s*#*\s*$/;

/** The blocks of a description. */
export const parse = (source: string): Block[] => {
    const lines = source.slice(0, MAX_TEXT).replace(/\r\n?/g, "\n").split("\n");
    const blocks: Block[] = [];
    let paragraph: string[] = [];
    const flush = () => {
        if (paragraph.length) blocks.push({ kind: "paragraph", children: inline(paragraph.join(" ")) });
        paragraph = [];
    };
    for (let i = 0; i < lines.length && blocks.length < MAX_BLOCKS; i++) {
        const line = lines[i];
        if (/^\s{0,3}```/.test(line)) {
            flush();
            const code: string[] = [];
            i += 1;
            while (i < lines.length && !/^\s{0,3}```\s*$/.test(lines[i])) code.push(lines[i++]);
            blocks.push({ kind: "code", text: code.join("\n") });
            continue;
        }
        if (!line.trim()) {
            flush();
            continue;
        }
        const heading = HEADING.exec(line);
        if (heading) {
            flush();
            blocks.push({ kind: "heading", level: Math.min(heading[1].length, 3) as 1 | 2 | 3, children: inline(heading[2]) });
            continue;
        }
        const item = LIST.exec(line);
        if (item) {
            flush();
            const ordered = item[2] !== undefined;
            const last = blocks[blocks.length - 1];
            const list = last?.kind === "list" && last.ordered === ordered && lines[i - 1]?.trim() ? last : null;
            if (list) list.items.push(inline(item[3]));
            else blocks.push({ kind: "list", ordered, items: [inline(item[3])] });
            continue;
        }
        // A line that goes on under a list item belongs to it.
        const last = blocks[blocks.length - 1];
        if (!paragraph.length && last?.kind === "list" && /^\s{2,}\S/.test(line) && lines[i - 1]?.trim()) {
            const items = last.items;
            items[items.length - 1] = tidy([...items[items.length - 1], text(" "), ...inline(line.trim())]);
            continue;
        }
        paragraph.push(line.trim());
    }
    flush();
    return blocks;
};
