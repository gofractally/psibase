// MARKDOWN, DRAWN SAFELY: the syntax tree of ../lib/markdown/parse.ts as React elements. For text that somebody
// else wrote (a message, a post).
//
//   - NO HTML: nothing here sets HTML from text. Raw HTML in the text (a tag, a script, a style) is drawn as the
//     characters it is.
//   - NOTHING IS LOADED: a picture in the text is a link that says so, never an image; there is no element here
//     that fetches (no img, no iframe, no media, no style with an address).
//   - A LINK is made only of a whole http or https address (`safeHref`); it opens in a new tab that cannot reach
//     this page (noopener noreferrer nofollow), and where its words are not the address itself the real address
//     is shown beside them. Any other address (javascript:, data:, mailto:, a relative one) is no link: its words
//     and the address are text.
//   - A message's headings sit under the page's own: h3 to h5.
//   - `lineBreaks`: a line end inside a paragraph is a line end (how people write mail and chat); without it a
//     line end is a space, as CommonMark has it.
//   - `setextHeadings` false: an underline of `-` or `=` makes no heading (../lib/markdown/parse.ts): for mail.
import type { Nodes, Parent, Table } from "mdast";
import { Fragment, type ReactNode, memo } from "react";

import { parseMarkdown, safeHref } from "../lib/markdown/parse";

/** How deep the tree is drawn; below that the words are drawn plain. */
const MAX_DEPTH = 24;

const wordsOf = (node: Nodes): string => ("children" in node ? (node.children as Nodes[]).map(wordsOf).join("") : "value" in node ? node.value : node.type === "image" ? (node.alt ?? "") : "");

/** `example.org/path` of an address: what a person checks before pressing. */
const shownAddress = (href: string) => {
    const url = new URL(href);
    const rest = `${url.pathname}${url.search}`;
    return `${url.protocol === "http:" ? "http://" : ""}${url.host}${rest === "/" ? "" : rest.length > 40 ? `${rest.slice(0, 39)}…` : rest}`;
};

type How = { lineBreaks: boolean };

const text = (value: string, how: How): ReactNode =>
    how.lineBreaks && value.includes("\n")
        ? value.split("\n").map((line, n) => (
              <Fragment key={n}>
                  {n > 0 && <br />}
                  {line}
              </Fragment>
          ))
        : value;

const link = (key: number, address: string, words: string, picture: boolean, kids: ReactNode): ReactNode => {
    const href = safeHref(address);
    // (No link: the words, and the address as the text it is, so that nothing is hidden.)
    if (!href)
        return (
            <Fragment key={key}>
                {picture ? `Picture: ${words}` : kids}
                {address && address !== words ? ` (${address})` : ""}
            </Fragment>
        );
    const same = words === address || words === href || words === href.replace(/\/$/, "");
    return (
        <a key={key} href={href} target="_blank" rel="noopener noreferrer nofollow" title={href} data-picture={picture || undefined}>
            {picture ? `Picture: ${words}` : kids}
            {!same && <small className="address"> ({shownAddress(href)})</small>}
        </a>
    );
};

const kids = (node: Parent, how: How, depth: number): ReactNode => (node.children as Nodes[]).map((kid, n) => draw(kid, n, how, depth + 1));

const table = (node: Table, key: number, how: How, depth: number): ReactNode => {
    const [head, ...rows] = node.children;
    const width = head?.children.length ?? 0;
    return (
        <div key={key} className="table">
            <table>
                <thead>
                    <tr>{head?.children.map((cell, i) => <th key={i}>{kids(cell, how, depth)}</th>)}</tr>
                </thead>
                <tbody>
                    {rows.map((row, r) => (
                        <tr key={r}>{Array.from({ length: width }, (_, i) => <td key={i}>{row.children[i] ? kids(row.children[i], how, depth) : null}</td>)}</tr>
                    ))}
                </tbody>
            </table>
        </div>
    );
};

const draw = (node: Nodes, key: number, how: How, depth: number): ReactNode => {
    if (depth > MAX_DEPTH) return <Fragment key={key}>{wordsOf(node)}</Fragment>;
    switch (node.type) {
        case "text":
            return <Fragment key={key}>{text(node.value, how)}</Fragment>;
        // RAW HTML IS TEXT.
        case "html":
            return <Fragment key={key}>{node.value}</Fragment>;
        case "paragraph":
            return <p key={key}>{kids(node, how, depth)}</p>;
        case "heading": {
            const Tag = node.depth <= 1 ? "h3" : node.depth === 2 ? "h4" : "h5";
            return <Tag key={key}>{kids(node, how, depth)}</Tag>;
        }
        case "emphasis":
            return <em key={key}>{kids(node, how, depth)}</em>;
        case "strong":
            return <strong key={key}>{kids(node, how, depth)}</strong>;
        case "delete":
            return <s key={key}>{kids(node, how, depth)}</s>;
        case "inlineCode":
            return <code key={key}>{node.value}</code>;
        case "break":
            return <br key={key} />;
        case "code":
            return (
                <pre key={key}>
                    <code>{node.value}</code>
                </pre>
            );
        case "blockquote":
            return <blockquote key={key}>{kids(node, how, depth)}</blockquote>;
        case "thematicBreak":
            return <hr key={key} />;
        case "list": {
            const items = node.children.map((item, n) => (
                <li key={n}>
                    {item.checked != null && (item.checked ? "☑ " : "☐ ")}
                    {/* A list written without blank lines: its lines are not paragraphs. */}
                    {item.children.map((kid, k) => (!node.spread && !item.spread && kid.type === "paragraph" ? <Fragment key={k}>{kids(kid, how, depth + 1)}</Fragment> : draw(kid, k, how, depth + 2)))}
                </li>
            ));
            return node.ordered ? (
                <ol key={key} start={node.start != null && node.start !== 1 ? node.start : undefined}>
                    {items}
                </ol>
            ) : (
                <ul key={key}>{items}</ul>
            );
        }
        case "table":
            return table(node, key, how, depth);
        case "link":
            return link(key, node.url, wordsOf(node), false, kids(node, how, depth));
        // NOTHING IS LOADED: a picture is a link that says so.
        case "image":
            return link(key, node.url, node.alt || "picture", true, null);
        // (A reference is not resolved: its words are drawn; what it was defined as is drawn as the text it is.)
        case "linkReference":
            return <Fragment key={key}>{kids(node, how, depth)}</Fragment>;
        case "imageReference":
            return <span key={key}>Picture: {node.alt || "picture"}</span>;
        case "definition":
            return (
                <p key={key}>
                    [{node.label ?? node.identifier}]: {node.url}
                </p>
            );
        case "footnoteReference":
            return <sup key={key}>[{node.label ?? node.identifier}]</sup>;
        case "footnoteDefinition":
            return (
                <div key={key} className="footnote">
                    <sup>[{node.label ?? node.identifier}]</sup> {kids(node, how, depth)}
                </div>
            );
        default:
            return <Fragment key={key}>{wordsOf(node)}</Fragment>;
    }
};

/** Somebody's Markdown, drawn: `className` is the app's own (its style sheet draws the elements). */
export const Markdown = memo(({ text: source, className = "markdown", lineBreaks = true, setextHeadings = true }: { text: string; className?: string; lineBreaks?: boolean; setextHeadings?: boolean }) => (
    <div className={className}>{parseMarkdown(source, { setextHeadings }).children.map((node, n) => draw(node, n, { lineBreaks }, 0))}</div>
));
Markdown.displayName = "Markdown";
