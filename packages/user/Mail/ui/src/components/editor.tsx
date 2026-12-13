// THE BOX A MESSAGE IS WRITTEN IN: Markdown, with a toolbar that writes it for the person, and "Preview".
//
// WHY A TOOLBAR AND A PREVIEW, not text that is formatted while it is typed: what is in the box is exactly what is
// sent (Markdown text), so nothing has to be turned back from a browser's own editing into Markdown, pasted
// formatting brings no HTML with it, the device's own keyboard, spelling and dictation work as in any text box
// (the one fields component), and the same box works on a phone. Preview draws it with the very component a
// reader's page uses.
import { Bold, Code, Eye, Heading2, Italic, Link, List, ListOrdered, Minus, Pencil, Quote, SquareCode, Strikethrough, Table } from "lucide-react";
import { type KeyboardEvent, type ReactNode, useLayoutEffect, useRef, useState } from "react";

import { BodyField } from "@/components/fields";
import { Markdown } from "@shared/components/markdown";
import { type Tool, applyTool, toolOfKey } from "@/lib/markdown-tools";

const TOOLS: [Tool, string, ReactNode][] = [
    ["bold", "Bold (⌘B)", <Bold size={18} key="i" />],
    ["italic", "Italic (⌘I)", <Italic size={18} key="i" />],
    ["strike", "Strikethrough (⌘⇧X)", <Strikethrough size={18} key="i" />],
    ["heading", "Heading", <Heading2 size={18} key="i" />],
    ["bullets", "Bulleted list (⌘⇧8)", <List size={18} key="i" />],
    ["numbers", "Numbered list (⌘⇧7)", <ListOrdered size={18} key="i" />],
    ["quote", "Quote (⌘⇧9)", <Quote size={18} key="i" />],
    ["link", "Link (⌘K)", <Link size={18} key="i" />],
    ["code", "Code (⌘E)", <Code size={18} key="i" />],
    ["block", "Code block", <SquareCode size={18} key="i" />],
    ["rule", "Line across", <Minus size={18} key="i" />],
    ["table", "Table", <Table size={18} key="i" />],
];

export const Editor = ({ words, value, onChange, autoFocus, caretAtStart }: { words: string; value: string; onChange: (text: string) => void; autoFocus?: boolean; caretAtStart?: boolean }) => {
    const box = useRef<HTMLTextAreaElement>(null);
    const [preview, setPreview] = useState(false);
    /** What is to be chosen in the box once the text a tool made is in it. */
    const choose = useRef<[number, number] | null>(null);
    useLayoutEffect(() => {
        if (!choose.current || !box.current) return;
        box.current.focus();
        box.current.setSelectionRange(...choose.current);
        choose.current = null;
    }, [value]);
    const press = (tool: Tool) => {
        const at = box.current;
        if (!at) return;
        const made = applyTool(tool, { text: value, start: at.selectionStart, end: at.selectionEnd });
        choose.current = [made.start, made.end];
        onChange(made.text);
    };
    const key = (event: KeyboardEvent<HTMLTextAreaElement>) => {
        const tool = toolOfKey(event);
        if (!tool) return;
        event.preventDefault();
        press(tool);
    };
    return (
        <div className="editor" data-preview={preview || undefined}>
            <div className="format" role="toolbar" aria-label="Formatting">
                {TOOLS.map(([tool, name, icon]) => (
                    <button key={tool} type="button" className="icon" title={name} aria-label={name} data-tool={tool} disabled={preview} onMouseDown={(event) => event.preventDefault()} onClick={() => press(tool)}>
                        {icon}
                    </button>
                ))}
                <span className="grow" />
                <button type="button" className="quiet look" aria-pressed={preview} onClick={() => setPreview(!preview)}>
                    {preview ? <Pencil size={16} /> : <Eye size={16} />} {preview ? "Write" : "Preview"}
                </button>
            </div>
            {preview ? (
                <div className="preview" aria-label="How your message will look">
                    {value.trim() ? <Markdown text={value} className="body markdown" setextHeadings={false} /> : <p className="hint">Nothing written yet.</p>}
                </div>
            ) : (
                <BodyField ref={box} words={words} value={value} autoFocus={autoFocus} onKeyDown={key} onChange={(event) => onChange(event.target.value)} onFocus={(event) => caretAtStart && event.currentTarget.setSelectionRange(0, 0)} />
            )}
        </div>
    );
};
