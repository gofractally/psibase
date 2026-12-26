import type { ReactNode } from "react";

import {
    type Block,
    type Inline,
    parse,
} from "../../../AppStore/ui/src/lib/markdown";

function inline(parts: Inline[]): ReactNode {
    return parts.map((part, i) => {
        switch (part.kind) {
            case "code":
                return <code key={i}>{part.text}</code>;
            case "text":
                return part.text;
            case "strong":
                return <strong key={i}>{inline(part.children)}</strong>;
            case "em":
                return <em key={i}>{inline(part.children)}</em>;
            case "link":
                return (
                    <a
                        key={i}
                        href={part.href}
                        target="_blank"
                        rel="nofollow noopener noreferrer"
                    >
                        {inline(part.children)} ({part.host})
                    </a>
                );
        }
    });
}
function block(part: Block, i: number) {
    switch (part.kind) {
        case "code":
            return <pre key={i}>{part.text}</pre>;
        case "paragraph":
            return <p key={i}>{inline(part.children)}</p>;
        case "heading": {
            const H = (["h2", "h3", "h4"] as const)[part.level - 1];
            return <H key={i}>{inline(part.children)}</H>;
        }
        case "list": {
            const List = part.ordered ? "ol" : "ul";
            return (
                <List key={i}>
                    {part.items.map((row, j) => (
                        <li key={j}>{inline(row)}</li>
                    ))}
                </List>
            );
        }
    }
}
export const Markdown = ({ text }: { text: string }) => (
    <section className="markdown">{parse(text).map(block)}</section>
);
