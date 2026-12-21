// THE DOCS: pages of the app, each with its own address (`#doc=<name>`), and their contents list (`#docs`). Loaded
// when one is first opened: nothing of them is in a market's page.
import { Link } from "../components/top";
import { useArrive } from "../lib/arrive";
import { DOCS, docNamed } from "./contents";
import "./docs.css";

export default function Docs({ doc, part, moves }: { doc: string | null; part: string | null; moves: number }) {
    const entry = docNamed(doc);
    useArrive(moves, entry?.name ?? "", part);
    return (
        <div id="docs">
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
            {entry && (
                <article className="panel doc" data-doc={entry.name}>
                    <h1>{entry.title}</h1>
                </article>
            )}
        </div>
    ); // prettier-ignore
}
