// A post's text, drawn from the tree of ../lib/markdown.ts as elements:
// no markup is ever built as a string and nothing is set as HTML, so
// nothing the writer typed can become an element of the page.
import { type ReactNode, memo } from "react";

import { Account } from "@/components/account";
import { type Block, type Inline, parseMarkdown } from "@/lib/markdown";

const inline = (nodes: Inline[]): ReactNode =>
    nodes.map((node, i) => {
        switch (node.t) {
            case "text":
                return node.text;
            case "code":
                return <code key={i}>{node.text}</code>;
            case "b":
                return <strong key={i}>{inline(node.kids)}</strong>;
            case "i":
                return <em key={i}>{inline(node.kids)}</em>;
            case "a":
                return (
                    <a key={i} href={node.href} rel="noopener noreferrer" target="_blank">
                        {inline(node.kids)}
                    </a>
                );
            case "mention":
                return <Account key={i} name={node.name} />;
        }
    });

const HEADINGS = ["h3", "h3", "h4", "h5", "h6", "h6"] as const;

const block = (b: Block, i: number): ReactNode => {
    switch (b.t) {
        case "p":
            return (
                <p key={i}>
                    {b.lines.map((line, n) => (
                        <span key={n}>
                            {n > 0 && <br />}
                            {inline(line)}
                        </span>
                    ))}
                </p>
            );
        case "h": {
            const Heading = HEADINGS[b.level - 1] ?? "h6";
            return (
                <Heading key={i} data-level={b.level}>
                    {inline(b.kids)}
                </Heading>
            );
        }
        case "pre":
            return (
                <pre key={i}>
                    <code>{b.text}</code>
                </pre>
            );
        case "quote":
            return <blockquote key={i}>{b.blocks.map(block)}</blockquote>;
        case "ul":
        case "ol": {
            const List = b.t;
            return (
                <List key={i}>
                    {b.items.map((item, n) => (
                        <li key={n}>{inline(item)}</li>
                    ))}
                </List>
            );
        }
    }
};

/** `mentions`: the post's own; the only names drawn as accounts in its text. */
export const Markdown = memo(({ text, mentions = [] }: { text: string; mentions?: readonly string[] }) => (
    <div className="md">{parseMarkdown(text, mentions).map(block)}</div>
));
Markdown.displayName = "Markdown";
