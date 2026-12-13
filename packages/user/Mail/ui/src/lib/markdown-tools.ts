// THE TOOLBAR'S EDITS: what a press of Bold, a list or a link does to the Markdown text in the box. (The text is
// parsed and drawn by the shared module: @shared/components/markdown.)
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
