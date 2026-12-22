// THE DOCS: pages of the app, each with its own address (`#doc=<name>`), and their contents list (`#docs`). Written
// for a trader, each led by a drawing (kit.tsx), each ending with its fine print and the way to the next. Loaded when
// one is first opened: nothing of them is in a market's page.
import type { ReactNode } from "react";

import { Link } from "../components/top";
import { useArrive } from "../lib/arrive";
import { DOCS, type DocName, docNamed } from "./contents";
import "./docs.css";
import { Fees } from "./fees";
import { Interest } from "./interest";
import { Defs } from "./kit";
import { Margin } from "./margin";
import { Money } from "./money";
import { Moves } from "./moves";
import { PoolAndBook } from "./pool";
import { Review } from "./review";
import { Shares } from "./shares";

const PAGES: Partial<Record<DocName, () => ReactNode>> = { money: Money, moves: Moves, pool: PoolAndBook, shares: Shares, fees: Fees, margin: Margin, interest: Interest };

export default function Docs({ doc, part, moves }: { doc: string | null; part: string | null; moves: number }) {
    const entry = docNamed(doc), Page = entry ? PAGES[entry.name] : undefined, at = entry ? DOCS.indexOf(entry) : -1; // prettier-ignore
    useArrive(moves, entry?.name ?? "", part);
    return (
        <div id="docs" data-doc={entry?.name ?? ""}>
            <Defs />
            <nav className="panel" id="doclist" aria-label="How it works">
                <h2>How it works</h2>
                <ol>
                    {DOCS.map((d) => (
                        <li key={d.name}>
                            <Link to={{ at: "docs", doc: d.name, part: null }} aria-current={d.name === entry?.name ? "page" : undefined}>{d.title}</Link>
                            {!entry && <small>{d.line}</small>}
                        </li>
                    ))}
                </ol>
            </nav>
            {entry && Page && (
                <article className="panel doc" data-doc={entry.name}>
                    <p className="kicker">How it works · {at + 1} of {DOCS.length}</p>
                    <h1>{entry.title}</h1>
                    <Page />
                </article>
            )}
            <Review at={entry?.name ?? "docs"} />
        </div>
    ); // prettier-ignore
}
