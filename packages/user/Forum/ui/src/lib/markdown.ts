// A post's text (Markdown) as a small tree, for ./../components/markdown.tsx
// to draw. The tree has only what is listed here: paragraphs, line breaks,
// bold, italic, inline code, fenced code, links to http and https, block
// quotes, lists and headings. There is no node for HTML: a `<` in the text
// is text, and it is drawn as text.
//
// AN ACCOUNT INSIDE THE TEXT. `@name` becomes a mention node ONLY when
// `name` is one of the post's own `mentions` (what the composer inserted
// and the chain checked). No other `@word` is looked for: text cannot make
// itself look like an account.

export type Inline =
    | { t: "text"; text: string }
    | { t: "code"; text: string }
    | { t: "b" | "i"; kids: Inline[] }
    | { t: "a"; href: string; kids: Inline[] }
    | { t: "mention"; name: string };

export type Block =
    | { t: "p"; lines: Inline[][] }
    | { t: "h"; level: number; kids: Inline[] }
    | { t: "pre"; text: string }
    | { t: "quote"; blocks: Block[] }
    | { t: "ul" | "ol"; items: Inline[][] };

const escaped = (text: string) => text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

/** An address a link may have: http or https, whole, and nothing else. */
export const safeHref = (href: string): string | null => {
    if (!/^https?:\/\/[^\s<>"'`]+$/i.test(href)) return null;
    try {
        const url = new URL(href);
        return url.protocol === "http:" || url.protocol === "https:" ? url.href : null;
    } catch {
        return null;
    }
};

const inlineRule = (mentions: readonly string[], inLink: boolean) => {
    const rules = [
        "`([^`\\n]+)`", // 1 code
        "\\*\\*(?=\\S)([^\\n]+?)(?<=\\S)\\*\\*", // 2 bold
        "\\*(?=[^\\s*])([^*\\n]+?)(?<=[^\\s*])\\*", // 3 italic
        "(?<![A-Za-z0-9_])_(?=[^\\s_])([^_\\n]+?)(?<=[^\\s_])_(?![A-Za-z0-9_])", // 4 italic
        inLink ? "(?!)()()" : "\\[([^\\]\\n]+)\\]\\(([^()\\s]+)\\)", // 5, 6 link
    ];
    const names = inLink ? [] : mentions.filter((name) => name.length > 0);
    if (names.length) {
        const any = [...names].sort((a, b) => b.length - a.length).map(escaped).join("|");
        rules.push(`(?<![A-Za-z0-9_.-])@(${any})(?![A-Za-z0-9_-])`); // 7 mention
    }
    return new RegExp(rules.join("|"), "g");
};

const text = (out: Inline[], s: string) => {
    if (!s) return;
    const before = out.at(-1);
    if (before?.t === "text") before.text += s;
    else out.push({ t: "text", text: s });
};

export const parseInline = (source: string, mentions: readonly string[] = [], inLink = false): Inline[] => {
    const out: Inline[] = [];
    const rule = inlineRule(mentions, inLink);
    let at = 0;
    for (let m = rule.exec(source); m; m = rule.exec(source)) {
        text(out, source.slice(at, m.index));
        at = m.index + m[0].length;
        if (m[1] !== undefined) out.push({ t: "code", text: m[1] });
        else if (m[2] !== undefined) out.push({ t: "b", kids: parseInline(m[2], mentions, inLink) });
        else if (m[3] !== undefined) out.push({ t: "i", kids: parseInline(m[3], mentions, inLink) });
        else if (m[4] !== undefined) out.push({ t: "i", kids: parseInline(m[4], mentions, inLink) });
        else if (m[5] !== undefined && m[6] !== undefined) {
            const href = safeHref(m[6]);
            // Not an address a link may have: the text as it was written.
            if (href) out.push({ t: "a", href, kids: parseInline(m[5], mentions, true) });
            else text(out, m[0]);
        } else if (m[7] !== undefined) out.push({ t: "mention", name: m[7] });
    }
    text(out, source.slice(at));
    return out;
};

const FENCE = /^\s{0,3}```/;
const HEADING = /^\s{0,3}(#{1,6})\s+(.*?)\s*#*\s*$/;
const BULLET = /^\s*[-*+]\s+(.*)$/;
const NUMBERED = /^\s*\d{1,9}[.)]\s+(.*)$/;
const QUOTE = /^\s{0,3}>\s?(.*)$/;

export const parseMarkdown = (source: string, mentions: readonly string[] = [], depth = 0): Block[] => {
    const blocks: Block[] = [];
    let para: string[] = [];
    let list: { t: "ul" | "ol"; items: string[] } | null = null;
    let quote: string[] = [];
    const flush = () => {
        if (para.length) blocks.push({ t: "p", lines: para.map((line) => parseInline(line, mentions)) });
        if (list) blocks.push({ t: list.t, items: list.items.map((item) => parseInline(item, mentions)) });
        if (quote.length) {
            const inner = quote.join("\n");
            blocks.push({
                t: "quote",
                blocks:
                    depth < 4
                        ? parseMarkdown(inner, mentions, depth + 1)
                        : [{ t: "p", lines: quote.map((line) => [{ t: "text", text: line } as Inline]) }],
            });
        }
        para = [];
        list = null;
        quote = [];
    };
    const lines = source.replace(/\r\n?/g, "\n").split("\n");
    for (let i = 0; i < lines.length; i++) {
        const line = lines[i];
        let m: RegExpExecArray | null;
        if (FENCE.test(line)) {
            flush();
            const code: string[] = [];
            while (++i < lines.length && !FENCE.test(lines[i])) code.push(lines[i]);
            blocks.push({ t: "pre", text: code.join("\n") });
        } else if ((m = QUOTE.exec(line))) {
            if (!quote.length) flush();
            quote.push(m[1]);
        } else if ((m = HEADING.exec(line))) {
            flush();
            blocks.push({ t: "h", level: m[1].length, kids: parseInline(m[2], mentions) });
        } else if ((m = BULLET.exec(line)) || (m = NUMBERED.exec(line))) {
            const t = BULLET.test(line) ? "ul" : "ol";
            if (!list || list.t !== t) {
                flush();
                list = { t, items: [] };
            }
            list.items.push(m[1]);
        } else if (!line.trim()) flush();
        else {
            if (list || quote.length) flush();
            para.push(line);
        }
    }
    flush();
    return blocks;
};
