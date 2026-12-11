// Draws a description (../lib/markdown.ts) as elements. Every piece of the
// developer's text reaches the page as a text node: there is no
// dangerouslySetInnerHTML here or anywhere in this app.
import type { ReactNode } from "react";

import { type Block, type Inline, parse } from "@/lib/markdown";

const inlines = (parts: Inline[]): ReactNode =>
    parts.map((part, i) => {
        switch (part.kind) {
            case "text":
                return part.text;
            case "code":
                return (
                    <code key={i} className="bg-muted rounded px-1 py-0.5 text-[0.9em]">
                        {part.text}
                    </code>
                );
            case "strong":
                return <strong key={i}>{inlines(part.children)}</strong>;
            case "em":
                return <em key={i}>{inlines(part.children)}</em>;
            case "link":
                // In a tab of its own, told nothing of this page, with the
                // host it really goes to said beside it.
                return (
                    <a key={i} href={part.href} target="_blank" rel="noopener noreferrer nofollow" className="text-primary underline underline-offset-2">
                        {inlines(part.children)}
                        <span className="text-muted-foreground ml-1 text-[0.85em] no-underline">({part.host})</span>
                    </a>
                );
        }
    });

const block = (one: Block, i: number): ReactNode => {
    switch (one.kind) {
        case "heading": {
            const sizes = { 1: "text-xl", 2: "text-lg", 3: "text-base" } as const;
            const Tag = (["h2", "h3", "h4"] as const)[one.level - 1];
            return (
                <Tag key={i} className={`${sizes[one.level]} mt-6 mb-2 font-semibold first:mt-0`}>
                    {inlines(one.children)}
                </Tag>
            );
        }
        case "paragraph":
            return (
                <p key={i} className="my-3 leading-relaxed">
                    {inlines(one.children)}
                </p>
            );
        case "list": {
            const Tag = one.ordered ? "ol" : "ul";
            return (
                <Tag key={i} className={`my-3 space-y-1 pl-6 ${one.ordered ? "list-decimal" : "list-disc"}`}>
                    {one.items.map((item, n) => (
                        <li key={n}>{inlines(item)}</li>
                    ))}
                </Tag>
            );
        }
        case "code":
            return (
                <pre key={i} className="bg-muted my-3 overflow-x-auto rounded-lg p-3 text-sm">
                    <code>{one.text}</code>
                </pre>
            );
    }
};

export const Markdown = ({ text }: { text: string }) => (
    <div className="text-sm break-words" data-testid="about">
        {parse(text).map(block)}
    </div>
);
