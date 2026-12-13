// A MESSAGE'S TEXT (Markdown) as a small tree, for components/markdown.tsx to draw, and the toolbar's edits.
//
// The same design as Forum's parser (packages/user/Forum/ui/src/lib/markdown.ts), which lives inside Forum's page
// and cannot be depended on from here; this one adds what mail needs (strikethrough, rules, tables, images as
// links). PROPOSED: one parser in shared-ui for both.
//
// SAFE BY WHAT THE TREE CAN HOLD. There is no node for HTML: a `<` in the text is text and is drawn as text. A
// link's address is http or https, whole, or it is no link (javascript:, data:, anything else: the text as it was
// written). There is no node that loads anything: an image `![words](address)` is a LINK that says it is a picture,
// never fetched, so opening a message asks no server for anything (no tracking pixel). A picture that should be
// seen is an attachment.

export type Inline =
    | { t: "text"; text: string }
    | { t: "code"; text: string }
    | { t: "b" | "i" | "s"; kids: Inline[] }
    | { t: "a"; href: string; picture: boolean; kids: Inline[] };

export type Block =
    | { t: "p"; lines: Inline[][] }
    | { t: "h"; level: number; kids: Inline[] }
    | { t: "pre"; text: string }
    | { t: "quote"; blocks: Block[] }
    | { t: "ul" | "ol"; items: Inline[][] }
    | { t: "hr" }
    | { t: "table"; head: Inline[][]; rows: Inline[][][] };

/** An address a link may have: http or https, whole, and nothing else. */
export const safeHref = (href: string): string | null => {
    if (!/^https?:\/\/[^\s<>"'`]+$/i.test(href)) return null;
    try {
        const url = new URL(href);
        return (url.protocol === "http:" || url.protocol === "https:") && !url.username && !url.password ? url.href : null;
    } catch {
        return null;
    }
};

const INLINE = new RegExp(
    [
        "`([^`\\n]+)`", // 1 code
        "\\*\\*(?=\\S)([^\\n]+?)(?<=\\S)\\*\\*", // 2 bold
        "\\*(?=[^\\s*])([^*\\n]+?)(?<=[^\\s*])\\*", // 3 italic
        "(?<![A-Za-z0-9_])_(?=[^\\s_])([^_\\n]+?)(?<=[^\\s_])_(?![A-Za-z0-9_])", // 4 italic
        "~~(?=\\S)([^\\n]+?)(?<=\\S)~~", // 5 struck
        "(!?)\\[([^\\]\\n]*)\\]\\(([^()\\s]+)\\)", // 6 picture?, 7 words, 8 address
        "<(https?://[^\\s<>]+)>", // 9 an address in angle brackets
    ].join("|"),
    "g",
);

const text = (out: Inline[], s: string) => {
    if (!s) return;
    const before = out.at(-1);
    if (before?.t === "text") before.text += s;
    else out.push({ t: "text", text: s });
};

export const parseInline = (source: string, depth = 0): Inline[] => {
    const out: Inline[] = [];
    if (depth > 6) return [{ t: "text", text: source }];
    const rule = new RegExp(INLINE.source, "g");
    let at = 0;
    for (let m = rule.exec(source); m; m = rule.exec(source)) {
        text(out, source.slice(at, m.index));
        at = m.index + m[0].length;
        if (m[1] !== undefined) out.push({ t: "code", text: m[1] });
        else if (m[2] !== undefined) out.push({ t: "b", kids: parseInline(m[2], depth + 1) });
        else if (m[3] !== undefined) out.push({ t: "i", kids: parseInline(m[3], depth + 1) });
        else if (m[4] !== undefined) out.push({ t: "i", kids: parseInline(m[4], depth + 1) });
        else if (m[5] !== undefined) out.push({ t: "s", kids: parseInline(m[5], depth + 1) });
        else if (m[8] !== undefined) {
            const href = safeHref(m[8]);
            // Not an address a link may have: the text as it was written.
            if (href) out.push({ t: "a", href, picture: m[6] === "!", kids: [{ t: "text", text: m[7] || href }] });
            else text(out, m[0]);
        } else if (m[9] !== undefined) {
            const href = safeHref(m[9]);
            if (href) out.push({ t: "a", href, picture: false, kids: [{ t: "text", text: href }] });
            else text(out, m[0]);
        }
    }
    text(out, source.slice(at));
    return out;
};

const FENCE = /^\s{0,3}```/;
const HEADING = /^\s{0,3}(#{1,6})\s+(.*?)\s*#*\s*$/;
const BULLET = /^\s*[-*+]\s+(.*)$/;
const NUMBERED = /^\s*\d{1,9}[.)]\s+(.*)$/;
const QUOTE = /^\s{0,3}>\s?(.*)$/;
const RULE = /^\s{0,3}([-*_])(\s*\1){2,}\s*$/;
const ROW = /^\s*\|(.+)\|\s*$/;
const DIVIDER = /^\s*\|(\s*:?-{1,}:?\s*\|)+\s*$/;
const cells = (row: string) => row.split("|").map((cell) => parseInline(cell.trim()));

export const parseMarkdown = (source: string, depth = 0): Block[] => {
    const blocks: Block[] = [];
    let para: string[] = [];
    let list: { t: "ul" | "ol"; items: string[] } | null = null;
    let quote: string[] = [];
    const flush = () => {
        if (para.length) blocks.push({ t: "p", lines: para.map((line) => parseInline(line)) });
        if (list) blocks.push({ t: list.t, items: list.items.map((item) => parseInline(item)) });
        if (quote.length) blocks.push({ t: "quote", blocks: depth < 4 ? parseMarkdown(quote.join("\n"), depth + 1) : [{ t: "p", lines: quote.map((line) => [{ t: "text", text: line } as Inline]) }] });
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
        } else if (RULE.test(line)) {
            flush();
            blocks.push({ t: "hr" });
        } else if ((m = HEADING.exec(line))) {
            flush();
            blocks.push({ t: "h", level: m[1].length, kids: parseInline(m[2]) });
        } else if ((m = ROW.exec(line)) && i + 1 < lines.length && DIVIDER.test(lines[i + 1])) {
            flush();
            const head = cells(m[1]);
            const rows: Inline[][][] = [];
            i++;
            while (i + 1 < lines.length && rows.length < 200 && (m = ROW.exec(lines[i + 1]))) {
                // (A row has as many cells as the head: more are dropped, fewer are empty.)
                const row = cells(m[1]).slice(0, head.length);
                while (row.length < head.length) row.push([]);
                rows.push(row);
                i++;
            }
            blocks.push({ t: "table", head, rows });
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

// ------------------------------------------------------------------ the toolbar

/** What is in the box, and what is chosen in it. */
export type Edit = { text: string; start: number; end: number };
export type Tool = "bold" | "italic" | "strike" | "code" | "link" | "heading" | "bullets" | "numbers" | "quote" | "block" | "rule" | "table";

const WRAP: Partial<Record<Tool, [string, string, string]>> = { bold: ["**", "**", "bold"], italic: ["*", "*", "italic"], strike: ["~~", "~~", "struck out"], code: ["`", "`", "code"] };
const PREFIX: Partial<Record<Tool, (n: number) => string>> = { heading: () => "## ", bullets: () => "- ", numbers: (n) => `${n + 1}. `, quote: () => "> " };
const STRIP = /^(\s{0,3}(#{1,6}\s+|>\s?|[-*+]\s+|\d{1,9}[.)]\s+))/;

/** What a press of a tool makes of the box: Markdown around what is chosen (or a word to write over), or at the lines' starts. */
export const applyTool = (tool: Tool, { text: all, start, end }: Edit, link = "https://"): Edit => {
    const chosen = all.slice(start, end);
    const wrap = WRAP[tool];
    if (wrap) {
        const [open, close, word] = wrap;
        // Pressed again on what it made: taken off.
        if (all.slice(start - open.length, start) === open && all.slice(end, end + close.length) === close) return { text: all.slice(0, start - open.length) + chosen + all.slice(end + close.length), start: start - open.length, end: end - open.length };
        const inner = chosen || word;
        return { text: all.slice(0, start) + open + inner + close + all.slice(end), start: start + open.length, end: start + open.length + inner.length };
    }
    if (tool === "link") {
        const words = chosen || "link";
        const made = `[${words}](${link})`;
        // What is chosen after: the address, to type over (or the words, where an address was given).
        const at = start + words.length + 3;
        return { text: all.slice(0, start) + made + all.slice(end), start: at, end: at + link.length };
    }
    const lineStart = all.lastIndexOf("\n", start - 1) + 1;
    const found = all.indexOf("\n", end);
    const lineEnd = found < 0 ? all.length : found;
    const prefix = PREFIX[tool];
    if (prefix) {
        const lines = all.slice(lineStart, lineEnd).split("\n");
        // Every line has it already: taken off.
        const has = lines.every((line, n) => line.startsWith(prefix(n)));
        const made = lines.map((line, n) => (has ? line.slice(prefix(n).length) : prefix(n) + line.replace(STRIP, ""))).join("\n");
        return { text: all.slice(0, lineStart) + made + all.slice(lineEnd), start: lineStart, end: lineStart + made.length };
    }
    // A block of its own: on lines of its own, with an empty line before and after.
    const before = all.slice(0, start);
    const after = all.slice(end);
    const lead = before === "" || before.endsWith("\n\n") ? "" : before.endsWith("\n") ? "\n" : "\n\n";
    const tail = after === "" ? "\n" : after.startsWith("\n\n") ? "" : after.startsWith("\n") ? "\n" : "\n\n";
    const inner = chosen || "code";
    const body = tool === "block" ? `\`\`\`\n${inner}\n\`\`\`` : tool === "rule" ? "---" : "| First | Second |\n| --- | --- |\n| one | two |";
    const at = before.length + lead.length;
    // What is chosen after: the code to type over; for a rule, the place after it; for a table, all of it.
    const [from, to] = tool === "block" ? [at + 4, at + 4 + inner.length] : tool === "rule" ? [at + body.length + tail.length, at + body.length + tail.length] : [at, at + body.length];
    return { text: before + lead + body + tail + after, start: from, end: to };
};

/** The tool a key chord asks for (⌘ or Ctrl with B, I, K; with Shift: X strike, 7 numbers, 8 bullets, 9 quote). */
export const toolOfKey = (event: { key: string; metaKey: boolean; ctrlKey: boolean; shiftKey: boolean; altKey: boolean }): Tool | null => {
    if (!(event.metaKey || event.ctrlKey) || event.altKey) return null;
    const key = event.key.toLowerCase();
    if (!event.shiftKey) return key === "b" ? "bold" : key === "i" ? "italic" : key === "k" ? "link" : key === "e" ? "code" : null;
    return key === "x" ? "strike" : key === "7" ? "numbers" : key === "8" ? "bullets" : key === "9" ? "quote" : null;
};
