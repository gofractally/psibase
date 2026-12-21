// THE CLAIMS TABLE, for the people who check the pages (the mock's `?review=1`; a page on a network has no sources
// and draws nothing here): every claim of the place shown (`data-claim`, kit.tsx `C`), in the words the page says it,
// with where it comes from: what the built exchange does (a file and its function, or a test file), or a rule of the
// owner's. A claim with no source is marked.
import { SOURCES } from "#sources";
import { useEffect, useState } from "react";

import "./kit.css";

const asked = typeof location !== "undefined" && new URLSearchParams(location.search).get("review") === "1";

export function Review({ at }: { at: string }) {
    const [claims, setClaims] = useState<[string, string][]>([]);
    const on = asked && !!SOURCES;
    useEffect(() => {
        if (!on) return;
        const seen = new Map<string, string>();
        for (const el of document.querySelectorAll<HTMLElement>("[data-claim]")) {
            const k = el.dataset.claim!;
            seen.set(k, seen.has(k) ? seen.get(k) + " … " + el.textContent : (el.textContent ?? ""));
        }
        setClaims([...seen]);
        document.documentElement.dataset.review = "";
    }, [on, at]);
    if (!on) return null;
    return (
        <section className="panel" id="review" aria-labelledby="review-h">
            <h2 id="review-h">Claims on this page, and where each comes from</h2>
            <div className="scroll">
                <table>
                    <thead><tr><th scope="col">Claim</th><th scope="col">The page says</th><th scope="col">Source</th></tr></thead>
                    <tbody>
                        {claims.map(([k, says]) => <tr key={k} data-source={SOURCES![k] ? "yes" : "none"}><th scope="row">{k}</th><td>{says}</td><td>{SOURCES![k] ?? "NO SOURCE"}</td></tr>)}
                    </tbody>
                </table>
            </div>
        </section>
    ); // prettier-ignore
}
