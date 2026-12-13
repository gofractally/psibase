// A MESSAGE'S TEXT, DRAWN: lib/markdown.ts's tree as elements. Nothing here sets HTML from text, and nothing here
// loads anything: a link is the only thing with an address, it opens in a new tab that cannot reach this page, and
// its real address is shown beside words that are not the address itself.
import { type ReactNode, memo } from "react";

import { type Block, type Inline, parseMarkdown } from "@/lib/markdown";

/** `example.org/path` of an address: what a person checks before pressing. */
const shownAddress = (href: string) => {
    const url = new URL(href);
    const rest = `${url.pathname}${url.search}`;
    return `${url.protocol === "http:" ? "http://" : ""}${url.host}${rest === "/" ? "" : rest.length > 40 ? `${rest.slice(0, 39)}…` : rest}`;
};

const inline = (nodes: Inline[]): ReactNode =>
    nodes.map((node, n) => {
        switch (node.t) {
            case "text":
                return node.text;
            case "code":
                return <code key={n}>{node.text}</code>;
            case "b":
                return <strong key={n}>{inline(node.kids)}</strong>;
            case "i":
                return <em key={n}>{inline(node.kids)}</em>;
            case "s":
                return <s key={n}>{inline(node.kids)}</s>;
            case "a": {
                const words = node.kids.map((kid) => (kid.t === "text" ? kid.text : "")).join("");
                const same = words === node.href || words === node.href.replace(/\/$/, "");
                return (
                    <a key={n} href={node.href} target="_blank" rel="noopener noreferrer nofollow" title={node.href} data-picture={node.picture || undefined}>
                        {node.picture ? `Picture: ${words}` : words}
                        {!same && <small className="address"> ({shownAddress(node.href)})</small>}
                    </a>
                );
            }
        }
    });

const lines = (all: Inline[][]): ReactNode =>
    all.map((line, n) => (
        <span key={n}>
            {n > 0 && <br />}
            {inline(line)}
        </span>
    ));

const block = (node: Block, n: number): ReactNode => {
    switch (node.t) {
        case "p":
            return <p key={n}>{lines(node.lines)}</p>;
        case "h": {
            // (A message's headings sit under the page's own: never an h1 or h2.)
            const Tag = node.level <= 1 ? "h3" : node.level === 2 ? "h4" : "h5";
            return <Tag key={n}>{inline(node.kids)}</Tag>;
        }
        case "pre":
            return (
                <pre key={n}>
                    <code>{node.text}</code>
                </pre>
            );
        case "quote":
            return <blockquote key={n}>{node.blocks.map(block)}</blockquote>;
        case "ul":
            return <ul key={n}>{node.items.map((item, i) => <li key={i}>{inline(item)}</li>)}</ul>;
        case "ol":
            return <ol key={n}>{node.items.map((item, i) => <li key={i}>{inline(item)}</li>)}</ol>;
        case "hr":
            return <hr key={n} />;
        case "table":
            return (
                <div key={n} className="table">
                    <table>
                        <thead>
                            <tr>{node.head.map((cell, i) => <th key={i}>{inline(cell)}</th>)}</tr>
                        </thead>
                        <tbody>
                            {node.rows.map((row, r) => (
                                <tr key={r}>{row.map((cell, i) => <td key={i}>{inline(cell)}</td>)}</tr>
                            ))}
                        </tbody>
                    </table>
                </div>
            );
    }
};

export const Markdown = memo(({ text }: { text: string }) => <div className="body markdown">{parseMarkdown(text).map(block)}</div>);
Markdown.displayName = "Markdown";
